use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};

use crate::geo::{self, Source};
use crate::rules::{self, Route, Target};
use crate::services::{self, Service};
use crate::util::*;
use crate::{local, re};

pub type Lists = BTreeMap<String, Vec<String>>;

pub const HEALTH_STEPS: [i64; 10] = [3, 5, 10, 15, 30, 60, 120, 300, 600, 3600];
pub const FRAGMENTS: [(&str, &str, &str, &str); 3] =
    [("Лёгкая", "Light", "100-200", "10-20"), ("Средняя", "Medium", "30-60", "10-30"), ("Сильная", "Strong", "5-20", "20-50")];

pub const HOME_BGS: [&str; 3] = ["dots", "smooth", "plain"];
const BEST: usize = 5;

pub fn valid_range(v: &str, max: i64) -> bool {
    let n: Option<Vec<i64>> = v.trim().split('-').map(|p| int_strict(p.trim())).collect();
    match n.as_deref() {
        Some([a]) => (1..=max).contains(a),
        Some([a, b]) => *a >= 1 && a <= b && *b <= max,
        _ => false,
    }
}

pub fn valid_dns(address: &str) -> bool {
    re!(r"(?i)^(localhost|fakedns|[0-9a-f.:\[\]]+|(udp|tcp|tls|https|quic)(\+local)?://[^\s/]+(/\S*)?)$").is_match(address)
}

fn split_dns(s: &str) -> Vec<String> {
    s.split(|c: char| c.is_whitespace() || c == ',').filter(|p| !p.is_empty()).map(str::to_string).collect()
}

fn lists_of(v: Option<&Value>) -> Lists {
    let Some(o) = v.and_then(Value::as_object) else { return Lists::new() };
    o.iter().map(|(k, v)| (k.clone(), strings(Some(v)))).filter(|(_, l)| !l.is_empty()).collect()
}

fn texts_of(v: Option<&Value>) -> BTreeMap<String, String> {
    let Some(o) = v.and_then(Value::as_object) else { return BTreeMap::new() };
    o.iter().filter_map(|(k, v)| v.as_str().filter(|v| !v.is_empty()).map(|v| (k.clone(), v.to_string()))).collect()
}

const REPORTED: [&str; 35] = [
    "connMode",
    "systemProxy",
    "autoSelect",
    "autoFeature",
    "autoInterval",
    "autoMargin",
    "autoSpeed",
    "autoSaveData",
    "autoWhitelist",
    "autoTransports",
    "autoPins",
    "reserveOnlyOnWhitelists",
    "healthCheck",
    "healthSec",
    "autoSwitch",
    "fakeDns",
    "ipv4Only",
    "serverDns",
    "pingMode",
    "pingOnStart",
    "pingParallel",
    "pingTimeout",
    "mtu",
    "fragment",
    "chain",
    "killSwitch",
    "autostart",
    "autoUpdate",
    "subRenew",
    "subClient",
    "style",
    "uiScale",
    "homeBg",
    "wifiPause",
    "lockOff",
];

macro_rules! settings {
    (@ty key) => { String };
    (@ty str) => { String };
    (@ty trim) => { String };
    (@ty kept) => { String };
    (@ty flag) => { bool };
    (@ty int) => { i64 };
    (@ty list) => { Vec<String> };
    (@ty lists) => { Lists };
    (@get key $o:ident $k:literal $d:expr, $allowed:expr) => { key_of($o, $k, &$allowed, &$d) };
    (@get str $o:ident $k:literal $d:expr,) => { str_of($o, $k) };
    (@get trim $o:ident $k:literal $d:expr,) => { str_of($o, $k).trim().to_string() };
    (@get kept $o:ident $k:literal $d:expr,) => { text_of($o, $k).unwrap_or($d) };
    (@get flag $o:ident $k:literal $d:expr,) => { bool_of($o, $k, $d) };
    (@get int $o:ident $k:literal $d:expr,) => { int_of($o, $k, $d) };
    (@get list $o:ident $k:literal $d:expr,) => { strings($o.get($k)) };
    (@get lists $o:ident $k:literal $d:expr,) => { lists_of($o.get($k)) };
    ($($f:ident : $t:ident $k:literal = $d:expr $(, $allowed:expr)?;)*) => {
        #[derive(Clone, Debug, PartialEq)]
        pub struct Settings {
            $(pub $f: settings!(@ty $t),)*
            pub per_server_dns: BTreeMap<String, BTreeMap<String, String>>,
            pub last_servers: BTreeMap<String, String>,
            pub routing_for: BTreeMap<String, String>,
            pub sub_plugins: BTreeMap<String, String>,
            pub routes: Vec<Route>,
            pub geo_sources: Vec<Source>,
            pub services: Vec<Service>,
            pub sub: Option<String>,
            pub profile: Option<String>,
        }

        impl Default for Settings {
            fn default() -> Self {
                Settings {
                    $($f: $d,)*
                    per_server_dns: BTreeMap::new(),
                    last_servers: BTreeMap::new(),
                    routing_for: BTreeMap::new(),
                    sub_plugins: BTreeMap::new(),
                    routes: Vec::new(),
                    geo_sources: Vec::new(),
                    services: services::defaults(),
                    sub: None,
                    profile: None,
                }
            }
        }

        impl Settings {
            fn plain_json(&self) -> Obj {
                let mut o = Obj::new();
                $(o.insert($k.into(), json!(self.$f));)*
                o
            }

            fn plain_from(o: &Obj) -> Settings {
                Settings { $($f: settings!(@get $t o $k $d, $($allowed)?),)* ..Default::default() }
            }
        }
    };
}

settings! {
    routing: key "routingMode" = "subscription".to_string(), rules::MODES;
    ping_mode: key "pingMode" = "proxy".to_string(), ["tcp", "icmp", "proxy", "proxy2"];
    ping_on_start: flag "pingOnStart" = false;
    sort: key "sort" = "default".to_string(), ["default", "ping", "name"];
    view: key "view" = "groups".to_string(), ["groups", "single"];
    grid: key "grid" = "2x1".to_string(), ["2x1", "1x1"];
    server_info: key "serverInfo" = "description".to_string(), ["description", "protocol", "none"];
    exit_flags: flag "exitFlags" = false;
    ping_parallel: int "pingParallel" = 16;
    ping_timeout: int "pingTimeout" = 5;
    ping_url: str "pingUrl" = String::new();
    ip_url: trim "ipUrl" = String::new();
    fake_dns: flag "fakeDns" = false;
    ipv4_only: flag "ipv4Only" = false;
    server_dns: key "serverDns" = "auto".to_string(), ["auto", "cloudflare", "google", "system", "custom"];
    server_dns_custom: trim "serverDnsCustom" = String::new();
    dns_servers: str "dnsServers" = String::new();
    pins: lists "pins" = Lists::new();
    hwid: str "hwid" = String::new();
    auto_update: flag "autoUpdate" = true;
    sub_renew: flag "subRenew" = false;
    send_hwid: flag "sendHwid" = true;
    refresh_notices: flag "refreshNotices" = false;
    sub_client: key "subClient" = "rynet".to_string(), ["rynet", "happ", "custom"];
    sub_headers: str "subHeaders" = String::new();
    autostart: flag "autostart" = false;
    wifi_pause: flag "wifiPause" = false;
    lock_off: flag "lockOff" = false;
    style: key "style" = "windows".to_string(), ["windows", "rynet"];
    theme: key "theme" = "system".to_string(), ["system", "light", "dark", "amoled"];
    font: key "font" = "roboto".to_string(), ["roboto", "system"];
    wallpaper_colors: flag "wallpaperColors" = true;
    seed_color: str "seedColor" = String::new();
    debug_log: flag "debugLog" = false;
    health_check: flag "healthCheck" = false;
    health_sec: int "healthSec" = 300;
    health_notify: flag "healthNotify" = true;
    auto_switch: flag "autoSwitch" = false;
    auto_select: flag "autoSelect" = false;
    auto_feature: flag "autoFeature" = false;
    split_subs: list "splitSubs" = Vec::new();
    dedupe_subs: list "dedupeSubs" = Vec::new();
    dismissed_notices: list "dismissedNotices" = Vec::new();
    auto_skip_subs: list "autoSkipSubs" = Vec::new();
    auto_skip: lists "autoSkip" = Lists::new();
    auto_skip_countries: list "autoSkipCountries" = Vec::new();
    auto_skip_names: str "autoSkipNames" = String::new();
    auto_wl_subs: list "autoWlSubs" = Vec::new();
    auto_wl: lists "autoWl" = Lists::new();
    auto_pins: flag "autoPins" = true;
    auto_transports: list "autoTransports" = Vec::new();
    auto_whitelist: key "autoWhitelist" = "auto".to_string(), ["auto", "always", "never"];
    auto_home: kept "autoHome" = "yandex.ru, vk.ru, max.ru, gosuslugi.ru".to_string();
    auto_free: kept "autoFree" = "google.com, cloudflare.com".to_string();
    auto_interval: int "autoInterval" = 15;
    auto_margin: int "autoMargin" = 50;
    auto_speed: flag "autoSpeed" = true;
    auto_save_data: flag "autoSaveData" = false;
    auto_notify: flag "autoNotify" = true;
    reserve_only_on_whitelists: flag "reserveOnlyOnWhitelists" = false;
    send_logs: flag "sendLogs" = false;
    update_check: flag "updateCheck" = true;
    kill_switch: flag "killSwitch" = false;
    notifications: flag "notifications" = true;
    mtu: int "mtu" = 0;
    fragment: flag "fragment" = false;
    fragment_length: str "fragmentLength" = "100-200".to_string();
    fragment_interval: str "fragmentInterval" = "10-20".to_string();
    chain: flag "chain" = false;
    chain_sub: str "chainSub" = String::new();
    chain_profile: str "chainProfile" = String::new();
    conn_mode: key "connMode" = "tun".to_string(), ["tun", "proxy"];
    port: int "port" = 10808;
    system_proxy: flag "systemProxy" = true;
    home_bg: key "homeBg" = "dots".to_string(), HOME_BGS;
    ui_scale: int "uiScale" = 0;
    section_radius: int "cardRadius" = 20;
    section_divider: key "sectionDivider" = "gap".to_string(), ["gap", "none"];
}

impl Settings {
    pub fn to_json(&self) -> Obj {
        let mut o = self.plain_json();
        o.insert("perServerDns".into(), json!(self.per_server_dns));
        o.insert("lastServers".into(), json!(self.last_servers));
        o.insert("routingFor".into(), json!(self.routing_for));
        o.insert("subPlugins".into(), json!(self.sub_plugins));
        o.insert("sets".into(), rules::routes_json(&self.routes));
        o.insert("geoSources".into(), geo::json_of(&self.geo_sources));
        o.insert("services".into(), services::to_json(&self.services));
        for (k, v) in [("sub", &self.sub), ("profile", &self.profile)] {
            if let Some(v) = v {
                o.insert(k.into(), json!(v));
            }
        }
        o
    }

    pub fn reported(&self) -> Obj {
        let mut o = self.plain_json();
        o.retain(|k, _| REPORTED.contains(&k.as_str()));
        o.insert("ownDns".into(), json!(!self.dns_servers.trim().is_empty()));
        o
    }

    pub fn from(o: &Obj) -> Settings {
        let d = Settings::default();
        let mut s = Settings::plain_from(o);
        if !o.contains_key("routingMode") {
            s.routing = key_of(o, "routing", &rules::MODES, &d.routing);
        }
        let (mode, text) = rules::old_mode(o);
        if let Some(mode) = mode {
            s.routing = mode.into();
        }
        s.routes = rules::routes_from(o, text);
        let own = o.get("routingFor").and_then(Value::as_object).into_iter().flatten();
        s.routing_for = own.filter_map(|(k, v)| Some((k.clone(), v.as_str().filter(|v| rules::MODES.contains(v))?.to_string()))).collect();
        let lists = rules::old_lists(o);
        if lists.iter().any(|r| r.what[0].part == rules::Part::App && r.action == "proxy") {
            s.routing = "direct".into();
            s.routing_for.clear();
        }
        s.routes.retain(|r| lists.iter().all(|x| x.id != r.id));
        s.routes.splice(0..0, lists);
        if let Some(dns) = o.get("perServerDns").and_then(Value::as_object) {
            for (k, v) in dns {
                let m: BTreeMap<_, _> = v
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter_map(|(k, v)| v.as_str().filter(|v| !v.trim().is_empty()).map(|v| (k.clone(), v.to_string())))
                    .collect();
                if !m.is_empty() {
                    s.per_server_dns.insert(k.clone(), m);
                }
            }
        }
        s.last_servers = texts_of(o.get("lastServers"));
        s.sub_plugins = texts_of(o.get("subPlugins"));
        s.geo_sources = geo::sources(o.get("geoSources"));
        s.services = services::from_json(o.get("services"));
        s.seed_color = if re!("^#[0-9a-fA-F]{6}$").is_match(&s.seed_color) { s.seed_color.to_lowercase() } else { String::new() };
        let health = int_of(o, "healthSec", int_of(o, "healthInterval", d.health_sec / 60) * 60);
        s.health_sec = HEALTH_STEPS.into_iter().min_by_key(|x| (x - health).abs()).unwrap_or(d.health_sec);
        s.auto_feature = bool_of(o, "autoFeature", s.auto_select);
        s.auto_interval = if s.auto_interval < 0 { d.auto_interval } else { s.auto_interval.min(60) };
        s.auto_margin = s.auto_margin.clamp(0, 1000);
        if !o.contains_key("fragmentLength") {
            s.fragment_length = d.fragment_length;
        }
        if !o.contains_key("fragmentInterval") {
            s.fragment_interval = d.fragment_interval;
        }
        s.ui_scale = if s.ui_scale < 50 { 0 } else { s.ui_scale.min(200) };
        if !o.contains_key("cardRadius") {
            s.section_radius = Some(int_of(o, "sectionRadius", 16)).filter(|n| *n != 16).unwrap_or(d.section_radius);
        }
        s.section_radius = s.section_radius.clamp(0, 32);
        s.sub = text_of(o, "sub");
        s.profile = text_of(o, "profile");
        s
    }

    pub fn with(&self, key: &str, value: Value) -> Settings {
        let mut o = self.to_json();
        o.insert(key.to_string(), value);
        Settings::from(&o)
    }

    pub fn reset(&self) -> Settings {
        let s = self.clone();
        Settings {
            routing: s.routing,
            routing_for: s.routing_for,
            sub_plugins: s.sub_plugins,
            routes: s.routes,
            geo_sources: s.geo_sources,
            pins: s.pins,
            per_server_dns: s.per_server_dns,
            last_servers: s.last_servers,
            split_subs: s.split_subs,
            dedupe_subs: s.dedupe_subs,
            dismissed_notices: s.dismissed_notices,
            hwid: s.hwid,
            sub: s.sub,
            profile: s.profile,
            ..Settings::default()
        }
    }

    pub fn mode(&self, sub: &str) -> &str {
        self.routing_for.get(sub).unwrap_or(&self.routing)
    }

    pub fn active(&self) -> Vec<&Route> {
        rules::active(&self.routes, self.sub.as_deref().unwrap_or_default(), self.profile.as_deref().unwrap_or_default())
    }

    pub fn effective_rules(&self) -> String {
        rules::mihomo(&self.active())
    }

    pub fn all_rules(&self) -> String {
        rules::mihomo(&self.routes.iter().filter(|r| r.enabled).collect::<Vec<_>>())
    }

    pub fn has_lists(&self) -> bool {
        !self.geo_sources.is_empty()
            || self.all_rules().lines().any(|l| l.trim_start_matches(['-', ' ']).to_ascii_uppercase().starts_with("RULE-SET"))
    }

    pub fn forget_sub(&mut self, id: &str) {
        self.routing_for.remove(id);
        self.sub_plugins.remove(id);
        for r in self.routes.iter_mut().filter(|r| r.scope.iter().any(|s| s.0 == id)) {
            r.scope.retain(|s| s.0 != id);
            r.enabled &= !r.scope.is_empty();
        }
    }

    pub fn rename_server(&mut self, sub: &str, from: &str, to: &str) {
        for r in &mut self.routes {
            for (_, name) in r.servers.iter_mut().chain(&mut r.scope).filter(|(s, p)| s == sub && p == from) {
                *name = to.into();
            }
        }
    }

    pub fn chain_entry(&self) -> Option<Target> {
        (self.chain && !self.chain_sub.is_empty() && !self.chain_profile.is_empty())
            .then(|| (self.chain_sub.clone(), self.chain_profile.clone()))
    }

    pub fn tun_mtu(&self) -> i64 {
        if (1280..=9000).contains(&self.mtu) { self.mtu } else { 9000 }
    }

    pub fn own_dns(&self) -> Vec<String> {
        split_dns(&self.dns_servers)
    }

    pub fn server_dns_arg(&self) -> String {
        if self.server_dns != "custom" {
            return self.server_dns.clone();
        }
        let list = split_dns(&self.server_dns_custom);
        if list.is_empty() { "auto".into() } else { format!("custom:{}", list.join(" ")) }
    }

    pub fn dns_for(&self, sub: Option<&str>, profile: Option<&str>) -> Vec<String> {
        if let (Some(s), Some(p)) = (sub, profile)
            && let Some(dns) = self.per_server_dns.get(s).and_then(|m| m.get(p))
        {
            let own = split_dns(dns);
            if !own.is_empty() {
                return own;
            }
        }
        self.own_dns()
    }

    pub fn pinned(&self, sub: Option<&str>) -> &[String] {
        sub.and_then(|s| self.pins.get(s)).map_or(&[], Vec::as_slice)
    }

    pub fn pin(&mut self, sub: &str, remarks: &str, on: bool) {
        let mut now = self.pinned(Some(sub)).to_vec();
        now.retain(|r| r != remarks);
        if on {
            now.push(remarks.to_string());
        }
        if now.is_empty() {
            self.pins.remove(sub)
        } else {
            self.pins.insert(sub.to_string(), now)
        };
    }

    pub fn set_server_dns(&mut self, sub: &str, remarks: &str, dns: &str) {
        let m = self.per_server_dns.entry(sub.to_string()).or_default();
        if dns.trim().is_empty() {
            m.remove(remarks)
        } else {
            m.insert(remarks.to_string(), dns.trim().to_string())
        };
        if m.is_empty() {
            self.per_server_dns.remove(sub);
        }
    }

    pub fn auto_wl_marked(&self) -> bool {
        !self.auto_wl_subs.is_empty() || self.auto_wl.values().any(|l| !l.is_empty())
    }

    pub fn is_auto_wl(&self, sub: &str, remarks: &str) -> bool {
        self.auto_wl_subs.iter().any(|s| s == sub) || self.auto_wl.get(sub).is_some_and(|l| l.iter().any(|r| r == remarks))
    }

    pub fn auto_skips(&self, s: &Server) -> bool {
        let country = crate::fmt::country_of(&s.flag);
        let name = s.remarks.to_lowercase();
        self.auto_skip_countries.iter().any(|c| c.eq_ignore_ascii_case(&country))
            || self.auto_skip_names.split([',', ';', '\n']).map(|w| w.trim().to_lowercase()).any(|w| !w.is_empty() && name.contains(&w))
    }

    pub fn last_in_list(&self, sub: &str, s: &Server) -> bool {
        s.group == WHITELIST_GROUP || self.is_auto_wl(sub, &s.remarks)
    }

    pub fn fragment_preset(&self) -> Option<usize> {
        FRAGMENTS.iter().position(|p| p.2 == self.fragment_length && p.3 == self.fragment_interval)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sub {
    pub id: String,
    pub url: String,
    pub title: Option<String>,
    pub custom_name: Option<String>,
    pub upload: i64,
    pub download: i64,
    pub total: i64,
    pub expire: i64,
    pub updated: i64,
    pub interval_hours: Option<i64>,
    pub announce: Option<String>,
    pub routing: Option<String>,
    pub support_url: Option<String>,
    pub web_page: Option<String>,
}

pub const PLUGIN: &str = "plugin://";

pub fn plugin_of(url: &str) -> Option<&str> {
    url.strip_prefix(PLUGIN).filter(|id| !id.is_empty())
}

impl Sub {
    pub fn host(&self) -> String {
        before(after(&self.url, "://"), "/").to_string()
    }

    pub fn name(&self) -> String {
        self.custom_name.clone().or_else(|| self.title.clone()).unwrap_or_else(|| self.host())
    }

    pub fn is_local(&self) -> bool {
        self.url == local::URL
    }

    pub fn plugin(&self) -> Option<&str> {
        plugin_of(&self.url)
    }

    pub fn to_json(&self) -> Obj {
        let mut o = object(json!({
            "id": self.id, "url": self.url, "upload": self.upload, "download": self.download,
            "total": self.total, "expire": self.expire, "updated": self.updated,
        }));
        let texts = [
            ("title", &self.title),
            ("customName", &self.custom_name),
            ("announce", &self.announce),
            ("routing", &self.routing),
            ("supportUrl", &self.support_url),
            ("webPage", &self.web_page),
        ];
        for (k, v) in texts {
            if let Some(v) = v {
                o.insert(k.into(), json!(v));
            }
        }
        if let Some(h) = self.interval_hours {
            o.insert("intervalHours".into(), json!(h));
        }
        o
    }

    pub fn from(o: &Obj) -> Option<Sub> {
        let link = |k: &str| Some(str_of(o, k)).filter(|u| u.starts_with("https://") || u.starts_with("http://"));
        Some(Sub {
            id: o.get("id")?.as_str()?.to_string(),
            url: o.get("url")?.as_str()?.to_string(),
            title: text_of(o, "title"),
            custom_name: text_of(o, "customName").map(|c| c.trim().to_string()),
            upload: long_of(o, "upload"),
            download: long_of(o, "download"),
            total: long_of(o, "total"),
            expire: long_of(o, "expire"),
            updated: long_of(o, "updated"),
            interval_hours: o.get("intervalHours").filter(|v| !v.is_null()).map(|_| int_of(o, "intervalHours", 0)),
            announce: text_of(o, "announce"),
            routing: text_of(o, "routing"),
            support_url: link("supportUrl"),
            web_page: link("webPage"),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ping {
    pub ms: Option<i64>,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Server {
    pub remarks: String,
    pub name: String,
    pub flag: String,
    pub group: usize,
    pub kind: String,
    pub supported: bool,
    pub description: String,
    pub placeholder: bool,
    pub reason: String,
    pub server: String,
    pub sni: String,
    pub fingerprint: String,
    pub link: String,
    pub members: Vec<Server>,
}

const WHITELIST_GROUP: usize = 4;

pub fn split_flag(s: &str) -> (String, String) {
    let t = s.trim();
    let ri = |c: Option<char>| c.is_some_and(|c| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c));
    let mut it = t.chars();
    if ri(it.next()) && ri(it.next()) {
        return (t[..8].to_string(), t[8..].trim().to_string());
    }
    (String::new(), t.to_string())
}

impl Server {
    pub fn from(o: &Obj) -> Server {
        let remarks = str_of(o, "remarks");
        let (flag, full) = split_flag(&remarks);
        let groups = [("Автовыбор", 0), ("Для игр", 3), ("Белые списки", WHITELIST_GROUP), ("Каскад", 5), ("Резерв", 2)];
        let group = groups.iter().find(|(w, _)| remarks.contains(w)).map_or(1, |(_, g)| *g);
        let mut name = re!(r"\s*\[(Резерв|Для игр|Каскад)\]").replace_all(&full, "").trim().to_string();
        if name.is_empty() {
            name = remarks.trim().to_string();
        }
        let text = |o: &Obj, k: &str| text_of(o, k).unwrap_or_default();
        let members = array(o.get("members")).iter().filter_map(Value::as_object).map(|m| {
            let tag = str_of(m, "tag");
            let (mflag, mname) = split_flag(&tag);
            Server {
                remarks: str_of(m, "name"),
                name: if mname.is_empty() { tag } else { mname },
                flag: if mflag.is_empty() { flag.clone() } else { mflag },
                group,
                kind: str_of(m, "kind"),
                supported: bool_of(m, "supported", false),
                reason: text(m, "reason"),
                server: text(m, "server"),
                sni: text(m, "sni"),
                fingerprint: text(m, "fp"),
                link: text(m, "link"),
                ..Default::default()
            }
        });
        Server {
            members: members.collect(),
            name,
            group,
            kind: str_of(o, "kind"),
            supported: bool_of(o, "supported", false),
            description: text(o, "description"),
            placeholder: bool_of(o, "placeholder", false),
            reason: text(o, "reason"),
            server: text(o, "server"),
            sni: text(o, "sni"),
            fingerprint: text(o, "fp"),
            link: text(o, "link"),
            flag,
            remarks,
        }
    }

    pub fn usable(&self) -> bool {
        self.supported && !self.placeholder
    }

    pub fn short_kind(&self) -> String {
        if self.kind.starts_with("Hysteria") {
            return before(&self.kind, " · ").to_string();
        }
        self.kind.split_once(" · ").map_or(self.kind.clone(), |(_, r)| r.to_string())
    }
}

pub struct Section {
    pub title: String,
    pub items: Vec<Server>,
    pub note: String,
}

fn group_titles(russian: bool) -> [&'static str; 6] {
    if russian {
        ["Автовыбор", "Основные", "Резерв", "Для игр", "Белые списки", "Каскады"]
    } else {
        ["Auto select", "Main", "Backup", "Gaming", "Whitelists", "Cascades"]
    }
}

pub fn group_title(group: usize) -> String {
    group_titles(ru())[group.min(5)].to_string()
}

fn clean_title(s: &str) -> String {
    split_flag(s.trim()).1.trim_matches(|c| "━─—-=⬇\u{fe0f}↓ ".contains(c)).to_string()
}

pub fn sections(all: &[Server]) -> Vec<Section> {
    if !all.iter().any(|p| p.placeholder) {
        let mut groups: BTreeMap<usize, Vec<Server>> = BTreeMap::new();
        for p in all {
            groups.entry(p.group).or_default().push(p.clone());
        }
        return groups
            .into_iter()
            .enumerate()
            .map(|(i, (g, items))| {
                let lone = i == 0 && items.len() == 1 && [group_titles(true)[g], group_titles(false)[g]].contains(&items[0].name.as_str());
                Section { title: if lone { String::new() } else { group_title(g) }, items, note: String::new() }
            })
            .collect();
    }
    let mut out: Vec<Section> = Vec::new();
    for p in all {
        if p.placeholder {
            out.push(Section { title: clean_title(&p.remarks), items: Vec::new(), note: p.description.clone() });
        } else {
            if out.is_empty() {
                out.push(Section { title: String::new(), items: Vec::new(), note: String::new() });
            }
            out.last_mut().expect("section").items.push(p.clone());
        }
    }
    out
}

pub fn compare_names(a: &str, b: &str) -> Ordering {
    let key = |s: &str| -> Vec<(u8, u32)> {
        s.chars()
            .flat_map(char::to_lowercase)
            .map(|c| match c {
                'ё' => (2, 'е' as u32 * 2 + 1),
                'а'..='я' => (2, c as u32 * 2),
                c if c.is_alphabetic() => (3, c as u32),
                c if c.is_numeric() => (1, c as u32),
                c => (0, c as u32),
            })
            .collect()
    };
    key(a).cmp(&key(b))
}

pub fn sort_servers(items: &mut [Server], sort: &str, pings: &HashMap<String, Ping>, last: impl Fn(&Server) -> bool) {
    let ping = |p: &Server| match pings.get(&p.remarks) {
        Some(p) => p.ms.unwrap_or(i64::MAX),
        None => i64::MAX - 1,
    };
    match sort {
        "ping" => items.sort_by_key(|p| (last(p), ping(p))),
        "name" => {
            let lead = |p: &Server| (p.members.is_empty(), last(p));
            items.sort_by(|a, b| lead(a).cmp(&lead(b)).then_with(|| compare_names(&a.name, &b.name)));
        }
        _ => {}
    }
}

pub fn split_balancers(all: Vec<Server>) -> Vec<Server> {
    let mut out = Vec::new();
    for p in all {
        if p.members.is_empty() {
            out.push(p);
            continue;
        }
        for mut m in p.members {
            m.name = format!("{} [{}]", p.name, m.name);
            out.push(m);
        }
    }
    out
}

fn same_key(s: &Server) -> String {
    if s.placeholder {
        return String::new();
    }
    if !s.members.is_empty() {
        let mut keys: Vec<String> = s.members.iter().map(same_key).collect();
        if keys.iter().any(String::is_empty) {
            return String::new();
        }
        keys.sort();
        return format!("balancer:{}", keys.join("\n"));
    }
    let link = before(&s.link, "#");
    if starts_ci(link, "vmess://")
        && let Some(raw) = unb64_any(&link[8..])
        && let Some(mut o) = parse_object(&String::from_utf8_lossy(&raw))
    {
        o.remove("ps");
        return format!("vmess://{}", Value::Object(o));
    }
    link.to_string()
}

pub fn dedupe(all: Vec<Server>) -> Vec<Server> {
    let generic = re!(r"(?i)^\[?\s*(proxy|auto|balancer|outbound|out|select|server)([-_ ]*\d+)?\s*\]?$");
    let score = |s: &Server| {
        let name = s.name.trim();
        (if s.flag.is_empty() { 0 } else { 2 }) + i32::from(!name.is_empty() && !generic.is_match(name))
    };
    let keys: Vec<String> = all.iter().map(same_key).collect();
    let mut keep: HashMap<&str, usize> = HashMap::new();
    for (i, k) in keys.iter().enumerate().filter(|(_, k)| !k.is_empty()) {
        if keep.get(k.as_str()).is_none_or(|j| score(&all[i]) > score(&all[*j])) {
            keep.insert(k, i);
        }
    }
    let ok: Vec<bool> = keys.iter().enumerate().map(|(i, k)| k.is_empty() || keep.get(k.as_str()) == Some(&i)).collect();
    all.into_iter().zip(ok).filter_map(|(s, ok)| ok.then_some(s)).collect()
}

pub fn best(list: &[Server], pings: &HashMap<String, Ping>) -> Vec<String> {
    let mut all: Vec<&Server> = list.iter().filter(|s| s.usable()).collect();
    all.sort_by_key(|s| pings.get(&s.remarks).and_then(|p| p.ms).filter(|ms| *ms >= 0).unwrap_or(i64::MAX));
    all.into_iter().take(BEST).map(|s| s.remarks.clone()).collect()
}

pub fn by_remarks<'a>(list: &'a [Server], remarks: &str) -> Option<&'a Server> {
    if remarks.is_empty() {
        return None;
    }
    list.iter().find(|p| p.remarks == remarks).or_else(|| list.iter().flat_map(|p| &p.members).find(|m| m.remarks == remarks))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_card_corners_move_to_the_new_default() {
        let at = |v: Value| Settings::from(v.as_object().unwrap()).section_radius;
        assert_eq!(at(json!({})), 20);
        assert_eq!(at(json!({"sectionRadius": 16})), 20);
        assert_eq!(at(json!({"sectionRadius": 8})), 8);
        assert_eq!(at(json!({"sectionRadius": 8, "cardRadius": 16})), 16);
    }

    #[test]
    fn report_has_settings_without_personal_ones() {
        let s = Settings {
            auto_select: true,
            dns_servers: "https://dns.example/secret".into(),
            server_dns_custom: "10.9.8.7".into(),
            hwid: "my-hwid".into(),
            sub: Some("sub-id".into()),
            ..Default::default()
        };
        let got = s.reported();
        assert_eq!((got["autoSelect"].clone(), got["ownDns"].clone(), got["connMode"].clone()), (json!(true), json!(true), json!("tun")));
        assert_eq!(got.len(), REPORTED.len() + 1);
        let text = json!(got).to_string();
        assert!(["secret", "10.9.8.7", "my-hwid", "sub-id"].iter().all(|hidden| !text.contains(hidden)), "{text}");
    }

    #[test]
    fn best_takes_the_fastest_usable() {
        let one = |n: &str, supported: bool| Server { remarks: n.into(), supported, ..Default::default() };
        let list = [one("a", true), one("b", true), one("off", false), one("c", true), one("d", true), one("e", true), one("f", true)];
        let ping = |ms: i64| Ping { ms: Some(ms), ..Default::default() };
        let pings: HashMap<String, Ping> = [("off", 1), ("d", 20), ("b", 90), ("c", -1)].map(|(n, ms)| (n.to_string(), ping(ms))).into();
        assert_eq!(best(&list, &pings), ["d", "b", "a", "c", "e"]);
        assert!(best(&[], &pings).is_empty());
    }

    #[test]
    fn balancers_sort_by_ping_with_the_rest() {
        let one = |n: &str| Server { remarks: n.into(), name: n.into(), supported: true, ..Default::default() };
        let auto = Server { members: vec![one("m")], ..one("auto") };
        let pings: HashMap<String, Ping> =
            [("slow", 90), ("fast", 40), ("auto", 60)].map(|(n, ms)| (n.to_string(), Ping { ms: Some(ms), ..Default::default() })).into();
        let order = |sort: &str| {
            let mut list = vec![one("slow"), auto.clone(), one("fast"), one("none")];
            sort_servers(&mut list, sort, &pings, |p| p.name == "slow");
            list.into_iter().map(|p| p.name).collect::<Vec<_>>()
        };
        assert_eq!(order("ping"), ["fast", "auto", "none", "slow"]);
        assert_eq!(order("name"), ["auto", "fast", "none", "slow"]);
    }
}
