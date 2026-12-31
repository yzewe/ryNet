use serde_json::{Value, json};

use crate::app::{App, ENTRY, NAV, Phase, SERVERS};
use crate::autopick::auto_hosts;
use crate::model::{self, Settings, by_remarks, valid_dns, valid_range};
use crate::re;
use crate::rules::{self, Entry, Part, Piece, Route, Target};
use crate::util::*;
use crate::{geo, platform, reports, rt, store, sysproxy};

const REROUTE_MS: u64 = 700;

#[derive(Clone, Default, PartialEq)]
pub struct Routed {
    pub mode: String,
    pub rules: String,
    pub tags: Vec<(Vec<Target>, String)>,
}

pub struct Source {
    pub entry: Entry,
    pub route: Option<Route>,
    pub not: Vec<Entry>,
}

pub struct ModeRules {
    pub title: String,
    pub entries: Vec<Entry>,
    pub rest: String,
    pub private: Vec<String>,
}

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).collect()
}

fn number(text: &str, lo: i64, hi: i64) -> bool {
    text.bytes().all(|b| b.is_ascii_digit()) && int_strict(text).is_some_and(|v| (lo..=hi).contains(&v))
}

fn links(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';')).filter(|x| !x.is_empty())
}

pub fn good_url(text: &str) -> bool {
    re!(r"^https?://[^\s/]+(/\S*)?$").is_match(text)
}

pub fn port_rule() -> String {
    t("Порт от 1024 до 65535", "Port from 1024 to 65535")
}

pub fn url_rule() -> String {
    t("Ссылка должна начинаться с http:// или https://", "The link must start with http:// or https://")
}

pub fn field_rule(field: &str) -> String {
    match field {
        "port" => port_rule(),
        "mtu" => t("MTU от 1280 до 9000", "MTU from 1280 to 9000"),
        "fragment" => t(
            "Два диапазона через пробел, например 10-30 10-20. Пауза — до 1000 мс",
            "Two ranges with a space between them, e.g. 10-30 10-20. Pause up to 1000 ms",
        ),
        "dns" | "serverDnsCustom" => {
            t("IP-адрес или ссылка https://, tls:// — по одному в строке", "An IP address or an https://, tls:// link, one per line")
        }
        "pingUrl" | "ipUrl" => url_rule(),
        "hwid" => t("От 4 до 64 знаков без пробелов", "4 to 64 characters, no spaces"),
        "autoHome" | "autoFree" => {
            t("Адреса сайтов вроде example.com, по одному в строке", "Site addresses like example.com, one per line")
        }
        f if f.starts_with("serverName:") => t("До 80 знаков", "Up to 80 characters"),
        _ => t("Проверьте формат", "Check the format"),
    }
}

pub fn mode_name(mode: &str) -> String {
    match mode {
        "smart" => t("Умный режим", "Smart mode"),
        "subscription" => t("Как в подписке", "As in the subscription"),
        "direct" => t("Напрямую", "Direct"),
        _ => t("Через VPN", "Through VPN"),
    }
}

impl App {
    pub fn set(&mut self, key: &str, value: Value, reconnect: bool) {
        let mut next = self.settings.with(key, value);
        let was = &self.settings;
        let bad = |now: i64, old: i64, lo: i64, hi: i64| now != old && !(lo..=hi).contains(&now);
        if bad(next.port, was.port, 1024, 65535) {
            return self.say(port_rule());
        }
        if bad(next.ping_parallel, was.ping_parallel, 1, 64) || bad(next.ping_timeout, was.ping_timeout, 1, 60) {
            return self.say(t("Неверные параметры пинга", "Invalid ping settings"));
        }
        if next.mtu != 0 && bad(next.mtu, was.mtu, 1280, 9000) {
            return self.say(field_rule("mtu"));
        }
        if next.fragment && !(valid_range(&next.fragment_length, 65535) && valid_range(&next.fragment_interval, 1000)) {
            if was.fragment {
                return self.say(t("Неверный диапазон фрагментации", "Invalid fragmentation range"));
            }
            let d = Settings::default();
            (next.fragment_length, next.fragment_interval) = (d.fragment_length, d.fragment_interval);
        }
        let flags = next.exit_flags != was.exit_flags;
        let picks = key == "autoSelect" && next.auto_select;
        self.apply(next, reconnect);
        if picks && self.phase == Phase::On {
            self.auto_pick(false, false, false, false);
        }
        if key == "wifiPause" || key == "lockOff" {
            self.pause_setting();
        }
        if flags {
            if !self.settings.exit_flags {
                let _ = std::fs::remove_file(crate::app::countries_file());
            }
            self.load_servers(None);
        }
        if key == "splitSubs" || key == "sort" || key == "view" || key == "grid" || key == "serverInfo" {
            self.mark(SERVERS);
        }
    }

    pub fn reconnect_if_on(&mut self) {
        if self.phase == Phase::On {
            self.connect();
        }
    }

    pub fn mode(&self) -> &str {
        self.settings.mode(self.settings.sub.as_deref().unwrap_or_default())
    }

    pub fn routed(&self) -> Routed {
        let on = self.settings.active();
        Routed { mode: self.mode().into(), rules: rules::mihomo(&on), tags: rules::server_tags(&on) }
    }

    pub fn save_routes(&mut self, change: impl FnOnce(&mut Settings)) {
        let mut next = self.settings.clone();
        change(&mut next);
        let geo = next.all_rules() != self.settings.all_rules()
            || next.routing_for != self.settings.routing_for
            || next.routing != self.settings.routing;
        self.change_settings(next);
        self.mark(NAV);
        if geo {
            self.update_geo();
        }
        self.reroute();
    }

    fn reroute(&mut self) {
        if matches!(self.phase, Phase::On | Phase::Wait) {
            self.reroute_wait.once(REROUTE_MS, |app| match app.phase {
                Phase::On if app.routed() != app.routes_now => app.apply(app.settings.clone(), true),
                Phase::Wait => app.reroute(),
                _ => {}
            });
        }
    }

    pub fn lists_arrived(&mut self) {
        match self.phase {
            Phase::On => self.apply(self.settings.clone(), true),
            Phase::Wait => self.lists_wait.once(REROUTE_MS, App::lists_arrived),
            _ => {}
        }
    }

    pub fn set_rest(&mut self, sub: &str, mode: &str) {
        self.save_routes(|s| {
            if sub.is_empty() {
                s.routing = mode.into();
            } else if mode.is_empty() {
                s.routing_for.remove(sub);
            } else {
                s.routing_for.insert(sub.into(), mode.into());
            }
        });
    }

    pub fn set_system_proxy(&mut self, on: bool) {
        self.change_settings(Settings { system_proxy: on, ..self.settings.clone() });
        if self.phase == Phase::On && self.settings.conn_mode == "proxy" {
            if on && sysproxy::available() { self.proxy_on(self.settings.port) } else { self.proxy_off() }
        }
    }

    pub fn set_debug_log(&mut self, on: bool) {
        self.change_settings(Settings { debug_log: on, send_logs: on && self.settings.send_logs, ..self.settings.clone() });
        if matches!(self.phase, Phase::On | Phase::Wait) {
            self.say(if on {
                t("Подробные логи включатся после переподключения", "Verbose logs will turn on after reconnecting")
            } else {
                t("Подробные логи отключатся после переподключения", "Verbose logs will turn off after reconnecting")
            });
            self.restart_after_stop = true;
            return;
        }
        self.restart_core_as(self.core.elevated);
    }

    pub fn set_send_logs(&mut self, on: bool) {
        if on {
            reports::skip_to_end();
        }
        self.change_settings(Settings { send_logs: on, ..self.settings.clone() });
        if on && !self.settings.debug_log {
            self.set_debug_log(true);
        }
    }

    pub fn set_seed_color(&mut self, color: &str) {
        let good = re!("^#[0-9a-fA-F]{6}$").is_match(color);
        let seed_color = if good { color.to_lowercase() } else { String::new() };
        self.change_settings(Settings { seed_color, wallpaper_colors: false, ..self.settings.clone() });
    }

    pub fn set_autostart(&mut self, on: bool) {
        rt::spawn(
            move || platform::autostart(on),
            move |app, done| match done {
                Ok(()) => app.change_settings(Settings { autostart: on, ..app.settings.clone() }),
                Err(e) => app.say(e),
            },
        );
    }

    pub fn server_dns(&self, sub: &str, remarks: &str) -> String {
        self.settings.per_server_dns.get(sub).and_then(|m| m.get(remarks)).cloned().unwrap_or_default()
    }

    pub fn set_server_dns(&mut self, sub: &str, remarks: &str, dns: &str) {
        let mut next = self.settings.clone();
        next.set_server_dns(sub, remarks, dns);
        self.apply(next, self.is_current(sub) && self.settings.profile.as_deref() == Some(remarks));
    }

    pub fn is_entry(&self, sub: &str, remarks: &str) -> bool {
        self.settings.chain_entry().is_some_and(|(s, r)| s == sub && r == remarks)
    }

    pub fn set_chain_entry(&mut self, remarks: &str, sub: &str) {
        let mut next = self.settings.clone();
        next.chain = !remarks.is_empty();
        if next.chain {
            if self.sub(sub).is_none() {
                return;
            }
            next.chain_sub = sub.into();
            next.chain_profile = remarks.into();
        }
        self.change_settings(next);
        self.mark(SERVERS);
        self.reconnect_if_on();
    }

    pub fn open_entry_picker(&mut self) {
        let chain = self.settings.chain_entry().map(|c| c.0).filter(|s| self.sub(s).is_some());
        let id = chain.unwrap_or_else(|| self.current_id());
        self.show_entry_sub(&id);
        self.set_nav("servers");
        self.entry_pick = true;
        self.mark(ENTRY);
    }

    pub fn pick_entry(&mut self, remarks: &str) {
        let id = self.entry_sub.clone();
        let usable = by_remarks(&self.entry_servers, remarks).is_some_and(|s| s.usable());
        if id.is_empty() || !usable || (self.is_current(&id) && self.settings.profile.as_deref() == Some(remarks)) {
            return;
        }
        self.change_settings(Settings { chain: true, chain_sub: id, chain_profile: remarks.into(), ..self.settings.clone() });
        self.set_nav("home");
        self.mark(SERVERS);
        if matches!(self.phase, Phase::On | Phase::Fail) || self.blocked {
            self.connect();
        }
    }

    pub fn chain_name(&self) -> Option<(String, String)> {
        let (sub, name) = self.settings.chain_entry()?;
        let list = if self.is_current(&sub) { &self.servers } else { &self.entry_servers };
        if let Some(s) = by_remarks(list, &name) {
            return Some((s.flag.clone(), s.name.clone()));
        }
        let (flag, rest) = model::split_flag(&name);
        Some((flag, if rest.is_empty() { name } else { rest }))
    }

    pub fn mode_rules(&self, sub: &str) -> Option<ModeRules> {
        match self.settings.mode(sub) {
            "smart" => Some(ModeRules {
                title: mode_name("smart"),
                entries: rules::from_xray(&self.smart_rules),
                rest: "proxy".into(),
                private: strings(self.smart_rules.get("private")),
            }),
            "subscription" => self.sub_rules(sub),
            _ => None,
        }
    }

    fn sub_rules(&self, sub: &str) -> Option<ModeRules> {
        let sub = if sub.is_empty() { self.current()? } else { self.sub(sub)? };
        let happ = rules::subscription(sub.routing.as_deref());
        let name = happ.as_ref().map(|h| h.name.clone()).filter(|n| !n.is_empty());
        let profile = if self.is_current(&sub.id) { self.profile() } else { String::new() };
        let own = store::body(&sub.id).and_then(|b| rules::from_config(&b, &profile));
        let (entries, rest) = own.or_else(|| happ.map(|h| (h.entries, h.rest))).unwrap_or((Vec::new(), "proxy".into()));
        Some(ModeRules { title: name.unwrap_or_else(|| sub.name()), entries, rest, private: Vec::new() })
    }

    pub fn mode_note(&self, mode: &str, sub: &str) -> String {
        match mode {
            "smart" => t("Российское напрямую, остальное через VPN", "Russian sites go direct, the rest through VPN"),
            "direct" => t("Через VPN пойдёт только то, что указано в маршрутах", "Only what your routes send there goes through VPN"),
            "subscription" if self.sub_rules(sub).is_none_or(|m| m.entries.is_empty() && m.rest == "proxy") => {
                t("В подписке нет своих правил, всё пойдёт через VPN", "The subscription has no rules, everything goes through VPN")
            }
            "subscription" => t("По правилам из подписки", "By the rules in the subscription"),
            _ => t("Весь трафик, кроме локальной сети", "All traffic except the local network"),
        }
    }

    pub fn import_rules(&mut self, text: &str, done: impl FnOnce(&mut App, Result<(String, usize), String>) + 'static) {
        self.core.request(json!({"cmd": "importRules", "text": text}), |app, r| {
            let got = match text_of(&r, "error") {
                Some(e) => Err(e),
                None => Ok((str_of(&r, "rules"), array(r.get("skipped")).len())),
            };
            done(app, got);
        });
    }

    pub fn sources(&self, routes: &[&Route]) -> Vec<Source> {
        let mut out = Vec::new();
        for r in routes {
            let (own, not) = r.entries();
            out.extend(own.into_iter().map(|entry| Source { entry, route: Some((*r).clone()), not: not.clone() }));
        }
        out
    }

    pub fn cover(&mut self, pieces: &[Piece], sources: &[Source], done: impl Fn(&mut App, Vec<(Piece, i64)>) + Clone + 'static) {
        let key = |e: &Entry| json!({"k": e.kind, "v": e.value});
        let list: Vec<Value> = sources
            .iter()
            .map(|s| {
                let not: Vec<Value> = s.not.iter().map(key).collect();
                json!({"k": s.entry.kind, "v": s.entry.value, "user": s.route.is_some(), "not": not})
            })
            .collect();
        let geo = geo::json_of(&self.settings.geo_sources);
        for (part, kind) in [(Part::Site, "domain"), (Part::Net, "ip"), (Part::App, "app")] {
            let of = |p: &&Piece| p.part == part && !p.value.starts_with(rules::GEOIP);
            let some: Vec<Piece> = pieces.iter().filter(of).cloned().collect();
            if some.is_empty() {
                continue;
            }
            let values: Vec<&str> = some.iter().map(|p| p.value.as_str()).collect();
            let done = done.clone();
            self.core.request(json!({"cmd": "cover", "kind": kind, "values": values, "sources": list, "geo": geo}), move |app, r| {
                let at = array(r.get("found")).iter().map(|n| num(n).unwrap_or(-1));
                done(app, some.into_iter().zip(at).collect());
            });
        }
    }

    pub fn field_text(&self, field: &str) -> String {
        let s = &self.settings;
        let lines = |text: &str| words(text).join("\n");
        match field {
            "dns" => s.dns_servers.clone(),
            "mtu" if s.mtu == 0 => String::new(),
            "mtu" => s.mtu.to_string(),
            "port" => s.port.to_string(),
            "fragment" => format!("{} {}", s.fragment_length, s.fragment_interval),
            "pingUrl" => links(&s.ping_url).collect::<Vec<_>>().join("\n"),
            "ipUrl" => s.ip_url.clone(),
            "serverDnsCustom" => lines(&s.server_dns_custom),
            "subHeaders" => s.sub_headers.clone(),
            "hwid" => s.hwid.clone(),
            "autoHome" => lines(&s.auto_home),
            "autoFree" => lines(&s.auto_free),
            "routeText" => self.ui.pane.text(self),
            _ => field.strip_prefix("serverName:").unwrap_or_default().to_string(),
        }
    }

    pub fn field_valid(&self, field: &str, text: &str) -> bool {
        let text = text.trim();
        let hop = |x: &&str| re!(r"(?i)^([0-9a-f.:\[\]]+|(udp|tls|https)://[^\s/]+(/\S*)?)$").is_match(x);
        match field {
            "dns" => words(text).iter().all(|x| valid_dns(x)),
            "mtu" => number(text, 1280, 9000),
            "port" => number(text, 1024, 65535),
            "fragment" => matches!(words(text)[..], [a, b] if valid_range(a, 65535) && valid_range(b, 1000)),
            "serverDnsCustom" => !words(text).is_empty() && words(text).iter().all(hop),
            "pingUrl" => links(text).all(good_url),
            "ipUrl" => text.is_empty() || good_url(text),
            "hwid" => text.is_empty() || (4..=64).contains(&text.chars().count()) && !text.contains(char::is_whitespace),
            "autoHome" | "autoFree" => auto_hosts(text).is_some(),
            "routeText" => rules::wrong_row(text).is_none(),
            f if f.starts_with("serverName:") => !text.is_empty() && text.chars().count() <= 80,
            _ => true,
        }
    }

    pub fn save_field(&mut self, field: &str, text: &str) {
        let text = text.trim();
        match field {
            "dns" => self.set("dnsServers", json!(text), true),
            "mtu" => self.set("mtu", json!(int_strict(text).unwrap_or(0)), true),
            "port" => self.set("port", json!(int_strict(text).unwrap_or(10808)), true),
            "fragment" => {
                if let [a, b] = words(text)[..] {
                    let next = Settings { fragment_length: a.into(), fragment_interval: b.into(), ..self.settings.clone() };
                    self.apply(next, true);
                }
            }
            "autoHome" | "autoFree" => self.set(field, json!(auto_hosts(text)), false),
            "routeText" => crate::routes::set_text(self, text),
            "serverDnsCustom" => {
                let next = Settings { server_dns: "custom".into(), server_dns_custom: words(text).join(" "), ..self.settings.clone() };
                self.apply(next, true);
            }
            "pingUrl" => self.set(field, json!(links(text).collect::<Vec<_>>().join("\n")), false),
            "ipUrl" | "subHeaders" | "hwid" => self.set(field, json!(text), false),
            f => {
                if let Some(remarks) = f.strip_prefix("serverName:") {
                    self.rename_local(&remarks.to_string(), text);
                }
            }
        }
    }
}
