use serde_json::{Value, json};

use super::*;
use crate::{filepick, rt};

#[derive(Default)]
pub struct Plugins {
    list: Vec<Obj>,
    ready: bool,
    pending: Option<(Obj, String)>,
    granted: Vec<String>,
    opened: String,
    values: Obj,
    logs: Vec<Obj>,
    note: String,
    bad: bool,
}

pub fn plugins(app: &mut App, file: Option<String>) {
    if app.dialogs.find::<Plugins>().is_none() {
        open(app, Plugins::default());
    }
    reload(app);
    if let Some(file) = file {
        inspect(app, file);
    }
}

fn with(app: &mut App, f: impl FnOnce(&mut Plugins)) {
    if let Some(d) = app.dialogs.find::<Plugins>() {
        f(d);
        app.mark(DIALOG);
    }
}

fn failure(r: &Obj) -> Option<String> {
    r.get("error").and_then(Value::as_str).map(str::to_string)
}

fn reload(app: &mut App) {
    app.plugins("list", json!({}), None, |app, r| {
        with(app, |d| {
            d.ready = true;
            match failure(&r) {
                Some(e) => d.say(e, true),
                None => d.list = array(r.get("result")).iter().filter_map(Value::as_object).cloned().collect(),
            }
        });
    });
}

fn inspect(app: &mut App, file: String) {
    app.plugins("inspect", json!({}), Some(file.clone()), move |app, r| {
        with(app, |d| match (failure(&r), r.get("result").and_then(Value::as_object)) {
            (None, Some(p)) => {
                d.granted.clear();
                d.pending = Some((p.clone(), file));
                d.say(String::new(), false);
            }
            (e, _) => d.say(t("Это не плагин ryNet: ", "Not a ryNet plugin: ") + &e.unwrap_or_default(), true),
        });
    });
}

fn apply(app: &mut App, op: &'static str, arg: Value) {
    app.plugins(op, arg, None, |app, r| {
        let e = failure(&r);
        let fine = e.is_none();
        with(app, |d| d.say(e.unwrap_or_else(|| t("Применится при следующем подключении", "Takes effect on the next connection")), !fine));
        if fine {
            reload(app);
        }
    });
}

fn logs(app: &mut App, id: String) {
    app.plugins("logs", json!({"id": id.clone()}), None, move |app, r| {
        with(app, |d| {
            if d.opened == id {
                d.logs = array(r.get("result")).iter().filter_map(Value::as_object).cloned().collect();
            }
        });
    });
}

fn local(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(o)) => {
            let (ru, en) = (str_of(o, "ru"), str_of(o, "en"));
            t(if ru.is_empty() { &en } else { &ru }, if en.is_empty() { &ru } else { &en })
        }
        _ => String::new(),
    }
}

fn manifest(p: &Obj) -> &Obj {
    static NONE: std::sync::LazyLock<Obj> = std::sync::LazyLock::new(Obj::new);
    p.get("manifest").and_then(Value::as_object).unwrap_or(&NONE)
}

fn part<'a>(o: &'a Obj, k: &str) -> Option<&'a Obj> {
    o.get(k).and_then(Value::as_object)
}

fn id_of(p: &Obj) -> String {
    str_of(manifest(p), "id")
}

fn kind(m: &Obj) -> String {
    match (str_of(m, "kind").as_str(), str_of(m, "carries").as_str()) {
        ("tunnel", _) => t("Туннель", "Tunnel"),
        ("transport", "datagram") => t("Транспорт датаграмм", "Datagram transport"),
        ("transport", _) => t("Транспорт", "Transport"),
        _ => t("Протокол", "Protocol"),
    }
}

fn danger(k: &str, m: &Obj) -> (String, String) {
    let mb = part(m, "permissions").map_or(0, |p| long_of(p, "memory_mb"));
    match k {
        "net_any" => (
            t("Любые адреса в интернете", "Any internet address"),
            t(
                "Плагин сможет отправлять данные на любой сервер, не только на свой",
                "The plugin can send data to any server, not only its own",
            ),
        ),
        "net_lan" => (
            t("Локальная сеть", "Local network"),
            t("Доступ к роутеру и устройствам в домашней сети", "Access to the router and devices on the home network"),
        ),
        "memory" => (
            t("Больше памяти: %1 МБ", "More memory: %1 MB").replace("%1", &mb.to_string()),
            t("Может вытеснять другие программы из памяти", "May push other programs out of memory"),
        ),
        "keepalive" => (t("Работа в простое", "Idle timers"), t("Будит компьютер по таймеру", "Wakes the computer on timers")),
        _ => (k.into(), String::new()),
    }
}

fn asked(p: &Obj) -> Vec<String> {
    strings(p.get(if str_of(p, "installed").is_empty() { "dangerous" } else { "new_dangerous" }))
}

fn sha(p: &Obj) -> String {
    left(&str_of(p, "sha256"), 16) + "…"
}

fn shown(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a.iter().map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_string)).collect::<Vec<_>>().join(", "),
        Some(v) => v.to_string(),
    }
}

fn typed(kind: &str, text: &str) -> Option<Value> {
    let text = text.trim();
    match kind {
        "list" => Some(text.split(',').map(str::trim).filter(|s| !s.is_empty()).collect()),
        _ if text.is_empty() => None,
        "int" | "port" => Some(text.parse::<i64>().map_or_else(|_| json!(text), |n| json!(n))),
        _ => Some(json!(text)),
    }
}

impl Plugins {
    fn say(&mut self, note: String, bad: bool) {
        self.note = note;
        self.bad = bad;
    }

    fn current(&self) -> Option<&Obj> {
        self.list.iter().find(|p| !self.opened.is_empty() && id_of(p) == self.opened)
    }

    fn pending_rows(&self, p: &Obj) -> Vec<R> {
        let m = manifest(p);
        let old = str_of(p, "installed");
        let name = format!("{} {}", str_of(m, "name"), str_of(m, "version"));
        let name = if old.is_empty() { name } else { name + &t(" (сейчас %1)", " (installed: %1)").replace("%1", &old) };
        let schemes = strings(m.get("schemes")).iter().map(|s| format!("{s}://")).collect::<Vec<_>>().join(", ");
        let hosts = part(m, "permissions").map(|x| strings(x.get("hosts")).join(", ")).unwrap_or_default();
        let lines = [
            str_of(m, "author"),
            local(m.get("description")),
            format!("{}: {}", kind(m), strings(m.get("protocols")).join(", ")),
            if schemes.is_empty() { String::new() } else { t("Ссылки: ", "Links: ") + &schemes },
            if hosts.is_empty() { String::new() } else { t("Ходит также на: ", "Also connects to: ") + &hosts },
            format!("{} KB · SHA-256 {}", long_of(p, "size") / 1024, sha(p)),
        ];
        let mut out = vec![head(name).on(true), text(lines.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"))];
        let same = strings(p.get("conflicts"));
        if !same.is_empty() {
            let say = t(
                "Те же протоколы уже у: %1. Новый плагин будет выключен",
                "The same protocols are already handled by: %1. The new plugin stays off",
            );
            out.push(text(say.replace("%1", &same.join(", "))).tone(WARN));
        }
        let asked = asked(p);
        if !asked.is_empty() {
            out.push(row("head", "danger", t("Опасные разрешения", "Dangerous permissions")));
            out.extend(asked.iter().map(|k| {
                let (title, sub) = danger(k, m);
                switch(format!("grant:{k}"), title, sub, self.granted.contains(k))
            }));
        }
        out
    }

    fn value<'a>(&'a self, f: &'a Obj) -> Option<&'a Value> {
        self.values.get(&str_of(f, "key")).or_else(|| f.get("default")).filter(|v| !v.is_null())
    }

    fn wanted(&self, m: &Obj, f: &Obj) -> bool {
        let Some(rule) = part(f, "show_if") else { return true };
        let key = str_of(rule, "key");
        let now = array(m.get("global")).iter().filter_map(Value::as_object).find(|x| str_of(x, "key") == key).and_then(|x| self.value(x));
        match rule.get("equals") {
            None | Some(Value::Null) => now.is_some_and(|v| v.as_bool().unwrap_or_else(|| !shown(Some(v)).is_empty())),
            Some(Value::Bool(want)) => now.and_then(Value::as_bool).unwrap_or(false) == *want,
            want => shown(now) == shown(want),
        }
    }

    fn setting(&self, f: &Obj, saved: &[String]) -> R {
        let (key, kind) = (str_of(f, "key"), str_of(f, "type"));
        let id = format!("set:{key}");
        let label = Some(local(f.get("label"))).filter(|l| !l.is_empty()).unwrap_or_else(|| key.clone());
        let help = local(f.get("help"));
        let now = self.value(f);
        let (min, max) = (f.get("min").and_then(Value::as_i64), f.get("max").and_then(Value::as_i64));
        match kind.as_str() {
            "section" => return head(label),
            "bool" => return switch(id, label, help, now.and_then(Value::as_bool).unwrap_or(false)),
            "choice" | "chips" => {
                let name = |c: &Obj| Some(local(c.get("label"))).filter(|l| !l.is_empty()).unwrap_or_else(|| str_of(c, "value"));
                let list: Vec<(String, String)> =
                    array(f.get("choices")).iter().filter_map(Value::as_object).map(|c| (str_of(c, "value"), name(c))).collect();
                let look = if kind == "chips" && list.len() < 5 { "seg" } else { "pick" };
                return choice(look, id, label, &list, &shown(now)).sub(help);
            }
            _ => {}
        }
        if let ("int", Some(min), Some(max)) = (kind.as_str(), min, max)
            && (1..=100).contains(&(max - min))
        {
            let list: Vec<(i64, String)> = (min..=max).map(|n| (n, n.to_string())).collect();
            return choice("steps", id, label, &list, &now.and_then(Value::as_i64).unwrap_or(min)).sub(help);
        }
        let help = if kind == "list" { help + &t(" (через запятую)", " (comma separated)") } else { help };
        let label = if bool_of(f, "required", false) { label + " *" } else { label };
        let hint = if saved.contains(&key) { t("Сохранено", "Saved") } else { local(f.get("placeholder")) };
        let row = field(id, hint, shown(now)).title(label).note(help.trim().to_string(), 0);
        if kind == "secret" { R { kind: "secret", ..row } } else { row }
    }

    fn own_rows(&self, p: &Obj) -> Vec<R> {
        let m = manifest(p);
        let denied = strings(p.get("denied"));
        let mut out = vec![switch("enable", t("Включён", "Enabled"), local(m.get("description")), bool_of(p, "enabled", false))];
        out.extend(strings(p.get("dangerous")).iter().map(|k| {
            let (title, sub) = danger(k, m);
            switch(format!("deny:{k}"), title, sub, !denied.contains(k))
        }));
        let fields: Vec<&Obj> = array(m.get("global")).iter().filter_map(Value::as_object).filter(|f| self.wanted(m, f)).collect();
        let saved = strings(p.get("secrets"));
        let (rare, main): (Vec<&Obj>, Vec<&Obj>) = fields.iter().partition(|f| bool_of(f, "advanced", false));
        for (part, name) in [(main, t("Настройки", "Settings")), (rare, t("Дополнительно", "Advanced"))] {
            if part.first().is_some_and(|f| str_of(f, "type") != "section") {
                out.push(row("head", "tune", name));
            }
            out.extend(part.into_iter().map(|f| self.setting(f, &saved)));
        }
        if !fields.is_empty() {
            out.push(row("gap", "gs", ""));
            out.push(btns("save", vec![btn("", t("Сохранить настройки", "Save settings"), "soft")]));
        }
        let empty = Obj::new();
        let diag = part(p, "diag").unwrap_or(&empty);
        let (traps, error) = (long_of(diag, "traps"), str_of(diag, "last_error"));
        let facts = [
            t("Соединений: %1", "Connections: %1").replace("%1", &long_of(diag, "connections").to_string()),
            if traps > 0 { t("Сбоев: %1", "Crashes: %1").replace("%1", &traps.to_string()) } else { String::new() },
            if error.is_empty() { String::new() } else { t("Последняя ошибка: ", "Last error: ") + &error },
            format!("id: {} · SHA-256 {}", id_of(p), sha(p)),
        ];
        out.push(row("head", "log", t("Журнал", "Log")));
        out.push(text(facts.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")));
        let lines: Vec<String> = self
            .logs
            .iter()
            .rev()
            .take(60)
            .map(|l| {
                let (_, _, _, h, min, s) = local_time(long_of(l, "time") / 1000);
                let level = ["", "E", "W", "I", "D"].get(long_of(l, "level") as usize).copied().unwrap_or_default();
                format!("{h:02}:{min:02}:{s:02} {level} {}", str_of(l, "message"))
            })
            .collect();
        out.push(if lines.is_empty() {
            text(t("Журнал пуст", "The log is empty"))
        } else {
            row("code", "lines", "").value(lines.join("\n"))
        });
        out.push(row("gap", "gb", ""));
        out.push(btns(
            "do",
            vec![
                btn("clear", t("Очистить журнал", "Clear the log"), "flat").off(lines.is_empty()),
                btn("remove", t("Удалить", "Remove"), "bad"),
            ],
        ));
        out
    }
}

impl Dlg for Plugins {
    fn head(&self, _: &App) -> Head {
        let title = match (&self.pending, self.current()) {
            (Some((p, _)), _) if !str_of(p, "installed").is_empty() => t("Обновить плагин", "Update plugin"),
            (Some(_), _) => t("Установить плагин", "Install plugin"),
            (None, Some(p)) => format!("{} {}", str_of(manifest(p), "name"), str_of(manifest(p), "version")),
            _ => t("Плагины", "Plugins"),
        };
        Head { width: 520, ..Head::new(title) }
    }

    fn rows(&self, _: &App) -> Vec<R> {
        let mut out = match (&self.pending, self.current()) {
            (Some((p, _)), _) => self.pending_rows(p),
            (None, Some(p)) => self.own_rows(p),
            _ => {
                let mut out = vec![text(t(
                    "Протоколы и транспорты, которых нет в приложении. Плагин работает в песочнице и ходит только к своему серверу, остальное — по разрешениям.",
                    "Protocols and transports the app doesn't ship. A plugin runs in a sandbox and only reaches its own server, anything else by permission.",
                ))];
                if !self.ready {
                    out.push(row("wait", "", ""));
                }
                out.extend(self.list.iter().map(|p| {
                    let m = manifest(p);
                    let state = if part(p, "diag").is_some_and(|d| bool_of(d, "resting", false)) {
                        t("отдыхает после сбоев", "resting after crashes")
                    } else if bool_of(p, "enabled", false) {
                        strings(m.get("protocols")).join(", ")
                    } else {
                        t("выключен", "off")
                    };
                    nav(
                        format!("open:{}", id_of(p)),
                        format!("{} {}", str_of(m, "name"), str_of(m, "version")),
                        format!("{} · {state}", kind(m)),
                    )
                }));
                out
            }
        };
        if !self.note.is_empty() {
            out.push(text(self.note.clone()).tone(if self.bad { BAD } else { 0 }));
        }
        out
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        match (&self.pending, self.current()) {
            (Some((p, _)), _) => vec![
                cancel(),
                btn(
                    "install",
                    if str_of(p, "installed").is_empty() { t("Установить", "Install") } else { t("Обновить", "Update") },
                    "main",
                ),
            ],
            (None, Some(_)) => vec![btn("close", t("Назад", "Back"), "soft")],
            _ => vec![btn("file", t("Установить из файла", "Install from a file"), "soft"), btn("close", t("Закрыть", "Close"), "main")],
        }
    }

    fn back(&mut self, _: &mut App) -> bool {
        self.say(String::new(), false);
        if self.pending.take().is_some() {
            return true;
        }
        !std::mem::take(&mut self.opened).is_empty()
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        let mine = self.opened.clone();
        if let Some(k) = id.strip_prefix("grant:") {
            let had = self.granted.len();
            self.granted.retain(|x| x != k);
            if self.granted.len() == had {
                self.granted.push(k.into());
            }
        } else if let Some(open) = id.strip_prefix("open:") {
            self.opened = open.into();
            self.logs.clear();
            self.say(String::new(), false);
            self.values = self.current().and_then(|p| part(p, "global")).cloned().unwrap_or_default();
            let open = open.to_string();
            rt::later(0, move |app| logs(app, open));
        } else if let Some(k) = id.strip_prefix("deny:") {
            let mut denied = self.current().map(|p| strings(p.get("denied"))).unwrap_or_default();
            if v == "1" {
                denied.retain(|x| x != k)
            } else {
                denied.push(k.into())
            }
            rt::later(0, move |app| apply(app, "deny", json!({"id": mine, "denied": denied})));
        } else if let Some(k) = id.strip_prefix("set:") {
            let fields = self.current().map(|p| array(manifest(p).get("global")).to_vec()).unwrap_or_default();
            let kind =
                fields.iter().filter_map(Value::as_object).find(|f| str_of(f, "key") == k).map(|f| str_of(f, "type")).unwrap_or_default();
            let value = if kind == "bool" { Some(json!(v == "1")) } else { typed(&kind, v) };
            match value {
                Some(v) => self.values.insert(k.into(), v),
                None => self.values.remove(k),
            };
        } else {
            match id {
                "enable" => {
                    let on = v == "1";
                    rt::later(0, move |app| apply(app, "enable", json!({"id": mine, "on": on})));
                }
                "save" => {
                    let values = self.values.clone();
                    rt::later(0, move |app| apply(app, "global", json!({"id": mine, "values": values})));
                }
                "do" if v == "clear" => {
                    self.logs.clear();
                    app.plugins("clear_logs", json!({"id": mine}), None, |_, _| {});
                }
                "do" => {
                    let name = self.current().map(|p| str_of(manifest(p), "name")).unwrap_or_default();
                    let ask = Confirm::new(
                        t("Удалить %1?", "Remove %1?").replace("%1", &name),
                        t("Серверы с этим протоколом перестанут подключаться", "Servers with this protocol will stop connecting"),
                        t("Удалить", "Remove"),
                        move |app| {
                            app.plugins("remove", json!({"id": mine}), None, |app, r| {
                                let e = failure(&r);
                                with(app, |d| match e {
                                    Some(e) => d.say(e, true),
                                    None => d.opened.clear(),
                                });
                                reload(app);
                            });
                        },
                    );
                    confirm(app, ask.bad());
                }
                "file" => {
                    let ask =
                        filepick::Ask { save: false, name: String::new(), title: t("Плагин ryNet", "ryNet plugin"), ext: "rnp" };
                    filepick::pick(ask, |app, file| {
                        if !file.is_empty() {
                            inspect(app, file);
                        }
                    });
                }
                "install" => {
                    let Some((p, file)) = self.pending.clone() else { return true };
                    let id = id_of(&p);
                    let old = self.list.iter().find(|x| id_of(x) == id).map(|x| strings(x.get("denied"))).unwrap_or_default();
                    let denied: Vec<String> = uniq(old.into_iter().chain(asked(&p)).filter(|d| !self.granted.contains(d)).collect());
                    app.plugins("install", json!({"denied": denied}), Some(file), move |app, r| {
                        let e = failure(&r);
                        let fine = e.is_none();
                        with(app, |d| match e {
                            Some(e) => d.say(t("Не удалось установить: ", "Couldn't install: ") + &e, true),
                            None => {
                                d.pending = None;
                                d.opened = id.clone();
                                d.values =
                                    r.get("result").and_then(Value::as_object).and_then(|p| part(p, "global")).cloned().unwrap_or_default();
                                d.logs.clear();
                            }
                        });
                        if fine {
                            reload(app);
                            logs(app, id);
                        }
                    });
                }
                _ => {}
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(typed("int", " 5 "), Some(json!(5)));
        assert_eq!(typed("text", " "), None);
        assert_eq!(typed("list", "a, b,"), Some(json!(["a", "b"])));
        assert_eq!(shown(Some(&json!(["a", "b"]))), "a, b");
    }

    #[test]
    fn settings() {
        let m = json!({"id": "x", "global": [
            {"key": "mask", "type": "chips", "default": "on", "choices": [{"value": "off", "label": "Нет"}, {"value": "on"}]},
            {"key": "count", "type": "int", "min": 1, "max": 5, "default": 3, "show_if": {"key": "mask", "equals": "on"}},
            {"key": "code", "type": "secret", "advanced": true},
            {"key": "extra", "type": "text", "show_if": {"key": "code"}},
        ]});
        let p = json!({"manifest": m, "secrets": ["code"]});
        let mut d = Plugins::default();
        let look = |d: &Plugins| {
            d.own_rows(p.as_object().unwrap())
                .into_iter()
                .filter(|r| r.id.starts_with("set:"))
                .map(|r| (r.kind, r.id, r.at))
                .collect::<Vec<_>>()
        };
        assert_eq!(look(&d), [("seg", "set:mask".to_string(), 1), ("steps", "set:count".into(), 2), ("secret", "set:code".into(), 0)]);
        d.values.insert("mask".into(), json!("off"));
        d.values.insert("code".into(), json!("1"));
        assert_eq!(look(&d), [("seg", "set:mask".to_string(), 0), ("field", "set:extra".into(), 0), ("secret", "set:code".into(), 0)]);
    }
}
