use std::collections::HashSet;
use std::net::Ipv6Addr;

use serde_json::{Value, json};

use crate::util::*;
use crate::{re, services};

pub type Target = (String, String);
pub type What = Vec<Piece>;

pub const ACTIONS: [&str; 4] = ["proxy", "direct", "block", "server"];
pub const MODES: [&str; 4] = ["smart", "subscription", "global", "direct"];
pub const GEOIP: &str = "geoip:";
const GEOSITE: &str = "geosite:";
const LINK: &str = "rynet://set/";
const MAX_BYTES: usize = 512 * 1024;
const MAX_ITEMS: usize = 20000;
const TARGETS: [&str; 5] = ["DIRECT", "REJECT", "REJECT-DROP", "PROXY", "GLOBAL"];
const PLAIN: [&str; 11] = [
    "DOMAIN",
    "DOMAIN-SUFFIX",
    "DOMAIN-KEYWORD",
    "GEOSITE",
    "GEOIP",
    "IP-CIDR",
    "IP-CIDR6",
    "PROCESS-NAME",
    "DST-PORT",
    "NETWORK",
    "RULE-SET",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    Category,
    App,
    Site,
    Word,
    Net,
    Port,
}

impl Part {
    pub const ALL: [Part; 6] = [Part::Category, Part::App, Part::Site, Part::Word, Part::Net, Part::Port];

    fn key(self) -> &'static str {
        ["geosite", "procs", "domains", "words", "ips", "ports"][self as usize]
    }

    pub fn read(self, v: &str) -> Option<String> {
        match self {
            Part::Category => geosite(v),
            Part::App => app(v),
            Part::Site => domain(v),
            Part::Word => word(v),
            Part::Net => net(v),
            Part::Port => port(v),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Piece {
    pub part: Part,
    pub value: String,
}

pub fn piece(part: Part, value: impl Into<String>) -> Piece {
    Piece { part, value: value.into() }
}

impl Piece {
    fn condition(&self) -> String {
        let v = &self.value;
        match self.part {
            Part::Category => format!("GEOSITE,{v}"),
            Part::App => format!("PROCESS-NAME,{v}"),
            Part::Site => format!("DOMAIN-SUFFIX,{v}"),
            Part::Word => format!("DOMAIN-KEYWORD,{v}"),
            Part::Net => match v.strip_prefix(GEOIP) {
                Some(g) => format!("GEOIP,{g}"),
                None => format!("{},{v}", if v.contains(':') { "IP-CIDR6" } else { "IP-CIDR" }),
            },
            Part::Port => match v.split_once(':') {
                Some((net, ports)) => format!("AND,((NETWORK,{net}),(DST-PORT,{ports}))"),
                None => format!("DST-PORT,{v}"),
            },
        }
    }

    fn line(&self, to: &str) -> String {
        let tail = if self.part == Part::Net && !self.value.starts_with(GEOIP) { ",no-resolve" } else { "" };
        format!("{},{to}{tail}", self.condition())
    }

    fn entry(&self, action: &str) -> Option<Entry> {
        let kind = match self.part {
            Part::Category => "geosite",
            Part::App => "app",
            Part::Site => "suffix",
            Part::Word => "keyword",
            Part::Net => return Some(ip_entry(&self.value, action)),
            Part::Port => return None,
        };
        Some(entry(kind, self.value.as_str(), action))
    }
}

pub fn tidy(mut all: What) -> What {
    let mut seen = HashSet::new();
    all.retain(|p| seen.insert(p.clone()));
    all.sort_by_key(|p| p.part);
    all
}

pub fn holds(what: &[Piece], some: &[Piece]) -> bool {
    !some.is_empty() && some.iter().all(|p| what.contains(p))
}

pub fn without(mut what: What, gone: &[Piece]) -> What {
    what.retain(|p| !gone.contains(p));
    what
}

pub fn toggled(what: What, some: &[Piece]) -> What {
    if holds(&what, some) { without(what, some) } else { tidy([what, some.to_vec()].concat()) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub id: String,
    pub name: String,
    pub shape: i64,
    pub icon: i64,
    pub action: String,
    pub servers: Vec<Target>,
    pub enabled: bool,
    pub what: What,
    pub except: What,
    pub text: String,
    pub scope: Vec<Target>,
}

impl Default for Route {
    fn default() -> Self {
        Route {
            id: String::new(),
            name: String::new(),
            shape: 0,
            icon: 0,
            action: "proxy".into(),
            servers: Vec::new(),
            enabled: true,
            what: What::new(),
            except: What::new(),
            text: String::new(),
            scope: Vec::new(),
        }
    }
}

pub fn rows(text: &str) -> impl Iterator<Item = &str> {
    lines(text).map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

pub fn wrong_row(text: &str) -> Option<usize> {
    lines(text).position(|l| !rows(l).all(sound)).map(|i| i + 1)
}

fn sound(row: &str) -> bool {
    let row = before(bare(row), " #").trim().trim_matches(['\'', '"']);
    if row.is_empty() || row == "rules:" {
        return true;
    }
    let ports = |v: &str| v.split([',', '/']).all(|x| port(x).is_some());
    if let Some(f) = fields(row) {
        let v = f.get(1).copied().unwrap_or_default();
        return match f[0].to_uppercase().as_str() {
            "IP-CIDR" | "IP-CIDR6" => cidr(v).is_some(),
            "DST-PORT" => ports(v),
            "NETWORK" => ["tcp", "udp"].contains(&v.to_lowercase().as_str()),
            _ => !v.is_empty(),
        };
    }
    let (kind, rest) = row.split_once(',').unwrap_or((row, ""));
    match kind.trim().to_uppercase().as_str() {
        "MATCH" | "FINAL" => true,
        "SRC-PORT" => ports(rest.split(',').next().unwrap_or_default().trim()),
        "DOMAIN-REGEX" => !rest.trim().is_empty(),
        "AND" | "OR" | "NOT" => rest.trim().starts_with("((") && rest.matches('(').count() == rest.matches(')').count(),
        _ => false,
    }
}

fn bare(row: &str) -> &str {
    row.strip_prefix('-').unwrap_or(row).trim()
}

fn fields(row: &str) -> Option<Vec<&str>> {
    let f: Vec<&str> = bare(row).split(',').map(str::trim).collect();
    PLAIN.contains(&f[0].to_uppercase().as_str()).then_some(f)
}

fn aimed(row: &str) -> bool {
    let target = |s: &str| !s.is_empty() && !s.eq_ignore_ascii_case("no-resolve");
    if let Some(f) = fields(row) {
        return f.get(2).is_some_and(|x| target(x));
    }
    let last = row.rsplit_once(',').map_or("", |x| x.1.trim());
    if starts_ci(bare(row), "DOMAIN-REGEX") { TARGETS.contains(&last.to_uppercase().as_str()) } else { !last.contains(')') && target(last) }
}

fn aim(row: &str, to: &str) -> String {
    match fields(row) {
        Some(f) if f.len() > 1 && !aimed(row) => {
            let rest = f[2..].iter().filter(|x| !x.is_empty());
            f[..2].iter().chain([&to]).chain(rest).copied().collect::<Vec<_>>().join(",")
        }
        _ => row.into(),
    }
}

fn row_entry(row: &str, action: &str) -> Option<Entry> {
    let f = fields(row)?;
    let v = f.get(1).filter(|v| !v.is_empty())?;
    let action = match f.get(2).filter(|_| aimed(row)).map(|t| t.to_uppercase()).as_deref() {
        None => action,
        Some("DIRECT") => "direct",
        Some("REJECT" | "REJECT-DROP") => "block",
        _ => "proxy",
    };
    let kind = match f[0].to_uppercase().as_str() {
        "DOMAIN" => "full",
        "DOMAIN-SUFFIX" => "suffix",
        "DOMAIN-KEYWORD" => "keyword",
        "GEOSITE" => "geosite",
        "GEOIP" => "geoip",
        "IP-CIDR" | "IP-CIDR6" => "cidr",
        "PROCESS-NAME" => return Some(entry("app", *v, action)),
        _ => return None,
    };
    Some(entry(kind, v.to_lowercase(), action))
}

impl Route {
    pub fn empty(&self) -> bool {
        self.what.is_empty() && rows(&self.text).next().is_none()
    }

    pub fn own_way(&self) -> bool {
        self.what.is_empty() && !self.empty() && rows(&self.text).all(aimed)
    }

    pub fn broad(&self) -> bool {
        let wide = |p: &Piece| p.part == Part::Category || p.part == Part::Net && p.value.starts_with(GEOIP);
        self.what.iter().any(|p| wide(p) && services::with(p).is_none())
    }

    pub fn works_for(&self, sub: &str, profile: &str) -> bool {
        self.scope.is_empty() || self.scope.iter().any(|(s, p)| s == sub && (p.is_empty() || p == profile))
    }

    pub fn entries(&self) -> (Vec<Entry>, Vec<Entry>) {
        let own = self.what.iter().filter_map(|p| p.entry(&self.action));
        let own = own.chain(rows(&self.text).filter_map(|r| row_entry(r, &self.action))).collect();
        (own, self.except.iter().filter_map(|p| p.entry("")).collect())
    }

    fn lines(&self, server: Option<&str>) -> Vec<String> {
        let to = match self.action.as_str() {
            "direct" => "DIRECT",
            "block" => "REJECT",
            "server" => server.unwrap_or("PROXY"),
            _ => "PROXY",
        };
        let mut own: Vec<String> = self.what.iter().map(|p| p.line(to)).collect();
        let text: Vec<String> = rows(&self.text).map(|r| aim(r, to)).collect();
        let plain = self.except.is_empty() && text.iter().all(|r| aimed(r));
        own.extend(text);
        if plain || own.is_empty() {
            return own;
        }
        let not = self.except.iter().map(|p| format!("({})", p.condition())).collect::<Vec<_>>().join(",");
        own.insert(0, if not.is_empty() { format!("ROUTE,{to}") } else { format!("ROUTE,{to},({not})") });
        own.push("ROUTE".into());
        own
    }
}

pub fn put(routes: &mut Vec<Route>, r: Route) {
    match routes.iter_mut().find(|x| x.id == r.id) {
        Some(x) => *x = r,
        None if r.broad() => routes.push(r),
        None => routes.insert(0, r),
    }
}

pub fn domain(input: &str) -> Option<String> {
    let d = input.trim().to_lowercase();
    let d = before(before(after(&d, "://"), "/"), ":");
    let d = d.strip_prefix("*.").unwrap_or(d);
    let d = d.strip_prefix("+.").unwrap_or(d);
    let d = services::puny(d.strip_prefix('.').unwrap_or(d))?;
    re!("^([a-z0-9-]+\\.)*[a-z0-9-]+$").is_match(&d).then_some(d)
}

fn cidr(input: &str) -> Option<String> {
    let s = input.trim();
    let (addr, mask) = s.split_once('/').map_or((s, None), |(a, m)| (a, Some(m)));
    let v6 = addr.contains(':');
    let ok = if v6 {
        addr.parse::<Ipv6Addr>().is_ok()
    } else {
        let p: Vec<_> = addr.split('.').collect();
        p.len() == 4 && p.iter().all(|x| int_strict(x).is_some_and(|v| (0..=255).contains(&v)))
    };
    let max = if v6 { 128 } else { 32 };
    let m = match mask {
        Some(m) => int_strict(m)?,
        None => max,
    };
    (ok && (0..=max).contains(&m)).then(|| format!("{addr}/{m}"))
}

pub fn net(input: &str) -> Option<String> {
    let v = input.trim().to_lowercase();
    match v.strip_prefix(GEOIP) {
        Some(g) => geosite(g).map(|g| format!("{GEOIP}{g}")),
        None => cidr(input),
    }
}

pub fn app(input: &str) -> Option<String> {
    let name = input.trim().trim_matches('"').rsplit(['\\', '/']).next()?.trim();
    valid_process(name).then(|| name.to_string())
}

pub fn valid_process(s: &str) -> bool {
    !s.is_empty() && s.encode_utf16().count() <= 128 && !s.contains([',', '\n', '\r', '#'])
}

pub fn geosite(input: &str) -> Option<String> {
    let g = input.trim().to_lowercase();
    let g = g.strip_prefix(GEOSITE).unwrap_or(&g);
    re!("^[a-z0-9!@._-]+$").is_match(g).then(|| g.to_string())
}

pub fn word(input: &str) -> Option<String> {
    let w = input.trim().to_lowercase();
    re!("^[a-z0-9.-]{2,}$").is_match(&w).then_some(w)
}

pub fn port(input: &str) -> Option<String> {
    let v = input.trim().to_lowercase();
    let c = re!(r"^(?:(tcp|udp)\s*[:/ ]\s*)?(\d{1,5})(?:\s*[-–—]\s*(\d{1,5}))?(?:\s*[:/ ]\s*(tcp|udp))?$").captures(&v)?;
    let n = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<i64>().ok());
    let (a, b) = (n(2)?, n(3).or(n(2))?);
    if !(1..=65535).contains(&a) || !(a..=65535).contains(&b) || c.get(1).is_some() && c.get(4).is_some() {
        return None;
    }
    let proto = c.get(1).or(c.get(4)).map_or(String::new(), |m| format!("{}:", m.as_str()));
    Some(if a == b { format!("{proto}{a}") } else { format!("{proto}{a}-{b}") })
}

pub fn guess(input: &str) -> Option<Piece> {
    let v = input.trim();
    if starts_ci(v, GEOSITE) {
        return Some(piece(Part::Category, geosite(v)?));
    }
    if starts_ci(v, GEOIP) {
        return Some(piece(Part::Net, net(v)?));
    }
    if v.contains('\\') || (v.trim_end_matches('"').to_lowercase().ends_with(".exe") && !v.contains('/')) {
        return app(v).map(|a| piece(Part::App, a));
    }
    let net = net(v).map(|n| piece(Part::Net, n));
    let port = || port(v).map(|p| piece(Part::Port, p));
    net.or_else(port).or_else(|| domain(v).filter(|d| d.contains('.')).map(|d| piece(Part::Site, d)))
}

pub fn split(text: &str) -> Vec<String> {
    let parts = text.split([',', ';', '\n', '\r']);
    let words = parts.flat_map(|p| if p.contains('\\') { vec![p.trim()] } else { p.split_whitespace().collect() });
    words.filter(|s| !s.is_empty()).map(str::to_string).collect()
}

fn targets_json(list: &[Target]) -> Value {
    list.iter().map(|(s, p)| json!({"sub": s, "profile": p})).collect()
}

fn targets<'a>(all: impl IntoIterator<Item = &'a Obj>) -> Vec<Target> {
    let mut out = Vec::new();
    for o in all {
        let p = (str_of(o, "sub"), str_of(o, "profile"));
        if !p.0.is_empty() && !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

fn objects(v: Option<&Value>) -> impl Iterator<Item = &Obj> {
    array(v).iter().filter_map(Value::as_object)
}

pub fn active<'a>(routes: &'a [Route], sub: &str, profile: &str) -> Vec<&'a Route> {
    routes.iter().filter(|r| r.enabled && r.works_for(sub, profile)).collect()
}

pub fn server_tags(routes: &[&Route]) -> Vec<(Vec<Target>, String)> {
    let mut keys: Vec<&Vec<Target>> = Vec::new();
    for r in routes.iter().filter(|r| r.action == "server" && !r.servers.is_empty()) {
        if !keys.contains(&&r.servers) {
            keys.push(&r.servers);
        }
    }
    keys.into_iter().enumerate().map(|(i, k)| (k.clone(), format!("rynet-app{i}"))).collect()
}

pub fn mihomo(routes: &[&Route]) -> String {
    let tags = server_tags(routes);
    let tag = |r: &Route| tags.iter().find(|(k, _)| *k == r.servers).map(|(_, t)| t.as_str());
    routes.iter().flat_map(|r| r.lines(tag(r))).collect::<Vec<_>>().join("\n")
}

fn put_what(o: &mut Obj, what: &[Piece]) {
    for part in Part::ALL {
        o.insert(part.key().into(), what.iter().filter(|p| p.part == part).map(|p| json!(p.value)).collect());
    }
}

fn read_what(o: &Obj) -> What {
    let list = |part: Part| {
        array(o.get(part.key())).iter().take(MAX_ITEMS).filter_map(move |v| match v {
            Value::String(s) => part.read(s),
            Value::Number(n) => part.read(&n.to_string()),
            _ => None,
        })
    };
    tidy(Part::ALL.into_iter().flat_map(|part| list(part).map(move |v| piece(part, v))).collect())
}

fn body(r: &Route) -> Obj {
    let mut o = object(json!({"name": r.name, "shape": r.shape, "icon": r.icon, "action": r.action}));
    put_what(&mut o, &r.what);
    if !r.except.is_empty() {
        let mut except = Obj::new();
        put_what(&mut except, &r.except);
        o.insert("except".into(), Value::Object(except));
    }
    if !r.text.trim().is_empty() {
        o.insert("text".into(), json!(r.text));
    }
    o
}

fn read(o: &Obj) -> Route {
    Route {
        id: new_id(),
        name: left(str_of(o, "name").trim(), 40),
        shape: int_of(o, "shape", 0).max(0),
        icon: int_of(o, "icon", 0).max(0),
        action: key_of(o, "action", &ACTIONS, "proxy"),
        what: read_what(o),
        except: o.get("except").and_then(Value::as_object).map(read_what).unwrap_or_default(),
        text: str_of(o, "text"),
        ..Default::default()
    }
}

pub fn new_id() -> String {
    random_id(8)
}

pub fn routes_json(routes: &[Route]) -> Value {
    routes
        .iter()
        .map(|r| {
            let mut o = body(r);
            o.insert("id".into(), json!(r.id));
            o.insert("enabled".into(), json!(r.enabled));
            if let Some((sub, profile)) = r.servers.first() {
                o.insert("sub".into(), json!(sub));
                o.insert("profile".into(), json!(profile));
            }
            if r.servers.len() > 1 {
                o.insert("backups".into(), targets_json(&r.servers[1..]));
            }
            if !r.scope.is_empty() {
                o.insert("scope".into(), targets_json(&r.scope));
            }
            Value::Object(o)
        })
        .collect()
}

fn stored(o: &Obj) -> Route {
    let mut r = read(o);
    r.id = text_of(o, "id").unwrap_or(r.id);
    r.enabled = bool_of(o, "enabled", true);
    r.scope = targets(objects(o.get("scope")));
    if r.action == "server" {
        r.servers = targets([o].into_iter().chain(objects(o.get("backups"))));
        if r.servers.is_empty() {
            r.action = "proxy".into();
        }
    }
    r
}

fn old_rules(o: &Obj) -> Vec<Route> {
    let mut rules: Vec<Obj> = objects(o.get("rules")).cloned().collect();
    for a in objects(o.get("appServers")) {
        let app = str_of(a, "app");
        let known = rules.iter().any(|r| str_of(r, "kind") == "app" && str_of(r, "value") == app);
        if !app.is_empty() && !known && !str_of(a, "sub").is_empty() && !str_of(a, "profile").is_empty() {
            let mut r = a.clone();
            r.extend(object(json!({"kind": "app", "value": app, "action": "server"})));
            rules.push(r);
        }
    }
    let mut out: Vec<Route> = Vec::new();
    for r in &rules {
        let value = str_of(r, "value");
        let found = match str_of(r, "kind").as_str() {
            "domain" if starts_ci(value.trim(), GEOSITE) => geosite(&value).map(|v| piece(Part::Category, v)),
            "domain" => domain(&value).map(|v| piece(Part::Site, v)),
            "ip" => net(&value).map(|v| piece(Part::Net, v)),
            "app" => Part::App.read(&value).map(|v| piece(Part::App, v)),
            _ => None,
        };
        let Some(found) = found else { continue };
        let mut to = stored(r);
        match out.last_mut().filter(|x| x.action == to.action && x.servers == to.servers) {
            Some(last) => last.what = tidy([std::mem::take(&mut last.what), vec![found]].concat()),
            None => {
                to.id = format!("old{}", out.len());
                to.what = vec![found];
                out.push(to);
            }
        }
    }
    out.iter_mut().for_each(|r| r.icon = icon(&r.what));
    out
}

pub fn old_lists(o: &Obj) -> Vec<Route> {
    let list = |key: &str, part: Part| -> What {
        let text = str_of(o, key);
        tidy(text.split([',', ';', '\r', '\n']).filter_map(|v| part.read(v.trim())).map(|v| piece(part, v)).collect())
    };
    let only = str_of(o, "processesMode") == "include";
    let apps = if only {
        t("Программы через VPN", "Apps via VPN")
    } else {
        t("Программы мимо VPN", "Apps that skip the VPN")
    };
    let one = |id: &str, name: String, action: &str, what: What| Route {
        id: id.into(),
        name,
        icon: icon(&what),
        action: action.into(),
        what,
        ..Default::default()
    };
    [
        one("oldports", t("Порты напрямую", "Ports that go direct"), "direct", list("directPorts", Part::Port)),
        one("oldapps", apps, if only { "proxy" } else { "direct" }, list("processes", Part::App)),
    ]
    .into_iter()
    .filter(|r| !r.what.is_empty())
    .collect()
}

pub fn icon(what: &[Piece]) -> i64 {
    match what.first().map(|p| p.part) {
        Some(Part::App) => 4,
        Some(Part::Site | Part::Word) => 1,
        Some(Part::Net) => 18,
        Some(Part::Port) => 3,
        _ => 0,
    }
}

pub fn old_mode(o: &Obj) -> (Option<&'static str>, String) {
    let text = str_of(o, "userRules").trim().to_string();
    let last = rows(&text).last().unwrap_or_default();
    if bare(last).replace(' ', "").eq_ignore_ascii_case("MATCH,DIRECT") {
        let at = text.rfind(last).unwrap_or_default();
        return (Some("direct"), text[..at].trim().to_string());
    }
    let custom = str_of(o, "routingMode") == "custom";
    let direct = str_of(o, "rest") == "direct" && !rows(&text).any(|r| starts_ci(bare(r), "MATCH"));
    (custom.then_some(if direct { "direct" } else { "global" }), text)
}

pub fn routes_from(o: &Obj, text: String) -> Vec<Route> {
    let mut out = old_rules(o);
    out.extend(objects(o.get("sets")).map(stored));
    out.push(Route {
        id: "oldtext".into(), name: t("Свои правила mihomo", "Custom mihomo rules"), icon: 17, text, ..Default::default()
    });
    if out[out.len() - 1].empty() {
        out.pop();
    }
    out
}

pub fn link(r: &Route) -> String {
    let mut o = body(r);
    o.insert("v".into(), json!(1));
    format!("{LINK}{}", b64_url(&deflate_raw(Value::Object(o).to_string().as_bytes())))
}

pub fn is_link(text: &str) -> bool {
    starts_ci(text.trim(), LINK)
}

fn base36(mut n: u32) -> String {
    let mut out = Vec::new();
    loop {
        out.push(char::from_digit(n % 36, 36).unwrap_or('0'));
        n /= 36;
        if n == 0 {
            return out.iter().rev().collect();
        }
    }
}

pub fn link_parts(link: &str, size: usize) -> Vec<String> {
    let body = link.trim();
    let body = body.strip_prefix(LINK).unwrap_or(body);
    let hash = body.encode_utf16().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32));
    let chars: Vec<char> = body.chars().collect();
    let chunks: Vec<String> = chars.chunks(size).map(|c| c.iter().collect()).collect();
    chunks.iter().enumerate().map(|(i, c)| format!("{LINK}p/{}/{}/{}/{c}", base36(hash), i + 1, chunks.len())).collect()
}

pub fn parse_link(text: &str) -> Option<Route> {
    let t = text.trim();
    if !is_link(t) {
        return None;
    }
    let payload = before(before(&t[LINK.len()..], "#"), "?");
    let raw = inflate_raw(&unb64_url(payload).filter(|d| !d.is_empty())?, MAX_BYTES)?;
    let mut r = read(&parse_object(std::str::from_utf8(&raw).ok()?)?);
    if r.action == "server" {
        r.action = "proxy".into();
    }
    Some(r)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: &'static str,
    pub value: String,
    pub action: String,
}

impl Entry {
    pub fn text(&self) -> String {
        let prefix = match self.kind {
            "suffix" => "domain:",
            "full" => "full:",
            "keyword" => "keyword:",
            "regex" => "regexp:",
            "geosite" => "geosite:",
            "geoip" => "geoip:",
            "protocol" => "protocol:",
            _ => "",
        };
        format!("{prefix}{}", self.value)
    }
}

pub fn entry(kind: &'static str, value: impl Into<String>, action: &str) -> Entry {
    Entry { kind, value: value.into(), action: action.into() }
}

pub fn domain_entry(raw: &str, action: &str) -> Entry {
    let v = raw.trim();
    let (p, rest) = v.split_once(':').map_or((String::new(), v), |(p, r)| (p.to_lowercase(), r));
    match p.as_str() {
        "geosite" => entry("geosite", rest.to_lowercase(), action),
        "full" => entry("full", rest.to_lowercase(), action),
        "keyword" => entry("keyword", rest.to_lowercase(), action),
        "regexp" => entry("regex", rest, action),
        "domain" => entry("suffix", rest.to_lowercase(), action),
        _ => entry("suffix", v.to_lowercase(), action),
    }
}

pub fn ip_entry(raw: &str, action: &str) -> Entry {
    let v = raw.trim();
    if starts_ci(v, "geoip:") {
        let name = v[6..].to_lowercase();
        return entry("geoip", name.strip_prefix('!').unwrap_or(&name), action);
    }
    entry("cidr", v, action)
}

#[derive(Clone, Debug, Default)]
pub struct SubRules {
    pub name: String,
    pub entries: Vec<Entry>,
    pub rest: String,
}

pub fn subscription(raw: Option<&str>) -> Option<SubRules> {
    let o = parse_object(raw?)?;
    let field = |key: &str| o.get(key).or_else(|| o.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v));
    let text = |key: &str| field(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
    let list = |key: String| -> Vec<String> {
        array(field(&key)).iter().filter_map(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
    };
    let defaults = ["block", "proxy", "direct"];
    let mut order: Vec<&str> = Vec::new();
    let wanted = text("RouteOrder").to_lowercase();
    for k in wanted.split(['-', ',', ' ']).chain(defaults) {
        if let Some(d) = defaults.iter().find(|d| **d == k)
            && !order.contains(d)
        {
            order.push(d);
        }
    }
    let mut entries = Vec::new();
    for key in order {
        let prefix = format!("{}{}", key[..1].to_uppercase(), &key[1..]);
        entries.extend(list(format!("{prefix}Sites")).iter().map(|d| domain_entry(d, key)));
        entries.extend(list(format!("{prefix}Ip")).iter().map(|d| ip_entry(d, key)));
    }
    let global = match field("GlobalProxy") {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => !s.trim().eq_ignore_ascii_case("false"),
        _ => true,
    };
    Some(SubRules { name: text("Name"), entries, rest: if global { "proxy" } else { "direct" }.into() })
}

pub fn from_xray(o: &Obj) -> Vec<Entry> {
    let mut out = Vec::new();
    for r in array(o.get("rules")).iter().filter_map(Value::as_object) {
        let tag = str_of(r, "outboundTag");
        let action = if tag == "direct" || tag == "block" { tag.as_str() } else { "proxy" };
        let vals = |k: &str| array(r.get(k)).iter().map(|v| v.as_str().unwrap_or_default().to_string()).collect::<Vec<_>>();
        out.extend(vals("protocol").into_iter().map(|v| entry("protocol", v, action)));
        out.extend(vals("ip").iter().map(|v| ip_entry(v, action)));
        out.extend(vals("domain").iter().map(|v| domain_entry(v, action)));
    }
    out
}

pub fn from_config(body: &str, remarks: &str) -> Option<(Vec<Entry>, String)> {
    let configs = match serde_json::from_str(body.trim()).ok()? {
        Value::Array(a) => a,
        v @ Value::Object(_) => vec![v],
        _ => return None,
    };
    let remarks = before(remarks, "\u{1f}");
    let config = configs.iter().find(|c| remarks.is_empty() || c["remarks"].as_str().unwrap_or_default() == remarks)?;
    let rules = array(config["routing"].get("rules"));
    if rules.is_empty() {
        return None;
    }
    let kind = |tag: &str| {
        let out = array(config.get("outbounds")).iter().rev().find(|o| o["tag"].as_str().unwrap_or_default() == tag);
        out.and_then(|o| o["protocol"].as_str()).unwrap_or_default()
    };
    let list = |v: Option<&Value>| -> Vec<String> {
        match v {
            Some(Value::Array(a)) => a.iter().map(|x| x.as_str().unwrap_or_default().to_string()).collect(),
            Some(Value::String(s)) => s.split(',').filter(|x| !x.is_empty()).map(|x| x.trim().to_string()).collect(),
            _ => Vec::new(),
        }
    };
    let mut entries = Vec::new();
    let mut rest = String::new();
    for r in rules.iter().filter_map(Value::as_object) {
        if r.contains_key("inboundTag") && !r.contains_key("domain") && !r.contains_key("ip") {
            continue;
        }
        let tag = str_of(r, "outboundTag");
        let action = match kind(&tag) {
            "freedom" => "direct",
            "blackhole" => "block",
            "" if tag == "direct" || tag == "block" => &tag,
            _ => "proxy",
        };
        let (protocols, ips, domains) = (list(r.get("protocol")), list(r.get("ip")), list(r.get("domain")));
        entries.extend(protocols.iter().map(|v| entry("protocol", v, action)));
        entries.extend(ips.iter().map(|v| ip_entry(v, action)));
        entries.extend(domains.iter().map(|v| domain_entry(v, action)));
        if protocols.is_empty() && ips.is_empty() && domains.is_empty() && !r.contains_key("port") && rest.is_empty() {
            rest = action.to_string();
        }
    }
    Some((entries, rest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Settings;

    fn what(part: Part, values: &[&str]) -> What {
        values.iter().map(|v| piece(part, *v)).collect()
    }

    fn at(sub: &str, profile: &str) -> Target {
        (sub.into(), profile.into())
    }

    #[test]
    fn wrong_rows() {
        let good = "# note\nrules:\n- DOMAIN-SUFFIX,example.com,DIRECT\n'GEOSITE,youtube'\nIP-CIDR,10.0.0.0/8,DIRECT,no-resolve\n\
            DST-PORT,80/443,PROXY\nAND,((DOMAIN,a.b),(NETWORK,udp)),REJECT\nDOMAIN-REGEX,^a(b|c)$,DIRECT\nMATCH,PROXY # rest\n";
        assert_eq!(wrong_row(good), None);
        for bad in ["bad line", "DOMAIN", "DOMAIN,", "IP-CIDR,300.1.1.1/8", "DST-PORT,http", "NETWORK,icmp", "AND,(DOMAIN,a", "IP-ASN,1"] {
            assert_eq!(wrong_row(&format!("DOMAIN,a.b\n\n{bad}\nDOMAIN,c.d")), Some(3), "{bad}");
        }
    }

    #[test]
    fn a_server_inside_a_balancer_has_the_rules_of_its_balancer() {
        let body = r#"[{"remarks":"A","outbounds":[{"tag":"proxy-2","protocol":"vless"},{"tag":"direct","protocol":"freedom"}],
            "routing":{"rules":[{"domain":["domain:vk.com"],"outboundTag":"direct"},{"network":"tcp,udp","balancerTag":"b"}]}},
            {"remarks":"B","outbounds":[{"tag":"proxy","protocol":"vless"}]}]"#;
        let (entries, rest) = from_config(body, "A\u{1f}proxy-2").unwrap();
        assert_eq!((entries.len(), rest.as_str()), (1, "proxy"));
        assert!(from_config(body, "B").is_none());
    }

    fn work() -> Route {
        let sites = what(Part::Site, &["slack.com", "notion.so"]);
        let more = [what(Part::App, &["slack.exe"]), what(Part::Net, &["10.0.0.0/8"]), what(Part::Category, &["github"])].concat();
        Route {
            id: "a1".into(),
            name: "Work".into(),
            shape: 2,
            icon: 3,
            action: "direct".into(),
            what: tidy([sites, more].concat()),
            ..Default::default()
        }
    }

    fn text(routes: &[Route]) -> Vec<String> {
        lines(&mihomo(&active(routes, "", ""))).filter(|l| !l.is_empty()).map(str::to_string).collect()
    }

    fn settings(v: Value) -> Settings {
        Settings::from(&object(v))
    }

    fn all(s: &Settings) -> Vec<String> {
        lines(&s.all_rules()).filter(|l| !l.is_empty()).map(str::to_string).collect()
    }

    #[test]
    fn inputs_are_normalised() {
        assert_eq!(domain("https://www.YouTube.com/watch?v=1").as_deref(), Some("www.youtube.com"));
        assert_eq!(domain("*.x.com").as_deref(), Some("x.com"));
        assert_eq!(domain("пример.рф").as_deref(), Some("xn--e1afmkfd.xn--p1ai"));
        assert_eq!(domain("not a domain"), None);
        assert_eq!(net("1.2.3.4").as_deref(), Some("1.2.3.4/32"));
        assert_eq!(net("2001:db8::/32").as_deref(), Some("2001:db8::/32"));
        assert!(net("300.1.1.1").is_none() && net("10.0.0.0/33").is_none() && net("geoip:a b").is_none());
        assert_eq!(port("27000 - 27100 udp").as_deref(), Some("udp:27000-27100"));
        assert_eq!((port("443").as_deref(), port("tcp:22").as_deref()), (Some("443"), Some("tcp:22")));
        assert!(["70000", "90-80", "tcp 5 udp", "0", "x"].iter().all(|p| port(p).is_none()));
        assert_eq!(Part::App.read("\"C:\\Program Files (x86)\\Steam\\steam.exe\"").as_deref(), Some("steam.exe"));
        assert!(word("a").is_none() && word("a b").is_none() && word("Vk").as_deref() == Some("vk"));
    }

    #[test]
    fn guess_picks_the_kind() {
        let kind = |s: &str| guess(s).map(|p| (p.part, p.value));
        assert_eq!(kind("https://youtube.com/watch"), Some((Part::Site, "youtube.com".into())));
        assert_eq!(kind("10.0.0.0/8"), Some((Part::Net, "10.0.0.0/8".into())));
        assert_eq!(kind("GeoIP:RU"), Some((Part::Net, "geoip:ru".into())));
        assert_eq!(kind("geosite:YouTube"), Some((Part::Category, "youtube".into())));
        assert_eq!(kind("443"), Some((Part::Port, "443".into())));
        assert_eq!(kind("телеграм"), None);
        assert_eq!(kind("steam.exe"), Some((Part::App, "steam.exe".into())));
        assert_eq!(kind("\"C:\\Program Files (x86)\\Steam\\steam.exe\""), Some((Part::App, "steam.exe".into())));
        assert_eq!(kind("https://example.com/setup.exe"), Some((Part::Site, "example.com".into())));
        assert_eq!(split("a.com b.com,C:\\Program Files\\x.exe\n443"), ["a.com", "b.com", "C:\\Program Files\\x.exe", "443"]);
    }

    #[test]
    fn a_plain_route_becomes_plain_rules() {
        let off = Route { id: "b".into(), enabled: false, ..work() };
        let want = [
            "GEOSITE,github,DIRECT",
            "PROCESS-NAME,slack.exe,DIRECT",
            "DOMAIN-SUFFIX,slack.com,DIRECT",
            "DOMAIN-SUFFIX,notion.so,DIRECT",
            "IP-CIDR,10.0.0.0/8,DIRECT,no-resolve",
        ];
        assert_eq!(text(&[work(), off]), want);
        let ports = Route { action: "block".into(), what: what(Part::Port, &["udp:443", "25"]), ..Default::default() };
        assert_eq!(text(&[ports]), ["AND,((NETWORK,udp),(DST-PORT,443)),REJECT", "DST-PORT,25,REJECT"]);
        let word = Route { what: what(Part::Word, &["vk"]), ..Default::default() };
        assert_eq!(text(&[word]), ["DOMAIN-KEYWORD,vk,PROXY"]);
    }

    #[test]
    fn exceptions_wrap_the_route_in_a_block() {
        let except = [what(Part::Site, &["kinopoisk.ru"]), what(Part::Net, &["geoip:ru"]), what(Part::Port, &["udp:53"])].concat();
        let r = Route { action: "direct".into(), what: what(Part::Category, &["category-ru"]), except, ..Default::default() };
        let head = "ROUTE,DIRECT,((DOMAIN-SUFFIX,kinopoisk.ru),(GEOIP,ru),(AND,((NETWORK,udp),(DST-PORT,53))))";
        assert_eq!(text(&[r]), [head, "GEOSITE,category-ru,DIRECT", "ROUTE"]);
    }

    #[test]
    fn own_text_without_a_target_follows_the_route() {
        let own = "# note\nDOMAIN-SUFFIX,a.test\n- IP-CIDR,10.0.0.0/8,no-resolve\nGEOSITE,x,REJECT";
        let r = Route { action: "direct".into(), text: own.into(), ..Default::default() };
        let got = text(std::slice::from_ref(&r));
        assert_eq!(got, ["DOMAIN-SUFFIX,a.test,DIRECT", "IP-CIDR,10.0.0.0/8,DIRECT,no-resolve", "GEOSITE,x,REJECT"]);
        assert!(!r.own_way() && Route { text: "GEOSITE,x,REJECT".into(), ..Default::default() }.own_way());
        let hard = Route { action: "direct".into(), text: "AND,((NETWORK,udp),(DST-PORT,443))".into(), ..Default::default() };
        assert_eq!(text(&[hard]), ["ROUTE,DIRECT", "AND,((NETWORK,udp),(DST-PORT,443))", "ROUTE"]);
        assert!(text(&[Route { text: "# only a note".into(), except: what(Part::Site, &["a.b"]), ..Default::default() }]).is_empty());
    }

    #[test]
    fn servers_get_tags_and_survive_saving() {
        let to = vec![at("s", "One"), at("s", ""), at("z", "Two")];
        let except = what(Part::Site, &["a.com"]);
        let r = Route { action: "server".into(), servers: to.clone(), except, scope: vec![at("s", "")], ..work() };
        let next = Route { id: "n".into(), action: "server".into(), servers: vec![at("z", "Two")], ..work() };
        let s = Settings { routes: vec![r.clone(), next, Route { text: "GEOSITE,x,REJECT".into(), ..work() }], ..Default::default() };
        let tags = server_tags(&s.routes.iter().collect::<Vec<_>>());
        assert_eq!(tags, [(to, "rynet-app0".to_string()), (vec![at("z", "Two")], "rynet-app1".to_string())]);
        assert!(all(&s).contains(&"DOMAIN-SUFFIX,slack.com,rynet-app0".to_string()));
        assert_eq!(Settings::from(&s.to_json()).routes, s.routes);
        let bare = Route { action: "server".into(), ..work() };
        assert_eq!(Settings::from(&Settings { routes: vec![bare], ..Default::default() }.to_json()).routes[0].action, "proxy");
    }

    #[test]
    fn old_rules_become_routes_in_the_same_order() {
        let set = |id: &str, on: bool| json!({"id": id, "name": "Set", "action": "direct", "domains": ["vk.com"], "geosite": ["ru"], "enabled": on});
        let old = json!({
            "rules": [
                {"kind": "domain", "value": "youtube.com", "action": "proxy"},
                {"kind": "domain", "value": "geosite:ru-blocked", "action": "proxy"},
                {"kind": "ip", "value": "192.168.0.0/16", "action": "direct"},
                {"kind": "domain", "value": "bad value", "action": "block"},
                {"kind": "app", "value": "steam.exe", "action": "server", "sub": "s", "profile": "One", "backups": [{"sub": "s", "profile": "Two"}]},
                {"kind": "ip", "value": "geoip:ru", "action": "direct"},
            ],
            "appServers": [{"app": "curl", "sub": "s", "profile": "One"}, {"app": "steam.exe", "sub": "s", "profile": "Two"}],
            "sets": [set("one", true), set("two", false)],
            "userRules": "GEOSITE,x,REJECT\nMATCH,PROXY",
        });
        let s = settings(old.clone());
        let ids: Vec<&str> = s.routes.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["old0", "old1", "old2", "old3", "old4", "one", "two", "oldtext"]);
        let want = [
            "GEOSITE,ru-blocked,PROXY",
            "DOMAIN-SUFFIX,youtube.com,PROXY",
            "IP-CIDR,192.168.0.0/16,DIRECT,no-resolve",
            "PROCESS-NAME,steam.exe,rynet-app0",
            "GEOIP,ru,DIRECT",
            "PROCESS-NAME,curl,rynet-app1",
            "GEOSITE,ru,DIRECT",
            "DOMAIN-SUFFIX,vk.com,DIRECT",
            "GEOSITE,x,REJECT",
            "MATCH,PROXY",
        ];
        assert_eq!(all(&s), want);
        assert_eq!(s.routes[2].servers, [at("s", "One"), at("s", "Two")]);
        assert_eq!(s.routes.iter().map(|r| r.icon).collect::<Vec<_>>(), [0, 18, 4, 18, 4, 0, 0, 17]);
        assert_eq!(settings(old).routes, s.routes);
        let saved = s.to_json();
        assert!(!saved.contains_key("rules") && !saved.contains_key("userRules"));
        assert_eq!(Settings::from(&saved), s);
    }

    #[test]
    fn old_programs_and_ports_become_routes() {
        let old = json!({
            "routingMode": "smart", "routingFor": {"a": "global"}, "directPorts": "443, 8000-8100; bad",
            "processes": "chrome.exe, My App.exe", "sets": [{"id": "x", "name": "X", "action": "block", "domains": ["a.com"]}],
        });
        let s = settings(old.clone());
        assert_eq!(s.routes.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["oldports", "oldapps", "x"]);
        assert_eq!((s.routing.as_str(), s.routing_for.len()), ("smart", 1));
        let want = [
            "DST-PORT,443,DIRECT",
            "DST-PORT,8000-8100,DIRECT",
            "PROCESS-NAME,chrome.exe,DIRECT",
            "PROCESS-NAME,My App.exe,DIRECT",
            "DOMAIN-SUFFIX,a.com,REJECT",
        ];
        assert_eq!(all(&s), want);
        assert_eq!(Settings::from(&s.to_json()), s);
        assert_eq!(settings(json!({"processes": "", "directPorts": "", "routingMode": "smart"})).routes, []);
        let mut only = object(old);
        only.insert("processesMode".into(), json!("include"));
        let s = Settings::from(&only);
        assert_eq!((s.routing.as_str(), s.routing_for.len()), ("direct", 0));
        assert!(all(&s).contains(&"PROCESS-NAME,chrome.exe,PROXY".to_string()));
        let mut again = s.to_json();
        again.insert("processes".into(), json!("steam.exe"));
        let ids = Settings::from(&again).routes.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids, ["oldapps", "oldports", "x"]);
    }

    #[test]
    fn old_modes_migrate() {
        let mode = |v: Value| {
            let s = settings(v);
            (s.routing.clone(), s.all_rules())
        };
        let is = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            mode(json!({"routingMode": "custom", "rest": "direct", "userRules": "GEOSITE,x,REJECT"})),
            is("direct", "GEOSITE,x,REJECT")
        );
        assert_eq!(mode(json!({"routingMode": "smart", "userRules": "GEOSITE,x,PROXY\n- MATCH, DIRECT"})), is("direct", "GEOSITE,x,PROXY"));
        assert_eq!(mode(json!({"routingMode": "custom"})), is("global", ""));
        assert_eq!(mode(json!({"routingMode": "smart"})), is("smart", ""));
    }

    #[test]
    fn scope_and_own_mode_follow_the_server() {
        let r = |id: &str, scope: &[Target]| Route { id: id.into(), scope: scope.to_vec(), ..work() };
        let mut s = Settings {
            routing: "smart".into(),
            routing_for: [("b".to_string(), "global".to_string())].into(),
            routes: vec![r("all", &[]), r("sub", &[at("a", "")]), r("one", &[at("a", "One"), at("b", "Two")])],
            ..Default::default()
        };
        let ids = |s: &Settings| s.active().iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        (s.sub, s.profile) = (Some("a".into()), Some("One".into()));
        assert_eq!((ids(&s), s.mode("a")), (vec!["all".to_string(), "sub".into(), "one".into()], "smart"));
        s.profile = Some("Two".into());
        assert_eq!(ids(&s), ["all", "sub"]);
        s.sub = Some("b".into());
        assert_eq!((ids(&s), s.mode("b")), (vec!["all".to_string(), "one".into()], "global"));
        assert_eq!(Settings::from(&s.to_json()), s);
        s.rename_server("b", "Two", "New");
        assert!(ids(&s).len() == 1 && s.routes[2].scope[1] == at("b", "New"));
        s.forget_sub("a");
        assert!(!s.routes[1].enabled && s.routes[2].enabled && s.routes[2].scope == [at("b", "New")]);
        s.forget_sub("b");
        assert!(s.routing_for.is_empty() && !s.routes[2].enabled && s.routes[0].enabled);
    }

    #[test]
    fn narrow_routes_go_on_top_and_broad_ones_to_the_end() {
        let one = |id: &str, what: What| Route { id: id.into(), what, ..Default::default() };
        let ids = |l: &[Route]| l.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        let mut all = vec![work()];
        put(&mut all, one("site", what(Part::Site, &["a.com"])));
        put(&mut all, one("list", what(Part::Category, &["category-ru"])));
        put(&mut all, one("tube", what(Part::Category, &["youtube"])));
        assert_eq!(ids(&all), ["tube", "site", "a1", "list"]);
        put(&mut all, one("site", What::new()));
        assert_eq!(ids(&all), ["tube", "site", "a1", "list"]);
    }

    #[test]
    fn links_round_trip_and_old_ones_open() {
        let except = what(Part::Port, &["tcp:443"]);
        let r = Route {
            action: "server".into(),
            servers: vec![at("s", "One")],
            scope: vec![at("s", "")],
            except,
            text: "MATCH,DIRECT".into(),
            ..work()
        };
        let got = parse_link(&link(&r)).unwrap();
        assert!(got.id != r.id && got.servers.is_empty() && got.scope.is_empty() && got.action == "proxy");
        assert_eq!((&got.what, &got.except, &got.text, &got.name), (&r.what, &r.except, &r.text, &r.name));
        let old = json!({"v": 1, "name": "Old", "shape": 1, "icon": 5, "action": "block", "domains": ["A.com", "a.com"], "procs": [], "ips": ["geoip:ru"], "geosite": ["ads"]});
        let old = parse_link(&format!("{LINK}{}#x", b64_url(&deflate_raw(old.to_string().as_bytes())))).unwrap();
        assert_eq!((old.action.as_str(), old.icon, old.what.len()), ("block", 5, 3));
        assert!(parse_link("rynet://set/!!!").is_none() && !is_link("https://a.com"));
        let whole = link(&r);
        let parts = link_parts(&whole, 20);
        let joined: String = parts.iter().map(|p| p.rsplit('/').next().unwrap()).collect();
        assert_eq!(format!("{LINK}{joined}"), whole);
    }

    #[test]
    fn toggles() {
        let (a, b) = (what(Part::Site, &["a.com"]), what(Part::Category, &["x"]));
        let both = toggled(a.clone(), &b);
        assert_eq!(both, [b.clone(), a.clone()].concat());
        assert_eq!(toggled(both, &b), a);
        assert!(!holds(&a, &[]) && without(a.clone(), &a).is_empty());
    }

    #[test]
    fn entries_for_checks() {
        let text = "DOMAIN,a.com,DIRECT\nGEOIP,RU\nAND,((X)),PROXY".to_string();
        let (own, not) = Route {
            action: "block".into(),
            what: what(Part::Port, &["25"]),
            except: what(Part::Site, &["b.com"]),
            text,
            ..Default::default()
        }
        .entries();
        assert_eq!(own, [entry("full", "a.com", "direct"), entry("geoip", "ru", "block")]);
        assert_eq!(not, [entry("suffix", "b.com", "")]);
    }
}
