use std::{
    collections::{HashMap, HashSet},
    net::SocketAddr,
    path::PathBuf,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use rv_config::Profile;
use rv_core::geo::GeoData;
use serde_json::{Value, json};

pub const DIRECT: &str = "DIRECT";
pub const REJECT: &str = "REJECT";
const DEFAULT_URL: &str = "https://www.gstatic.com/generate_204";

#[derive(Clone, Debug)]
pub struct Subscription {
    pub name: String,
    pub url: String,
    pub interval: Duration,
    pub agent: String,
    pub headers: Vec<(String, String)>,
    pub exclude: Option<Pattern>,
}

#[derive(Clone, Debug)]
pub struct Provider {
    pub name: String,
    pub proxy: Option<String>,
    pub url: String,
    pub behavior: String,
    pub format: String,
    pub interval: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Select,
    UrlTest,
    Fallback,
    LoadBalance,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Select => "Selector",
            Kind::UrlTest => "URLTest",
            Kind::Fallback => "Fallback",
            Kind::LoadBalance => "LoadBalance",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Group {
    pub name: String,
    pub kind: Kind,
    pub proxies: Vec<String>,
    pub uses: Vec<String>,
    pub filter: Vec<Pattern>,
    pub exclude: Option<Pattern>,
    pub url: String,
    pub interval: Duration,
    pub tolerance: Duration,
    pub timeout: Duration,
    pub sticky: bool,
}

#[derive(Clone, Debug)]
pub struct Pattern {
    re: regex_lite::Regex,
    fold: bool,
}

impl Pattern {
    pub fn new(source: &str) -> Result<Self> {
        let (fold, body) = match source.strip_prefix("(?i)") {
            Some(b) => (true, b.to_lowercase()),
            None => (false, source.to_string()),
        };
        let re = regex_lite::Regex::new(&body).with_context(|| format!("bad filter {source:?}"))?;
        Ok(Self { re, fold })
    }
    pub fn matches(&self, s: &str) -> bool {
        if self.fold { self.re.is_match(&s.to_lowercase()) } else { self.re.is_match(s) }
    }
}

#[derive(Clone, Debug)]
pub struct Dns {
    pub fake_range: std::net::Ipv4Addr,
    pub fake_ip_filter: Vec<String>,
    pub nameservers: Vec<String>,
    pub policy: Vec<(String, Vec<String>)>,
}

#[derive(Clone, Debug)]
pub struct Api {
    pub listen: SocketAddr,
    pub secret: String,
}

fn port_ranges(v: &Value) -> Result<Vec<(u16, u16)>> {
    let mut out = Vec::new();
    for x in v.as_array().context("sniffPorts: expected a list")? {
        let r = match x {
            Value::Number(n) => {
                let p = u16::try_from(n.as_u64().context("sniffPorts: bad port")?)?;
                (p, p)
            }
            Value::String(s) => {
                let (a, b) = s.split_once('-').unwrap_or((s, s));
                (a.trim().parse().context("sniffPorts: bad port")?, b.trim().parse().context("sniffPorts: bad port")?)
            }
            _ => bail!("sniffPorts: expected ports or \"a-b\" ranges"),
        };
        ensure!(r.0 <= r.1, "sniffPorts: bad range");
        out.push(r);
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct RouterConfig {
    pub subscriptions: Vec<Subscription>,
    pub links: Vec<String>,
    pub groups: Vec<Group>,
    pub providers: Vec<Provider>,
    pub geoip: Vec<Provider>,
    pub rules: Vec<String>,
    pub dns: Dns,
    pub api: Option<Api>,
    pub mixed: Option<SocketAddr>,
    pub cache: PathBuf,
    pub sniff_ports: Vec<(u16, u16)>,
}

fn secs(v: &Value, key: &str, default: u64) -> Result<Duration> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(Duration::from_secs(default)),
        Some(n) => Ok(Duration::from_secs(n.as_u64().with_context(|| format!("{key}: expected seconds"))?)),
    }
}

fn millis(v: &Value, key: &str, default: u64) -> Result<Duration> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(Duration::from_millis(default)),
        Some(n) => Ok(Duration::from_millis(n.as_u64().with_context(|| format!("{key}: expected milliseconds"))?)),
    }
}

fn strings(v: &Value, key: &str) -> Result<Vec<String>> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::String(s)) => Ok(vec![s.clone()]),
        Some(Value::Array(a)) => {
            a.iter().map(|x| x.as_str().map(str::to_owned).with_context(|| format!("{key}: expected strings"))).collect()
        }
        _ => bail!("{key}: expected a string list"),
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.trim().is_empty()).with_context(|| format!("missing {key}"))
}

fn provider(name: &str, v: &Value) -> Result<Provider> {
    let url = text(v, "url")?.to_string();
    let format = v
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or(if url.ends_with(".mrs") {
            "mrs"
        } else if url.ends_with(".yaml") || url.ends_with(".yml") {
            "yaml"
        } else {
            "text"
        })
        .to_ascii_lowercase();
    let behavior = v.get("behavior").and_then(Value::as_str).unwrap_or("auto").to_ascii_lowercase();
    ensure!(
        matches!(behavior.as_str(), "domain" | "ipcidr" | "classical" | "auto"),
        "provider {name}: behavior must be domain, ipcidr or classical"
    );
    ensure!(matches!(format.as_str(), "mrs" | "yaml" | "text"), "provider {name}: format must be mrs, yaml or text");
    ensure!(format != "mrs" || matches!(behavior.as_str(), "domain" | "ipcidr"), "provider {name}: mrs holds only domain or ipcidr sets");
    let proxy = v.get("proxy").and_then(Value::as_str).filter(|s| !s.is_empty() && *s != DIRECT).map(str::to_owned);
    Ok(Provider { name: name.to_string(), proxy, url, behavior, format, interval: secs(v, "interval", 86400)? })
}

impl RouterConfig {
    pub fn parse(text_json: &str) -> Result<Self> {
        let v: Value = serde_json::from_str(text_json).map_err(|e| anyhow::anyhow!("invalid JSON at {}:{}", e.line(), e.column()))?;
        ensure!(v.is_object(), "expected a JSON object");
        let mut subscriptions = Vec::new();
        for (name, s) in v.get("subscriptions").and_then(Value::as_object).into_iter().flatten() {
            subscriptions.push(Subscription {
                name: name.clone(),
                url: text(s, "url")?.to_string(),
                interval: secs(s, "interval", 21600)?,
                agent: s.get("userAgent").and_then(Value::as_str).unwrap_or("Happ/4.3.0").to_string(),
                headers: s
                    .get("headers")
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                    .collect(),
                exclude: s.get("exclude").and_then(Value::as_str).map(Pattern::new).transpose()?,
            });
        }
        let mut groups = Vec::new();
        for g in v.get("groups").and_then(Value::as_array).into_iter().flatten() {
            let name = text(g, "name")?.to_string();
            let kind = match text(g, "type")? {
                "select" => Kind::Select,
                "url-test" => Kind::UrlTest,
                "fallback" => Kind::Fallback,
                "load-balance" => Kind::LoadBalance,
                t => bail!("group {name}: unsupported type {t}"),
            };
            let strategy = g.get("strategy").and_then(Value::as_str).unwrap_or("consistent-hashing");
            ensure!(
                kind != Kind::LoadBalance || matches!(strategy, "sticky-sessions" | "consistent-hashing"),
                "group {name}: unsupported strategy {strategy}"
            );
            let filter = strings(g, "filter")?
                .iter()
                .flat_map(|f| f.split('`').map(str::to_owned).collect::<Vec<_>>())
                .filter(|f| !f.is_empty())
                .map(|f| Pattern::new(&f))
                .collect::<Result<_>>()?;
            groups.push(Group {
                proxies: strings(g, "proxies")?,
                uses: strings(g, "use")?,
                filter,
                exclude: g.get("excludeFilter").and_then(Value::as_str).filter(|s| !s.is_empty()).map(Pattern::new).transpose()?,
                url: g.get("url").and_then(Value::as_str).unwrap_or(DEFAULT_URL).to_string(),
                interval: secs(g, "interval", 300)?.max(Duration::from_secs(10)),
                tolerance: millis(g, "tolerance", 0)?,
                timeout: millis(g, "timeout", 5000)?.clamp(Duration::from_millis(500), Duration::from_secs(30)),
                sticky: kind == Kind::LoadBalance,
                name,
                kind,
            });
        }
        let providers = v
            .get("ruleProviders")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(n, p)| provider(n, p))
            .collect::<Result<Vec<_>>>()?;
        let geoip = v
            .get("geoip")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(n, p)| {
                let mut p = p.clone();
                p["behavior"] = json!("ipcidr");
                provider(&n.to_ascii_lowercase(), &p)
            })
            .collect::<Result<Vec<_>>>()?;
        let d = v.get("dns").cloned().unwrap_or(Value::Null);
        let dns = Dns {
            fake_range: match d.get("fakeIpRange").and_then(Value::as_str) {
                Some(r) => r.split('/').next().unwrap_or(r).parse().context("dns.fakeIpRange: expected an IPv4 range")?,
                None => std::net::Ipv4Addr::new(198, 18, 0, 0),
            },
            fake_ip_filter: strings(&d, "fakeIpFilter")?,
            nameservers: strings(&d, "nameserver")?,
            policy: d
                .get("policy")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .map(|(k, v)| {
                    Ok((
                        k.clone(),
                        match v {
                            Value::String(s) => vec![s.clone()],
                            Value::Array(a) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
                            _ => bail!("dns.policy {k}: expected servers"),
                        },
                    ))
                })
                .collect::<Result<_>>()?,
        };
        let api = match v.get("api") {
            Some(a) if !a.is_null() => Some(Api {
                listen: text(a, "listen")?.parse().context("api.listen: expected ip:port")?,
                secret: a.get("secret").and_then(Value::as_str).unwrap_or("").to_string(),
            }),
            _ => None,
        };
        let cfg = Self {
            subscriptions,
            links: strings(&v, "proxies")?,
            groups,
            providers,
            geoip,
            rules: strings(&v, "rules")?,
            dns,
            api,
            mixed: v.get("mixed").and_then(Value::as_str).map(|s| s.parse().context("mixed: expected ip:port")).transpose()?,
            cache: PathBuf::from(v.get("cache").and_then(Value::as_str).unwrap_or("/var/lib/rynet-router")),
            sniff_ports: match v.get("sniffPorts") {
                Some(p) if !p.is_null() => port_ranges(p)?,
                _ => vec![(80, 80), (443, 443), (8080, 8880), (8443, 8443)],
            },
        };
        cfg.check()?;
        Ok(cfg)
    }

    fn check(&self) -> Result<()> {
        let mut names = HashSet::new();
        for n in self.groups.iter().map(|g| g.name.as_str()) {
            ensure!(n != DIRECT && n != REJECT && names.insert(n), "group {n}: duplicate or reserved name");
        }
        let subs: HashSet<_> = self.subscriptions.iter().map(|s| s.name.as_str()).collect();
        for g in &self.groups {
            for u in &g.uses {
                ensure!(subs.contains(u.as_str()), "group {}: unknown subscription {u}", g.name);
            }
            ensure!(!g.proxies.is_empty() || !g.uses.is_empty(), "group {}: no members", g.name);
        }
        let mut seen = HashSet::new();
        for p in &self.providers {
            ensure!(seen.insert(p.name.as_str()), "duplicate provider {}", p.name);
            if let Some(g) = &p.proxy {
                ensure!(self.group(g).is_some(), "provider {}: proxy {g} is not a group", p.name);
            }
        }
        ensure!(!self.rules.is_empty(), "no rules");
        Ok(())
    }

    pub fn group(&self, name: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.name == name)
    }
}

pub struct Node {
    pub name: String,
    pub source: String,
    pub kind: String,
}

pub struct Built {
    pub profile: Profile,
    pub geo: GeoData,
    pub fake_ip_filter: Vec<String>,
    pub nodes: Vec<Node>,
    pub members: HashMap<String, Vec<String>>,
    pub warnings: Vec<String>,
    pub rule_count: usize,
    pub sums: HashMap<String, String>,
}

fn node_kind(v: &Value) -> &str {
    v.get("protocol").and_then(Value::as_str).unwrap_or("")
}

fn is_proxy(v: &Value) -> bool {
    !matches!(node_kind(v), "freedom" | "blackhole" | "dns" | "loopback" | "")
}

pub fn nodes_from(sub: &str, body: &str, exclude: Option<&Pattern>, out: &mut Vec<(Node, Value)>, warnings: &mut Vec<String>) {
    let values = match rv_config::subscription_values(body) {
        Ok(v) => v,
        Err(e) => {
            warnings.push(format!("subscription {sub}: {e}"));
            return;
        }
    };
    for v in values {
        let name = v.get("remarks").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let proxies: Vec<&Value> = v.get("outbounds").and_then(Value::as_array).into_iter().flatten().filter(|o| is_proxy(o)).collect();
        let [ob] = proxies.as_slice() else { continue };
        if name.is_empty() || exclude.is_some_and(|p| p.matches(&name)) {
            continue;
        }
        if ob.pointer("/streamSettings/sockopt/dialerProxy").and_then(Value::as_str).is_some_and(|s| !s.is_empty()) {
            warnings.push(format!("subscription {sub}: {name} needs a chained outbound, skipped"));
            continue;
        }
        let mut name = name;
        if out.iter().any(|(n, _)| n.name == name) {
            let base = name.clone();
            name = (2..).map(|i| format!("{base} ({i})")).find(|c| !out.iter().any(|(n, _)| &n.name == c)).unwrap();
        }
        let mut ob = (*ob).clone();
        ob["tag"] = json!(name);
        out.push((Node { kind: node_kind(&ob).to_string(), name, source: sub.to_string() }, ob));
    }
}

fn members(cfg: &RouterConfig, g: &Group, nodes: &[Node]) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for p in &g.proxies {
        let known = p == DIRECT || p == REJECT || cfg.group(p).is_some() || nodes.iter().any(|n| &n.name == p);
        ensure!(known, "group {}: unknown member {p}", g.name);
        out.push(p.clone());
    }
    let from: Vec<&Node> =
        nodes.iter().filter(|n| g.uses.contains(&n.source)).filter(|n| !g.exclude.as_ref().is_some_and(|e| e.matches(&n.name))).collect();
    if g.filter.is_empty() {
        out.extend(from.iter().map(|n| n.name.clone()));
    } else {
        for f in &g.filter {
            for n in &from {
                if f.matches(&n.name) && !out.contains(&n.name) {
                    out.push(n.name.clone());
                }
            }
        }
    }
    Ok(out)
}

pub fn leaves(name: &str, members: &HashMap<String, Vec<String>>, seen: &mut Vec<String>, out: &mut Vec<String>) {
    match members.get(name) {
        Some(list) => {
            if seen.iter().any(|s| s == name) {
                return;
            }
            seen.push(name.to_string());
            for m in list {
                leaves(m, members, seen, out);
            }
            seen.pop();
        }
        None => {
            if !out.iter().any(|x| x == name) {
                out.push(name.to_string());
            }
        }
    }
}

fn cycle(name: &str, members: &HashMap<String, Vec<String>>, path: &mut Vec<String>) -> Result<()> {
    if path.iter().any(|p| p == name) {
        bail!("group loop: {} > {name}", path.join(" > "));
    }
    let Some(list) = members.get(name) else { return Ok(()) };
    path.push(name.to_string());
    for m in list {
        cycle(m, members, path)?;
    }
    path.pop();
    Ok(())
}

fn domain_pattern(p: &str) -> String {
    let p = p.trim().to_ascii_lowercase();
    if let Some(d) = p.strip_prefix("+.") {
        return format!("domain:{d}");
    }
    if let Some(d) = p.strip_prefix('.') {
        return format!("domain:{d}");
    }
    if p.contains('*') {
        let re: String =
            p.split('.').map(|l| if l == "*" { "[^.]+".to_string() } else { regex_lite::escape(l) }).collect::<Vec<_>>().join("\\.");
        return format!("regexp:^{re}$");
    }
    format!("full:{p}")
}

fn nameserver(s: &str) -> Result<String> {
    ensure!(!s.contains('#'), "dns server {s}: per-server outbound is not supported");
    let s = s.trim();
    let (scheme, rest) = match s.split_once("://") {
        Some((a, b)) => (a.to_ascii_lowercase(), b),
        None => ("udp".to_string(), s),
    };
    let scheme = match scheme.as_str() {
        "udp" | "tcp" | "tls" | "https" | "quic" => scheme,
        "dhcp" | "system" => bail!("dns server {s}: system resolvers are not supported"),
        _ => bail!("dns server {s}: unsupported scheme"),
    };
    Ok(format!("{scheme}+local://{rest}"))
}

pub struct Tables {
    pub providers: HashMap<String, (String, Vec<(std::net::IpAddr, u8)>)>,
    pub geoip: HashMap<String, Vec<(std::net::IpAddr, u8)>>,
}

pub fn build(
    cfg: &RouterConfig,
    subs: &HashMap<String, String>,
    mut tables: Tables,
    previous: Option<&crate::router::Config>,
) -> Result<Built> {
    let mut warnings = Vec::new();
    let mut found = Vec::new();
    for s in &cfg.subscriptions {
        match subs.get(&s.name) {
            Some(body) => nodes_from(&s.name, body, s.exclude.as_ref(), &mut found, &mut warnings),
            None => warnings.push(format!("subscription {}: not downloaded yet", s.name)),
        }
    }
    for (i, link) in cfg.links.iter().enumerate() {
        nodes_from(&format!("proxies[{i}]"), link, None, &mut found, &mut warnings);
    }
    for (n, _) in &found {
        ensure!(n.name != DIRECT && n.name != REJECT && cfg.group(&n.name).is_none(), "server name {} clashes with a group", n.name);
    }
    let nodes: Vec<Node> =
        found.iter().map(|(n, _)| Node { name: n.name.clone(), source: n.source.clone(), kind: n.kind.clone() }).collect();
    let mut members = HashMap::new();
    for g in &cfg.groups {
        members.insert(g.name.clone(), members_or_empty(cfg, g, &nodes, &mut warnings)?);
    }
    for g in &cfg.groups {
        cycle(&g.name, &members, &mut Vec::new())?;
    }
    let mut outbounds = vec![
        json!({"tag": REJECT, "protocol": "blackhole", "settings": {}}),
        json!({"tag": DIRECT, "protocol": "freedom", "settings": {}}),
    ];
    outbounds.extend(found.into_iter().map(|(_, v)| v));
    let mut balancers = Vec::new();
    for g in &cfg.groups {
        let mut list = Vec::new();
        leaves(&g.name, &members, &mut Vec::new(), &mut list);
        if list.is_empty() {
            list.push(REJECT.to_string());
        }
        balancers.push(json!({"tag": g.name, "selector": list, "exact": true, "strategy": {"type": "managed", "sticky": g.sticky}}));
    }

    let mut geo = GeoData::default();
    let mut sums = HashMap::new();
    let mut text = String::new();
    for rule in &cfg.rules {
        let parts: Vec<&str> = rule.splitn(4, ',').map(str::trim).collect();
        if parts.first().is_some_and(|k| k.eq_ignore_ascii_case("RULE-SET")) {
            let (Some(name), Some(target)) = (parts.get(1), parts.get(2)) else { bail!("bad rule {rule}") };
            let p = cfg.providers.iter().find(|p| p.name == *name).with_context(|| format!("rule {rule}: unknown provider {name}"))?;
            let url = format!("rynet-provider://{name}");
            let key = rv_rules::mihomo::rule_set_key(&url);
            if !geo.geoip.contains_key(&key) {
                let (domains, c) = tables.providers.remove(*name).unwrap_or_else(|| {
                    warnings.push(format!("provider {name}: not downloaded yet, its rule matches nothing"));
                    Default::default()
                });
                let sum = rv_rules::mihomo::rule_set_key(&domains);
                let shared = previous.is_some_and(|old| old.sums.get(&key) == Some(&sum) && geo.share_site(&old.geo, &key));
                if !shared {
                    let mut site = rv_rules::SiteBuilder::new(&key);
                    for l in domains.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
                        site.push(&rv_core::geo::domain(l), &geo);
                    }
                    geo.add_site(&key, site).with_context(|| format!("provider {name}"))?;
                }
                drop(domains);
                sums.insert(key.clone(), sum);
                geo.geoip.insert(key.clone(), c);
            }
            let behavior = match p.behavior.as_str() {
                "domain" if geo.geoip.get(&key).is_none_or(Vec::is_empty) => "domain",
                "ipcidr" => "ipcidr",
                _ => "classical",
            };
            text.push_str(&format!("RULE-SET,{url},{target},{behavior}\n"));
        } else {
            text.push_str(rule);
            text.push('\n');
        }
    }
    for (code, list) in tables.geoip.drain() {
        geo.geoip.insert(code, list);
    }
    let groups: HashSet<&str> = cfg.groups.iter().map(|g| g.name.as_str()).collect();
    let targets = rv_rules::mihomo::Targets {
        direct: DIRECT.into(),
        reject: REJECT.into(),
        proxy: "PROXY".into(),
        known: cfg.groups.iter().map(|g| g.name.clone()).chain(nodes.iter().map(|n| n.name.clone())).collect(),
    };
    let t = rv_rules::mihomo::translate(&text, &targets);
    if let Some(w) = t.warnings.first() {
        bail!("rules: {w}{}", if t.warnings.len() > 1 { format!(" (+{} more)", t.warnings.len() - 1) } else { String::new() });
    }
    let mut rules = t.rules;
    for r in &mut rules {
        let Some(o) = r.as_object_mut() else { continue };
        let target = o.get("outboundTag").and_then(Value::as_str).unwrap_or_default().to_string();
        ensure!(
            target == DIRECT || target == REJECT || groups.contains(target.as_str()) || nodes.iter().any(|n| n.name == target),
            "rule target {target} is not a group, server, DIRECT or REJECT"
        );
        if groups.contains(target.as_str()) {
            o.remove("outboundTag");
            o.insert("balancerTag".into(), json!(target));
        }
    }
    let rule_count = cfg.rules.len();
    let ends = cfg
        .rules
        .last()
        .is_some_and(|r| r.split(',').next().is_some_and(|k| matches!(k.trim().to_ascii_uppercase().as_str(), "MATCH" | "FINAL")));
    if !ends {
        warnings.push("rules do not end with MATCH: unmatched connections are rejected".into());
    }

    let mut servers = Vec::new();
    for (pattern, list) in &cfg.dns.policy {
        for s in list {
            servers.push(json!({"address": nameserver(s)?, "domains": [domain_pattern(pattern)], "skipFallback": true}));
        }
    }
    for s in &cfg.dns.nameservers {
        servers.push(json!(nameserver(s)?));
    }
    ensure!(!cfg.dns.nameservers.is_empty(), "dns.nameserver is empty");
    let fake_ip_filter = cfg.dns.fake_ip_filter.iter().map(|p| domain_pattern(p)).collect();
    let profile_json = json!({
        "remarks": "rynet-router",
        "outbounds": outbounds,
        "dns": {"servers": servers, "queryStrategy": "UseIPv4"},
        "routing": {"domainStrategy": "AsIs", "rules": rules, "balancers": balancers},
    });
    let mut profiles = rv_config::parse_subscription(&profile_json.to_string()).map_err(|e| anyhow::anyhow!("profile: {e}"))?;
    ensure!(profiles.len() == 1, "profile: expected one");
    let profile = profiles.remove(0);
    for ob in &profile.outbounds {
        if matches!(ob.kind, rv_config::OutboundKind::Unsupported { .. } | rv_config::OutboundKind::Plugin { .. }) {
            warnings.push(format!("server {}: unsupported settings, connections to it are rejected", ob.tag));
        }
    }
    Ok(Built { profile, geo, fake_ip_filter, nodes, members, warnings, rule_count, sums })
}

fn members_or_empty(cfg: &RouterConfig, g: &Group, nodes: &[Node], warnings: &mut Vec<String>) -> Result<Vec<String>> {
    let m = members(cfg, g, nodes)?;
    if m.is_empty() {
        warnings.push(format!("group {}: no servers match", g.name));
    }
    Ok(m)
}

pub fn parse_provider(p: &Provider, data: &[u8]) -> Result<(String, Vec<(std::net::IpAddr, u8)>)> {
    if p.format == "mrs" {
        return Ok(match crate::mrs::parse(data)? {
            crate::mrs::Set::Domains(d) => {
                ensure!(p.behavior == "domain", "provider {}: mrs holds domains, behavior is {}", p.name, p.behavior);
                (d, Vec::new())
            }
            crate::mrs::Set::Cidrs(c) => {
                ensure!(p.behavior == "ipcidr", "provider {}: mrs holds addresses, behavior is {}", p.name, p.behavior);
                (String::new(), c)
            }
        });
    }
    let text = std::str::from_utf8(data).with_context(|| format!("provider {}: not UTF-8", p.name))?;
    let (domains, cidrs) = rv_rules::mihomo::parse_rule_set(text, Some(p.behavior.as_str()).filter(|b| *b != "auto"));
    let mut out = String::new();
    for d in domains {
        let line = if let Some(x) = d.strip_prefix("domain:") {
            crate::idna::to_ascii(x).map(|x| format!("+.{x}"))
        } else if let Some(x) = d.strip_prefix("full:") {
            crate::idna::to_ascii(x)
        } else {
            Some(d)
        };
        if let Some(l) = line {
            out.push_str(&l);
            out.push('\n');
        }
    }
    Ok((out, cidrs))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(name: &str) -> String {
        format!("vless://9205c503-358f-4d8d-a081-20c98eddf64a@192.0.2.1:443?type=tcp&security=none#{name}")
    }

    pub fn sample() -> Value {
        json!({
            "subscriptions": {"sub": {"url": "http://127.0.0.1:1/sub"}},
            "groups": [
                {"name": "FI", "type": "url-test", "use": ["sub"], "filter": "^Finland$", "tolerance": 50},
                {"name": "GAME", "type": "url-test", "use": ["sub"], "filter": "(?i)для игр"},
                {"name": "PROXY", "type": "load-balance", "use": ["sub"], "strategy": "sticky-sessions", "excludeFilter": "(?i)для игр"},
                {"name": "YT", "type": "fallback", "proxies": ["FI", "PROXY"]},
                {"name": "PICK", "type": "select", "proxies": ["DIRECT"], "use": ["sub"], "filter": "^Estonia$`^Finland$"}
            ],
            "ruleProviders": {"list": {"url": "http://127.0.0.1:1/list.txt", "behavior": "domain", "format": "text"}},
            "rules": ["DOMAIN-SUFFIX,ru,DIRECT", "RULE-SET,list,YT", "AND,((DST-PORT,443),(NETWORK,UDP)),REJECT", "GEOIP,RU,DIRECT,no-resolve", "MATCH,PROXY"],
            "geoip": {"RU": {"url": "http://127.0.0.1:1/ru.list"}},
            "dns": {"nameserver": ["https://1.1.1.1/dns-query"], "policy": {"+.ru": ["77.88.8.8"]}, "fakeIpFilter": ["+.lan", "time.*.com"]}
        })
    }

    fn subs() -> HashMap<String, String> {
        let body = [link("Finland"), link("Estonia"), link("Estonia 2"), link("Estonia [Для игр]")].join("\n");
        HashMap::from([("sub".to_string(), body)])
    }

    fn tables() -> Tables {
        Tables {
            providers: HashMap::from([("list".to_string(), ("+.youtube.com\n".to_string(), Vec::new()))]),
            geoip: HashMap::from([("ru".to_string(), vec![("5.0.0.0".parse().unwrap(), 8)])]),
        }
    }

    #[test]
    fn members_follow_mihomo_order_and_filters() {
        let cfg = RouterConfig::parse(&sample().to_string()).unwrap();
        let b = build(&cfg, &subs(), tables(), None).unwrap();
        assert_eq!(b.members["FI"], ["Finland"]);
        assert_eq!(b.members["GAME"], ["Estonia [Для игр]"]);
        assert_eq!(b.members["PROXY"], ["Finland", "Estonia", "Estonia 2"]);
        assert_eq!(b.members["YT"], ["FI", "PROXY"]);
        assert_eq!(b.members["PICK"], ["DIRECT", "Estonia", "Finland"]);
        let mut l = Vec::new();
        leaves("YT", &b.members, &mut Vec::new(), &mut l);
        assert_eq!(l, ["Finland", "Estonia", "Estonia 2"]);
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    }

    #[test]
    fn rejects_unknown_targets_loops_and_bad_filters() {
        for (ptr, v) in [
            ("/rules/0", json!("DOMAIN,x.test,NOPE")),
            ("/groups/3/proxies", json!(["YT"])),
            ("/groups/0/filter", json!("(")),
            ("/groups/0/type", json!("relay")),
            ("/rules/1", json!("RULE-SET,missing,DIRECT")),
            ("/dns/nameserver", json!(["dhcp://eth0"])),
        ] {
            let mut v2 = sample();
            *v2.pointer_mut(ptr).unwrap() = v;
            let r = RouterConfig::parse(&v2.to_string()).and_then(|c| build(&c, &subs(), tables(), None));
            assert!(r.is_err(), "{ptr}");
        }
    }

    #[test]
    fn mixed_text_lists_match_names_and_networks() {
        for behavior in [Some("domain"), Some("auto"), None] {
            let mut v = sample();
            v["ruleProviders"]["list"] = json!({"url": "http://127.0.0.1:1/list.txt", "format": "text"});
            if let Some(b) = behavior {
                v["ruleProviders"]["list"]["behavior"] = json!(b);
            }
            let cfg = RouterConfig::parse(&v.to_string()).unwrap();
            let list = parse_provider(&cfg.providers[0], b"telegram.org\n91.108.4.0/22\n").unwrap();
            assert_eq!(list, ("+.telegram.org\n".to_string(), vec![("91.108.4.0".parse().unwrap(), 22)]), "{behavior:?}");
            let b = build(&cfg, &subs(), Tables { providers: HashMap::from([("list".into(), list)]), ..tables() }, None).unwrap();
            let router = rv_rules::Router::new(b.profile.routing.as_ref().unwrap(), &b.geo).unwrap();
            let went = |name: Option<&str>, ip: &str| {
                router.route(&rv_rules::RouteCtx::new(name, Some(ip.parse().unwrap()), 80, rv_rules::Network::Tcp))
            };
            let yt = went(Some("web.telegram.org"), "203.0.113.1");
            assert_ne!(yt, went(Some("example.com"), "203.0.113.1"), "{behavior:?}");
            assert_eq!(yt, went(None, "91.108.5.1"), "{behavior:?}");
        }
    }

    #[test]
    fn patterns_and_resolvers_translate() {
        assert_eq!(domain_pattern("+.lan"), "domain:lan");
        assert_eq!(domain_pattern("time.*.com"), "regexp:^time\\.[^.]+\\.com$");
        assert_eq!(domain_pattern("Example.org"), "full:example.org");
        assert_eq!(nameserver("77.88.8.8").unwrap(), "udp+local://77.88.8.8");
        assert_eq!(nameserver("https://1.1.1.1/dns-query").unwrap(), "https+local://1.1.1.1/dns-query");
        assert!(nameserver("https://1.1.1.1/dns-query#PROXY").is_err());
        let p = Pattern::new("(?i)game|для игр").unwrap();
        assert!(p.matches("Estonia [Для игр]") && p.matches("GAME") && !p.matches("Finland"));
    }
}
