use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use super::*;
use crate::filepick;
use crate::list;
use crate::looks::{self, action_name};
use crate::model::Server;
use crate::routes::{self, entries as count, open_category};
use crate::rt::{self, Alarm};
use crate::rules::{self, Entry, Route, Target};

type Chosen = Box<dyn FnOnce(&mut App, String, Vec<Target>)>;

pub struct Where {
    scope: bool,
    action: String,
    picked: Vec<Target>,
    sub: String,
    query: String,
    servers: Vec<Server>,
    ready: bool,
    done: Option<Chosen>,
}

fn choose(app: &mut App, scope: bool, action: &str, picked: Vec<Target>, done: Chosen) {
    let sub = picked.first().map(|x| x.0.clone()).filter(|s| app.sub(s).is_some()).unwrap_or_else(|| app.current_id());
    let (query, servers, action) = (String::new(), Vec::new(), action.into());
    open(app, Where { scope, action, picked, sub, query, servers, ready: false, done: Some(done) });
    load(app);
}

pub fn whither(app: &mut App, action: &str, servers: Vec<Target>, done: impl FnOnce(&mut App, String, Vec<Target>) + 'static) {
    choose(app, false, action, servers, Box::new(done));
}

pub fn works_for(app: &mut App, picked: Vec<Target>, done: impl FnOnce(&mut App, Vec<Target>) + 'static) {
    choose(app, true, "", picked, Box::new(|app, _, picked| done(app, picked)));
}

fn load(app: &mut App) {
    let Some(sub) = app.dialogs.find::<Where>().map(|d| d.sub.clone()) else { return };
    app.servers_of(&sub.clone(), move |app, all| {
        if let Some(d) = app.dialogs.find::<Where>().filter(|d| d.sub == sub) {
            d.servers = all.into_iter().filter(Server::usable).collect();
            d.ready = true;
            app.mark(DIALOG);
        }
    });
}

impl Where {
    fn mark(&self, profile: &str) -> Vec<O> {
        let at = self.picked.iter().position(|p| p.0 == self.sub && p.1 == profile);
        match at {
            Some(_) if self.scope || self.picked.len() == 1 => vec![opt("", "").kind("num").icon("check")],
            Some(i) => vec![opt("", (i + 1).to_string()).kind("num")],
            None => Vec::new(),
        }
    }
}

impl Dlg for Where {
    fn head(&self, _: &App) -> Head {
        let title =
            if self.scope { t("Где работает", "Where it works") } else { t("Куда отправить", "Where to send") };
        Head { tall: true, ..Head::new(title) }
    }

    fn rows(&self, app: &App) -> Vec<R> {
        let mut out = Vec::new();
        if !self.scope {
            let kind = |a: &str| if a == "proxy" { "lit" } else { "" };
            let here = |a: &str| self.picked.is_empty() && self.action == a;
            let one = |a: &&str| opt(*a, action_name(a)).pic(looks::action_pic(a)).kind(kind(a)).bad(*a == "block").on(here(a));
            out.push(row("tiles", "to", "").opts(["proxy", "direct", "block"].iter().map(one).collect()));
            out.push(row("head", "servers", t("Через сервер", "Through a server")));
        }
        let hint = t("Поиск: страна или протокол", "Search: country or protocol");
        out.push(field("query", hint, self.query.clone()).icon("search").on(self.scope));
        if app.subs.len() > 1 {
            out.push(chips("sub", app.subs.iter().map(|s| opt(s.id.as_str(), s.name()).on(s.id == self.sub)).collect()));
        }
        if !self.ready {
            out.push(row("wait", "", ""));
            return out;
        }
        let q = self.query.trim().to_lowercase();
        let from = out.len();
        if !self.scope && q.is_empty() && !self.servers.is_empty() {
            let about = t("Выбирается по пингу при подключении", "Picked by ping when connecting");
            out.push(row("entry", "at:", looks::best()).sub(about).icon("auto_awesome").on(true).opts(self.mark("")));
        }
        let pings = app.pings_of(&self.sub);
        out.extend(self.servers.iter().filter(|s| list::finds(s, &q)).map(|s| {
            let (ping, tone) = list::ping_text(pings.get(&s.remarks));
            let one = row("entry", format!("at:{}", s.remarks), s.name.clone()).sub(s.short_kind()).flag(s.flag.clone());
            one.value(ping).tone(tone).on(true).opts(self.mark(&s.remarks))
        }));
        if out.len() == from {
            out.push(text(t("Ничего не нашлось", "Nothing found")).on(true));
        }
        out
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        vec![cancel(), btn("done", t("Готово", "Done"), "main").off(!self.scope && self.picked.is_empty())]
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        match id {
            "query" => self.query = v.into(),
            "sub" if v != self.sub => {
                self.sub = v.into();
                self.ready = false;
                self.servers.clear();
                rt::later(0, load);
            }
            "to" | "done" => {
                let picked = if id == "to" { Vec::new() } else { std::mem::take(&mut self.picked) };
                if let Some(done) = self.done.take() {
                    done(app, if id == "to" { v } else { "server" }.into(), picked);
                }
                return false;
            }
            _ => {
                let Some(remarks) = id.strip_prefix("at:") else { return true };
                let one = (self.sub.clone(), remarks.to_string());
                match self.picked.iter().position(|p| *p == one) {
                    Some(i) => {
                        self.picked.remove(i);
                    }
                    None => self.picked.push(one),
                }
            }
        }
        true
    }
}

pub struct Share {
    route: Route,
    link: String,
    parts: Vec<String>,
    frame: usize,
    timer: Alarm,
}

pub fn share(app: &mut App, route: Route) {
    let link = rules::link(&route);
    let parts = if link.chars().count() > 900 { rules::link_parts(&link, 600) } else { Vec::new() };
    let timer = Alarm::default();
    if parts.len() > 1 {
        timer.every(450, |app| {
            if let Some(d) = app.dialogs.find::<Share>() {
                d.frame = (d.frame + 1) % d.parts.len();
                app.mark(DIALOG);
            }
        });
    }
    open(app, Share { route, link, parts, frame: 0, timer });
}

impl Dlg for Share {
    fn head(&self, _: &App) -> Head {
        Head { width: 400, ..Head::new(looks::name(&self.route)) }
    }

    fn rows(&self, _: &App) -> Vec<R> {
        let mut out = vec![row("image", "qr", "").flag(self.parts.get(self.frame).unwrap_or(&self.link).clone())];
        if self.parts.len() > 1 {
            out.push(row("bar", "bar", "").at((1000 * (self.frame + 1) / self.parts.len()) as i32));
        }
        out
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        vec![btn("file", t("Сохранить файлом", "Save as file"), "flat"), btn("copy", t("Скопировать", "Copy"), "main")]
    }

    fn act(&mut self, app: &mut App, id: &str, _: &str) -> bool {
        if id == "copy" {
            app.copy(&self.link);
            app.say(t("Ссылка на маршрут скопирована", "Route link copied"));
        } else {
            let full = looks::name(&self.route);
            let name: String = full.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-')).collect();
            let name = if name.trim().is_empty() { "route".to_string() } else { name.trim().into() };
            let link = self.link.clone();
            let ask = filepick::Ask { save: true, name: format!("{name}.rynet.txt"), title: t("Маршрут", "Route"), ext: "txt" };
            filepick::pick(ask, move |app, file| {
                let short = file.rsplit(['/', '\\']).next().unwrap_or_default().to_string();
                app.write_text(&file, &link, t("Маршрут сохранён: %1", "Route saved: %1").replace("%1", &short));
            });
        }
        false
    }

    fn closed(&mut self, _: &mut App) {
        self.timer.stop();
    }
}

#[derive(Default)]
pub struct Import {
    link: String,
    route: Option<Route>,
}

pub fn import_route(app: &mut App, link: &str) {
    let link = if link.is_empty() { app.ui.clipboard() } else { link.to_string() };
    let mut d = Import::default();
    if rules::parse_link(&link).is_some() {
        d.take(link);
    }
    open(app, d);
}

fn scan(app: &mut App, text: String) {
    if let Some(d) = app.dialogs.find::<Import>() {
        d.take(text);
        app.mark(DIALOG);
    }
}

impl Import {
    fn take(&mut self, link: String) {
        self.route = rules::parse_link(&link);
        self.link = link;
    }
}

impl Dlg for Import {
    fn head(&self, _: &App) -> Head {
        Head::new(t("Маршрут по ссылке", "Route from a link"))
    }

    fn rows(&self, _: &App) -> Vec<R> {
        let wrong = if self.link.trim().is_empty() || self.route.is_some() {
            String::new()
        } else {
            t("Это не ссылка на маршрут", "Not a route link")
        };
        let mut out = vec![field("link", "rynet://set/…", self.link.clone()).on(true).error(wrong)];
        let Some(r) = &self.route else {
            let more = vec![
                item("qr", "qr_code", t("Картинка с QR-кодом", "Image with a QR code")),
                item("file", "folder", t("Из файла", "From file")),
            ];
            out.push(btns("from", more.into_iter().map(|o| o.kind("soft")).collect()));
            return out;
        };
        out.push(row("head", "name", looks::name(r)));
        out.push(chips("seen", looks::parts(r).into_iter().take(24).map(|l| opt("", l.text).pic(l.pic)).collect()));
        if !r.except.is_empty() {
            out.push(row("head", "except", t("Кроме", "Except")));
            out.push(chips("seen2", looks::all(&r.except).into_iter().take(24).map(|x| opt("", x.0.text).pic(x.0.pic)).collect()));
        }
        if !r.own_way() {
            let (flag, to) = looks::way(r);
            out.push(row("head", "where", t("Куда", "Where")));
            out.push(nav("where", to, "").flag(flag).pic(looks::action_pic(&r.action)));
        }
        out
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        vec![cancel(), btn("add", t("Добавить", "Add"), "main").off(self.route.as_ref().is_none_or(Route::empty))]
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        match (id, v) {
            ("link", _) => self.take(v.into()),
            ("where", _) => {
                let Some(r) = &self.route else { return true };
                let (action, servers) = (r.action.clone(), r.servers.clone());
                rt::later(0, move |app| {
                    whither(app, &action, servers, |app, action, servers| {
                        if let Some(r) = app.dialogs.find::<Import>().and_then(|d| d.route.as_mut()) {
                            (r.action, r.servers) = (action, servers);
                        }
                    });
                });
            }
            ("from", kind) => {
                let qr = kind == "qr";
                let title = if qr { t("Картинка с QR-кодом", "Image with a QR code") } else { t("Маршрут", "Route") };
                let ext = if qr { "png jpg jpeg webp bmp" } else { "txt" };
                filepick::pick(filepick::Ask { save: false, name: String::new(), title, ext }, move |app, file| {
                    if file.is_empty() {
                        return;
                    }
                    if qr {
                        return app.read_qr(Some(file), scan);
                    }
                    let small = std::fs::metadata(&file).is_ok_and(|m| m.len() <= 1 << 20);
                    let text = if small { std::fs::read_to_string(&file).unwrap_or_default() } else { String::new() };
                    scan(app, text.trim().into());
                });
            }
            ("add", _) => {
                if let Some(r) = self.route.take() {
                    routes::import(app, r);
                }
                return false;
            }
            _ => {}
        }
        true
    }
}

pub struct ModeView {
    title: String,
    entries: Vec<Entry>,
    rest: String,
    private: Vec<String>,
    counts: HashMap<String, i64>,
    open: HashSet<String>,
}

pub fn mode_rules(app: &mut App, tab: &str) {
    let Some(m) = app.mode_rules(tab) else { return };
    let geo: Vec<(String, Value)> = m
        .entries
        .iter()
        .filter(|e| matches!(e.kind, "geosite" | "geoip"))
        .map(|e| (format!("{}:{}", e.kind, e.value), json!({"kind": e.kind, "name": e.value})))
        .collect();
    open(
        app,
        ModeView { title: m.title, entries: m.entries, rest: m.rest, private: m.private, counts: HashMap::new(), open: HashSet::new() },
    );
    if geo.is_empty() {
        return;
    }
    let (keys, items): (Vec<String>, Vec<Value>) = geo.into_iter().unzip();
    let arg = json!({"geo": crate::geo::json_of(&app.settings.geo_sources), "items": items});
    app.geodat("counts", arg, move |app, r| {
        if let Some(d) = app.dialogs.find::<ModeView>() {
            d.counts = keys.into_iter().zip(array(r.ok().as_ref()).iter().map(|n| num(n).unwrap_or(-1))).collect();
        }
    });
}

impl Dlg for ModeView {
    fn head(&self, _: &App) -> Head {
        Head { tall: true, width: 520, ..Head::new(self.title.clone()) }
    }

    fn rows(&self, _: &App) -> Vec<R> {
        let sections: [(String, &[&str]); 5] = [
            (t("сайты", "sites"), &["suffix", "full", "keyword", "regex"]),
            (t("категории сайтов", "site categories"), &["geosite"]),
            (t("сети", "networks"), &["cidr", "geoip"]),
            (t("приложения", "apps"), &["app"]),
            (t("протоколы", "protocols"), &["protocol"]),
        ];
        let mut out = Vec::new();
        for action in ["block", "proxy", "direct"] {
            for (name, kinds) in &sections {
                let items: Vec<&Entry> = self.entries.iter().filter(|e| e.action == action && kinds.contains(&e.kind)).collect();
                if items.is_empty() {
                    continue;
                }
                let key = format!("{action}:{}", kinds[0]);
                let first = out.is_empty();
                out.push(row("head", key.clone(), format!("{}: {name} · {}", action_name(action), items.len())).on(first));
                let take = if self.open.contains(&key) { items.len() } else { 30 };
                out.extend(items.iter().take(take).map(|e| {
                    let geo = matches!(e.kind, "geosite" | "geoip");
                    let n = self.counts.get(&format!("{}:{}", e.kind, e.value));
                    let value = n.map_or(String::new(), |n| if *n < 0 { t("не загружен", "not loaded") } else { count(*n as usize) });
                    let sub = if e.kind == "geoip" && e.value == "private" { self.private.join(", ") } else { String::new() };
                    row("entry", format!("geo:{}:{}", e.kind, e.value), e.text()).sub(sub).value(value).on(geo)
                }));
                if items.len() > take {
                    out.push(btns(
                        format!("all:{key}"),
                        vec![btn("", t("Показать все (%1)", "Show all (%1)").replace("%1", &items.len().to_string()), "flat")],
                    ));
                }
            }
        }
        if !self.rest.is_empty() {
            out.push(row("head", "rest", t("Всё остальное", "Everything else")));
            out.push(row("entry", "restis", action_name(&self.rest)));
        }
        out
    }

    fn act(&mut self, app: &mut App, id: &str, _: &str) -> bool {
        if let Some(key) = id.strip_prefix("all:") {
            self.open.insert(key.into());
        } else if let Some((kind, name)) = id.strip_prefix("geo:").and_then(|x| x.split_once(':')) {
            open_category(app, kind, name);
        }
        true
    }
}

pub struct Few {
    ports: bool,
    text: String,
}

pub fn programs(app: &mut App) {
    open(app, Few { ports: false, text: String::new() });
}

pub fn ports(app: &mut App) {
    open(app, Few { ports: true, text: String::new() });
}

fn port_range(text: &str) -> Option<String> {
    let ends: Option<Vec<i64>> = text.split('-').map(|p| int_strict(p.trim())).collect();
    match ends?[..] {
        [a] if (1..=65535).contains(&a) => Some(a.to_string()),
        [a, b] if a >= 1 && a < b && b <= 65535 => Some(format!("{a}-{b}")),
        _ => None,
    }
}

impl Few {
    fn key(&self) -> &'static str {
        if self.ports { "directPorts" } else { "processes" }
    }

    fn list(&self, app: &App) -> Vec<String> {
        words(if self.ports { &app.settings.direct_ports } else { &app.settings.processes })
    }

    fn typed(&self) -> Option<String> {
        let x = self.text.trim();
        if self.ports { port_range(x) } else { Some(x.to_string()).filter(|x| !x.is_empty() && !x.contains(['\\', '/', ',', ';'])) }
    }

    fn problem(&self, app: &App) -> String {
        if self.text.trim().is_empty() {
            return String::new();
        }
        match self.typed() {
            None if self.ports => t("Порт от 1 до 65535 или диапазон 8000-8100", "A port from 1 to 65535, or a range like 8000-8100"),
            None => t("Нужно имя файла (chrome.exe), не путь", "A file name is needed (chrome.exe), not a path"),
            Some(x) if self.list(app).iter().any(|o| o.eq_ignore_ascii_case(&x)) => t("Уже в списке", "Already in the list"),
            _ => String::new(),
        }
    }
}

impl Dlg for Few {
    fn head(&self, _: &App) -> Head {
        Head::new(if self.ports { t("Порты напрямую", "Ports that go direct") } else { t("Программы", "Programs") })
    }

    fn rows(&self, app: &App) -> Vec<R> {
        let mut out = Vec::new();
        if self.ports {
            out.push(text(t(
                "Трафик на эти порты (TCP и UDP) идёт напрямую, минуя VPN",
                "Traffic to these ports (TCP and UDP) goes direct, bypassing the VPN",
            )));
        } else {
            let modes =
                [("exclude".to_string(), t("Мимо VPN", "Skip VPN")), ("include".to_string(), t("Только через VPN", "Only via VPN"))];
            let sub = if app.settings.processes_mode == "include" {
                t(
                    "Через сервер пойдут только эти программы, остальное напрямую",
                    "Only these programs go through the server, the rest go direct",
                )
            } else {
                t("Эти программы пойдут напрямую, минуя VPN", "These programs go direct, bypassing the VPN")
            };
            out.push(choice("segs", "mode", "", &modes, &app.settings.processes_mode).sub(sub));
        }
        out.push(row("gap", "g", ""));
        let list = self.list(app);
        if !list.is_empty() {
            out.push(chips("list", list.iter().map(|x| opt(x.as_str(), x.as_str()).kind("x")).collect()));
        }
        out.push(
            field("text", if self.ports { "443 / 8000-8100" } else { "chrome.exe" }, self.text.clone()).on(true).error(self.problem(app)),
        );
        out
    }

    fn buttons(&self, app: &App) -> Vec<O> {
        let ok = self.typed().is_some() && self.problem(app).is_empty();
        vec![btn("close", t("Готово", "Done"), "soft"), btn("add", t("Добавить", "Add"), "main").off(!ok)]
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        match id {
            "text" => self.text = v.into(),
            "mode" => app.set("processesMode", json!(v), true),
            "add" => {
                let mut list = self.list(app);
                list.extend(self.typed());
                app.set(self.key(), json!(list.join(", ")), true);
                self.text.clear();
            }
            _ => {
                if let Some(gone) = v.strip_prefix("x:") {
                    let list: Vec<String> = self.list(app).into_iter().filter(|x| x != gone).collect();
                    app.set(self.key(), json!(list.join(", ")), true);
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(port_range("8000 - 8100").as_deref(), Some("8000-8100"));
        assert_eq!(port_range("443").as_deref(), Some("443"));
        assert!(port_range("9-8").is_none() && port_range("70000").is_none() && port_range("a").is_none());
    }
}
