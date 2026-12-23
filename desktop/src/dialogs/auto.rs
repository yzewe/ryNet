use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;
use crate::model::{Server, by_remarks};
use crate::rt;
use crate::rules::new_id;
use crate::services::{self, MAX, READY, Service};

pub struct Why;

pub fn why(app: &mut App) {
    open(app, Why);
}

impl Dlg for Why {
    fn head(&self, _: &App) -> Head {
        Head { width: 480, ..Head::new(t("Почему этот сервер", "Why this server")) }
    }

    fn rows(&self, app: &App) -> Vec<R> {
        let a = &app.auto_info;
        let net = [t("Сеть", "Network"), a.network.clone()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
        let mode = match a.mode.as_str() {
            "whitelist" => t("белые списки", "whitelists"),
            "offline" => t("нет доступа", "no access"),
            _ => t("обычный интернет", "open internet"),
        };
        let mut out = vec![head(net).on(true)];
        if a.at > 0 {
            let tone = if a.mode == "offline" {
                BAD
            } else if a.mode == "whitelist" {
                WARN
            } else {
                OK
            };
            out.push(row("entry", "mode", t("Доступ", "Access")).sub(crate::autopick::checked_ago(a)).value(mode).tone(tone));
        } else if a.probes.is_empty() {
            out.push(text(t("Ещё не проверял", "Not checked yet")).on(true));
        }
        out.extend(a.probes.iter().map(|(host, ms, _)| {
            let ok = *ms >= 0;
            let say =
                if ok { t("%1 мс", "%1 ms").replace("%1", &ms.to_string()) } else { t("не открывается", "doesn't open") };
            row("entry", format!("probe:{host}"), host.clone()).sub(t("Напрямую", "Directly")).value(say).tone(if ok { OK } else { BAD })
        }));
        if !a.candidates.is_empty() {
            let mut title = t("Кандидаты", "Candidates");
            if a.total > 0 {
                title +=
                    &t(" · %1 из %2", " · %1 of %2").replace("%1", &a.candidates.len().to_string()).replace("%2", &a.total.to_string());
            }
            out.push(row("head", "found", title));
        }
        let chosen = a.chosen.clone().unwrap_or_else(|| (app.current_id(), app.profile()));
        out.extend(a.candidates.iter().enumerate().map(|(i, c)| {
            let ok = c.ms >= 0;
            let ms = if ok { t("%1 мс", "%1 ms").replace("%1", &c.ms.to_string()) } else { t("не проходит", "fails") };
            let learned = if c.learned { t("проходит при БС", "passes whitelists") } else { String::new() };
            let sub = [c.sub_title.clone(), learned].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
            let best = c.sub == chosen.0 && c.profile == chosen.1;
            let name = if c.name.is_empty() { &c.profile } else { &c.name };
            let mark = if best { vec![btn("", t("выбран", "chosen"), "tag").on(true)] } else { Vec::new() };
            row("entry", format!("pick:{i}"), name.clone())
                .sub(sub)
                .flag(c.flag.clone())
                .value(ms)
                .tone(if ok { OK } else { BAD })
                .on(true)
                .opts(mark)
        }));
        out
    }

    fn buttons(&self, app: &App) -> Vec<O> {
        let running = app.auto_info.running;
        let check = if running { t("Проверяю", "Checking") } else { t("Проверить сейчас", "Check now") };
        vec![
            btn("tune", t("Настройки", "Settings"), "flat"),
            btn("close", t("Закрыть", "Close"), "soft"),
            btn("check", check, "main").off(running),
        ]
    }

    fn act(&mut self, app: &mut App, id: &str, _: &str) -> bool {
        match id {
            "tune" => {
                app.set_nav("settings");
                crate::acts::section(app, "Auto");
                return false;
            }
            "check" => app.auto_check(),
            _ => {
                let found = id.strip_prefix("pick:").and_then(|i| i.parse::<usize>().ok());
                let Some(c) = found.and_then(|i| app.auto_info.candidates.get(i).cloned()) else { return true };
                app.auto_choose(&c.sub, &c.profile);
                return false;
            }
        }
        true
    }
}

pub struct AutoList {
    whitelist: bool,
    ready: bool,
    passed: Vec<String>,
}

pub fn auto_list(app: &mut App, whitelist: bool) {
    let passed = app.auto_passed();
    open(app, AutoList { whitelist, ready: false, passed });
    app.load_auto_servers(|app, groups, transports| {
        app.ui.auto_groups = groups;
        app.ui.auto_transports = transports;
        if let Some(d) = app.dialogs.find::<AutoList>() {
            d.ready = true;
        }
        app.mark(DIALOG | crate::app::AUTO);
    });
}

impl AutoList {
    fn on(&self, app: &App, sub: &str, remarks: &str) -> bool {
        let s = &app.settings;
        let (subs, servers) = if self.whitelist { (&s.auto_wl_subs, &s.auto_wl) } else { (&s.auto_skip_subs, &s.auto_skip) };
        subs.iter().any(|x| x == sub) || servers.get(sub).is_some_and(|l| l.iter().any(|r| r == remarks))
    }

    fn whole(&self, app: &App, sub: &str) -> bool {
        let s = &app.settings;
        let subs = if self.whitelist { &s.auto_wl_subs } else { &s.auto_skip_subs };
        let all = app.ui.auto_groups.get(sub).map(Vec::as_slice).unwrap_or_default();
        subs.iter().any(|x| x == sub) || (!all.is_empty() && all.iter().all(|x| self.on(app, sub, &x.remarks)))
    }
}

impl Dlg for AutoList {
    fn head(&self, _: &App) -> Head {
        Head {
            tall: true,
            width: 480,
            ..Head::new(if self.whitelist {
                t("Для белых списков", "For whitelists")
            } else {
                t("Не брать", "Never use")
            })
        }
    }

    fn rows(&self, app: &App) -> Vec<R> {
        let mut out = Vec::new();
        if self.whitelist {
            out.push(text(t(
                "Когда сеть пускает только по белым спискам, автовыбор сначала проверяет отмеченные серверы.",
                "When the network only lets whitelisted traffic through, auto select tries the marked servers first.",
            )));
        }
        if !self.ready {
            out.push(row("wait", "", ""));
            return out;
        }
        for s in &app.subs {
            let Some(list) = app.ui.auto_groups.get(&s.id).filter(|l| !l.is_empty()) else { continue };
            out.push(row("head", format!("h:{}", s.id), s.name()));
            out.push(row("switch", format!("sub:{}", s.id), t("Вся подписка", "Whole subscription")).on(self.whole(app, &s.id)));
            out.extend(list.iter().map(|x| {
                let passes = !self.whitelist && self.passed.contains(&crate::auto::sig(x));
                let sub = if passes { t("проходит при БС", "passes whitelists") } else { String::new() };
                row("check", format!("one:{}\u{1}{}", s.id, x.remarks), x.name.clone())
                    .sub(sub)
                    .flag(x.flag.clone())
                    .on(self.on(app, &s.id, &x.remarks))
            }));
        }
        out
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        vec![btn("close", t("Готово", "Done"), "main")]
    }

    fn act(&mut self, app: &mut App, id: &str, _: &str) -> bool {
        if let Some(sub) = id.strip_prefix("sub:") {
            let on = !self.whole(app, sub);
            app.auto_mark_sub(sub, self.whitelist, on);
        } else if let Some((sub, remarks)) = id.strip_prefix("one:").and_then(|x| x.split_once('\u{1}')) {
            let on = !self.on(app, sub, remarks);
            app.auto_mark_server(sub, remarks, self.whitelist, on);
        }
        true
    }
}

pub struct Check {
    remarks: String,
    name: String,
    busy: bool,
    found: HashMap<String, String>,
}

pub fn services(app: &mut App, remarks: &str) {
    let Some(name) = by_remarks(&app.servers, remarks).map(|s| s.name.clone()) else { return };
    open(app, Check { remarks: remarks.into(), name, busy: true, found: HashMap::new() });
    run(app, remarks);
}

fn run(app: &mut App, remarks: &str) {
    let asked = remarks.to_string();
    app.check_services(remarks, move |app, r| {
        if let Some(d) = app.dialogs.find::<Check>().filter(|d| d.remarks == asked) {
            d.busy = false;
            d.found = r.into_iter().map(|(k, v)| (k, v.as_str().unwrap_or_default().to_string())).collect();
            app.mark(DIALOG);
        }
    });
}

impl Dlg for Check {
    fn head(&self, _: &App) -> Head {
        Head { width: 400, busy: self.busy, ..Head::new(self.name.clone()) }
    }

    fn rows(&self, app: &App) -> Vec<R> {
        let list = &app.settings.services;
        if list.is_empty() {
            return vec![text(t("Список пуст", "The list is empty"))];
        }
        list.iter()
            .map(|s| {
                let (say, tone) = match self.found.get(&s.key).map(String::as_str) {
                    _ if self.busy => ("…".to_string(), 0),
                    Some("ok") => (t("Доступен", "Available"), OK),
                    Some("blocked") => (t("Недоступен", "Unavailable"), BAD),
                    _ => (t("Не ответил", "No answer"), WARN),
                };
                row("entry", format!("s:{}", s.key), s.title()).value(say).tone(tone)
            })
            .collect()
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        vec![
            btn("list", t("Изменить список", "Edit list"), "flat"),
            btn("again", t("Проверить ещё раз", "Check again"), "soft").off(self.busy),
            btn("close", t("Закрыть", "Close"), "main"),
        ]
    }

    fn act(&mut self, app: &mut App, id: &str, _: &str) -> bool {
        match id {
            "list" => services_edit(app),
            "again" => {
                self.busy = true;
                let remarks = self.remarks.clone();
                rt::later(0, move |app| run(app, &remarks));
            }
            _ => {}
        }
        true
    }
}

#[derive(Default)]
pub struct Services {
    own: bool,
    key: String,
    address: String,
    name: String,
    deny: String,
}

pub fn services_edit(app: &mut App) {
    open(app, Services::default());
}

impl Services {
    fn save(app: &mut App, list: &[Service]) {
        app.set("services", services::to_json(list), false);
    }
}

impl Dlg for Services {
    fn head(&self, _: &App) -> Head {
        Head::new(if self.own {
            t("Свой сервис", "Your own service")
        } else {
            t("Проверка сервисов", "Service checks")
        })
    }

    fn rows(&self, app: &App) -> Vec<R> {
        if self.own {
            let url = services::address(&self.address);
            let wrong = if self.address.trim().is_empty() || url.is_some() {
                String::new()
            } else {
                t("Неверный адрес", "Invalid address")
            };
            let auto = url.map(|u| services::name_of(&u)).unwrap_or_default();
            return vec![
                field("address", "example.com", self.address.clone()).title(t("Адрес сайта", "Site address")).on(true).error(wrong),
                field("name", auto, self.name.clone()).title(t("Название", "Name")),
                field("deny", "", self.deny.clone())
                    .title(t("Текст отказа", "Refusal text"))
                    .note(t("Если он есть на странице, сервис считается закрытым", "If the page has it, the service counts as blocked"), 0),
            ];
        }
        let list = &app.settings.services;
        let mut out: Vec<R> = list
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut tools = Vec::new();
                if i > 0 {
                    tools.push(item("up", "arrow_upward", t("Выше", "Move up")));
                }
                tools.push(item("x", "close", t("Убрать", "Remove")));
                let own = s.ready().is_none();
                row("entry", format!("at:{}", s.key), s.title()).sub(if own { s.host() } else { String::new() }).on(own).opts(tools)
            })
            .collect();
        if out.is_empty() {
            out.push(text(t("Список пуст", "The list is empty")).on(true));
        }
        out.push(row("head", "more", t("Добавить", "Add")));
        if list.len() >= MAX {
            out.push(text(t("Не больше %1", "No more than %1").replace("%1", &MAX.to_string())).on(true));
            return out;
        }
        let mut more: Vec<O> = READY.iter().filter(|r| !list.iter().any(|s| s.key == r.key)).map(|r| opt(r.key, r.title)).collect();
        more.push(item("\u{1}own", "add", t("Свой", "Your own")));
        out.push(chips("add", more));
        out
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        if self.own {
            return vec![cancel(), btn("save", t("Сохранить", "Save"), "main").off(services::address(&self.address).is_none())];
        }
        vec![btn("close", t("Готово", "Done"), "main")]
    }

    fn back(&mut self, _: &mut App) -> bool {
        std::mem::take(&mut self.own)
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        let mut list = app.settings.services.clone();
        match id {
            "address" => self.address = v.into(),
            "name" => self.name = left(v, services::MAX_NAME),
            "deny" => self.deny = v.into(),
            "add" if v == "\u{1}own" => *self = Services { own: true, ..Default::default() },
            "add" => {
                if list.len() < MAX && services::of(v).is_some() {
                    list.push(Service::known(v));
                    Services::save(app, &list);
                }
            }
            "save" => {
                let Some(url) = services::address(&self.address) else { return true };
                let name = if self.name.trim().is_empty() { services::name_of(&url) } else { self.name.trim().to_string() };
                let made = Service { key: self.key.clone(), name, url, icon: 0, deny: self.deny.trim().into() };
                match list.iter_mut().find(|s| s.key == self.key) {
                    Some(s) => *s = Service { icon: s.icon, ..made },
                    None => list.push(Service { key: new_id(), ..made }),
                }
                Services::save(app, &list);
                self.own = false;
            }
            _ => {
                let Some(i) = id.strip_prefix("at:").and_then(|k| list.iter().position(|s| s.key == k)) else { return true };
                match v {
                    "up" if i > 0 => list.swap(i, i - 1),
                    "x" => {
                        list.remove(i);
                    }
                    _ => {
                        let s = list[i].clone();
                        *self = Services { own: true, key: s.key, address: s.url, name: s.name, deny: s.deny };
                        return true;
                    }
                }
                Services::save(app, &list);
            }
        }
        true
    }
}

struct Fact {
    k: String,
    v: String,
    copy: bool,
    secret: bool,
}

pub struct Details {
    remarks: String,
    name: String,
    ready: bool,
    error: String,
    groups: Vec<(String, Vec<Fact>)>,
    json: String,
    open: bool,
    seen: Vec<String>,
}

pub fn details(app: &mut App, remarks: &str) {
    let Some(body) = app.current_body() else { return };
    let name = by_remarks(&app.servers, remarks).map(|s: &Server| s.name.clone()).unwrap_or_default();
    let asked = remarks.to_string();
    open(
        app,
        Details {
            remarks: remarks.into(),
            name,
            ready: false,
            error: String::new(),
            groups: Vec::new(),
            json: String::new(),
            open: false,
            seen: Vec::new(),
        },
    );
    app.core.request(json!({"cmd": "details", "text": body, "profile": remarks}), move |app, r| {
        let Some(d) = app.dialogs.find::<Details>().filter(|d| d.remarks == asked) else { return };
        d.ready = true;
        d.error = str_of(&r, "error");
        if let Some(o) = r.get("details").and_then(Value::as_object) {
            d.json = str_of(o, "json");
            let fact = |f: &Obj| Fact {
                k: str_of(f, "k"),
                v: str_of(f, "v"),
                copy: bool_of(f, "copy", false),
                secret: bool_of(f, "secret", false),
            };
            d.groups = array(o.get("groups"))
                .iter()
                .filter_map(Value::as_object)
                .map(|g| (str_of(g, "title"), array(g.get("rows")).iter().filter_map(Value::as_object).map(fact).collect()))
                .collect();
        }
        app.mark(DIALOG);
    });
}

impl Details {
    fn fact(&self, id: &str) -> Option<&Fact> {
        let (g, i) = id.strip_prefix("f:")?.split_once(':')?;
        self.groups.get(g.parse::<usize>().ok()?)?.1.get(i.parse::<usize>().ok()?)
    }
}

impl Dlg for Details {
    fn head(&self, _: &App) -> Head {
        Head {
            width: 540, tall: true, ..Head::new(if self.name.is_empty() { t("Подробности", "Details") } else { self.name.clone() })
        }
    }

    fn rows(&self, app: &App) -> Vec<R> {
        if !self.ready {
            return vec![row("wait", "", "")];
        }
        let mut out = Vec::new();
        let members = by_remarks(&app.servers, &self.remarks).map(|s| s.members.as_slice()).unwrap_or_default();
        if !members.is_empty() {
            out.push(row("head", "members", t("Серверы балансера", "Balancer servers")).on(true));
            out.extend(members.iter().map(|m| {
                let (ping, tone) = crate::list::ping_text(app.pings.get(&m.remarks));
                let mark = if m.remarks == app.profile() { vec![btn("", t("выбран", "chosen"), "tag").on(true)] } else { Vec::new() };
                row("entry", format!("at:{}", m.remarks), m.name.clone())
                    .sub(m.short_kind())
                    .flag(m.flag.clone())
                    .value(ping)
                    .tone(tone)
                    .on(m.usable())
                    .opts(mark)
            }));
        }
        if !self.error.is_empty() {
            out.push(text(self.error.clone()).tone(BAD));
        }
        for (g, (title, facts)) in self.groups.iter().enumerate() {
            let first = out.is_empty();
            out.push(row("head", format!("g{g}"), title.clone()).on(first));
            out.extend(facts.iter().enumerate().map(|(i, f)| {
                let id = format!("f:{g}:{i}");
                let hidden = f.secret && !self.seen.contains(&id);
                let tail: String = f.v.chars().skip(f.v.chars().count().saturating_sub(4)).collect();
                let v = if hidden { format!("••••••••{tail}") } else { f.v.clone() };
                let mut tools = Vec::new();
                if f.secret {
                    let (glyph, tip) =
                        if hidden { ("visibility", t("Показать", "Show")) } else { ("visibility_off", t("Скрыть", "Hide")) };
                    tools.push(item("eye", glyph, tip));
                }
                if f.copy || f.secret {
                    tools.push(item("copy", "content_copy", t("Скопировать", "Copy")));
                }
                row("entry", id, f.k.clone()).sub(v).opts(tools)
            }));
        }
        if !self.json.is_empty() {
            let lines: Vec<&str> = self.json.lines().collect();
            let long = lines.len() > 10;
            let shown = if long && !self.open { lines[..10].join("\n") + "\n…" } else { self.json.clone() };
            out.push(row("head", "json", t("Конфиг JSON", "Config JSON")));
            out.push(row("code", "body", "").value(shown));
            let mut b = vec![btn("copy", t("Скопировать", "Copy"), "soft").icon("content_copy")];
            if long {
                b.push(btn("more", if self.open { t("Свернуть", "Collapse") } else { t("Развернуть", "Expand") }, "flat"));
            }
            out.push(row("gap", "gj", ""));
            out.push(btns("json", b));
        }
        out
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        if let Some(remarks) = id.strip_prefix("at:") {
            app.select_server(remarks);
            return true;
        }
        match (id, v) {
            ("json", "copy") => app.copy_said(&self.json),
            ("json", _) => self.open = !self.open,
            (_, "eye") => {
                let had = self.seen.len();
                self.seen.retain(|x| x != id);
                if self.seen.len() == had {
                    self.seen.push(id.into());
                }
            }
            (_, "copy") => {
                if let Some(v) = self.fact(id).map(|f| f.v.clone()) {
                    app.copy_said(&v);
                }
            }
            _ => {}
        }
        true
    }
}
