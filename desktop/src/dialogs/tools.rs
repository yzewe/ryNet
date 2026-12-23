use super::*;
use crate::app::Speed;
use crate::autopick::speed_history;
use crate::model::{by_remarks, valid_dns};
use crate::{filepick, fmt, hct, pages, theme};

pub struct SpeedTest;

pub fn speed(app: &mut App) {
    app.dialogs.close::<SpeedTest>();
    open(app, SpeedTest);
}

pub fn speed_rows(s: &Speed) -> Vec<R> {
    let mbps = |v: f64| if v > 0.0 { fmt::mbps(v) } else { "—".into() };
    let ms = |v: f64| if v > 0.0 { format!("{}", v.round() as i64) } else { "—".into() };
    let name = match s.phase {
        4 => t("Загрузка", "Download"),
        _ if !s.running => t("Готов", "Ready"),
        0 => t("Ищу сервер", "Finding server"),
        1 => t("Задержка", "Latency"),
        2 => t("Загрузка", "Download"),
        _ => t("Отдача", "Upload"),
    };
    let (value, unit) = match s.phase {
        4 => (mbps(s.download), t("Мбит/с", "Mbps")),
        1 if s.running => (ms(s.value), t("мс", "ms")),
        2 | 3 if s.running => (mbps(s.value), t("Мбит/с", "Mbps")),
        _ => ("—".to_string(), t("Мбит/с", "Mbps")),
    };
    let jitter = if s.jitter > 0.0 { t(" ± %1", " ± %1").replace("%1", &ms(s.jitter)) } else { String::new() };
    let stats = vec![
        opt("ping", t("Пинг, мс", "Ping, ms")).sub(ms(s.ping) + &jitter),
        opt("down", t("Загрузка", "Download")).sub(mbps(s.download)),
        opt("up", t("Отдача", "Upload")).sub(mbps(s.upload)),
    ];
    let mut out = vec![
        row("gauge", "gauge", format!("{name}, {unit}")).value(value).on(s.running).at((s.fraction.clamp(0.0, 1.0) * 1000.0) as i32),
        row("stats", "stats", "").opts(stats),
    ];
    if !s.error.is_empty() {
        out.push(text(s.error.clone()).tone(BAD));
    }
    out
}

pub fn history_rows(max: usize) -> Vec<R> {
    let all = speed_history();
    if all.is_empty() {
        return Vec::new();
    }
    let mut out = vec![row("head", "history", t("История", "History"))];
    out.extend(all.iter().take(max).enumerate().map(|(i, m)| {
        let (_, mo, d, h, min, _) = local_time(m.at / 1000);
        let ping = t("%1 мс", "%1 ms").replace("%1", &(m.ping.round() as i64).to_string());
        row("entry", format!("past:{i}"), m.name.clone())
            .sub(if m.at > 0 { format!("{d:02}.{mo:02} {h:02}:{min:02}") } else { String::new() })
            .value(format!("{ping} · ↓ {} · ↑ {}", fmt::mbps(m.download), fmt::mbps(m.upload)))
    }));
    out
}

impl Dlg for SpeedTest {
    fn head(&self, app: &App) -> Head {
        let s = app.speed.clone().unwrap_or_default();
        let sub = if !s.target.is_empty() {
            s.target
        } else if s.running {
            t("Ищу сервер Ookla рядом с выходом VPN…", "Finding an Ookla server near the VPN exit…")
        } else {
            s.kind
        };
        Head { sub, ..Head::new(if s.name.is_empty() { t("Скорость", "Speed") } else { s.name }) }
    }

    fn rows(&self, app: &App) -> Vec<R> {
        let s = app.speed.clone().unwrap_or_default();
        let mut out = speed_rows(&s);
        if !s.running {
            out.extend(history_rows(5));
        }
        out
    }

    fn buttons(&self, app: &App) -> Vec<O> {
        let s = app.speed.clone().unwrap_or_default();
        let go = if s.running {
            t("Остановить", "Stop")
        } else if s.phase == 4 || !s.error.is_empty() {
            t("Ещё раз", "Again")
        } else {
            t("Начать", "Start")
        };
        let mut out = vec![btn("close", t("Закрыть", "Close"), "soft"), btn("go", go, "main")];
        if !s.running && !speed_history().is_empty() {
            out.insert(0, btn("clear", t("Очистить историю", "Clear history"), "flat"));
        }
        out
    }

    fn act(&mut self, app: &mut App, id: &str, _: &str) -> bool {
        match id {
            "go" if app.speed.as_ref().is_some_and(|s| s.running) => app.stop_speed(),
            "go" => app.start_speed(),
            "clear" => app.clear_speed_history(),
            _ => {}
        }
        true
    }

    fn closed(&mut self, app: &mut App) {
        app.close_speed();
    }
}

pub struct Backup {
    file: Option<String>,
    parts: Vec<(String, String, String)>,
    chosen: Vec<String>,
}

pub fn backup(app: &mut App, file: Option<String>) {
    let all = crate::backup::parts().map(|(k, title)| (k.to_string(), title, String::new()));
    let parts: Vec<_> = match &file {
        None => all.into_iter().filter(|p| p.0 != "subs" || !app.subs.is_empty()).collect(),
        Some(f) => match crate::backup::read(f).and_then(|b| crate::backup::parts_in(&b)) {
            Err(e) => return app.say(e),
            Ok((keys, _)) if keys.is_empty() => return app.say(t("В резервной копии ничего нет", "The backup is empty")),
            Ok((keys, subs)) => all
                .into_iter()
                .filter(|p| keys.contains(&p.0))
                .map(|p| {
                    if p.0 == "subs" {
                        (p.0, p.1, plural(subs as i64, "подписка", "подписки", "подписок", "subscription"))
                    } else {
                        p
                    }
                })
                .collect(),
        },
    };
    let chosen = parts.iter().map(|p| p.0.clone()).collect();
    open(app, Backup { file, parts, chosen });
}

impl Dlg for Backup {
    fn head(&self, _: &App) -> Head {
        Head {
            width: 440,
            ..Head::new(if self.file.is_some() {
                t("Импорт настроек", "Import settings")
            } else {
                t("Экспорт настроек", "Export settings")
            })
        }
    }

    fn rows(&self, _: &App) -> Vec<R> {
        self.parts
            .iter()
            .map(|(k, title, sub)| row("check", format!("part:{k}"), title.clone()).sub(sub.clone()).on(self.chosen.contains(k)))
            .collect()
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        let yes = if self.file.is_some() { t("Восстановить", "Restore") } else { t("Сохранить", "Save") };
        vec![cancel(), btn("go", yes, "main").off(self.chosen.is_empty())]
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        if let Some(k) = id.strip_prefix("part:") {
            self.chosen.retain(|x| x != k);
            if v == "1" {
                self.chosen.push(k.into());
            }
            return true;
        }
        let chosen: Vec<String> = self.parts.iter().map(|p| p.0.clone()).filter(|k| self.chosen.contains(k)).collect();
        match self.file.take() {
            Some(f) => app.import_backup(&f, &chosen),
            None => {
                let (y, m, d, ..) = local_time(now_s());
                let ask = filepick::Ask {
                    save: true,
                    name: format!("ryNet-{y:04}-{m:02}-{d:02}.rynet"),
                    title: t("Экспорт настроек", "Export settings"),
                    ext: "rynet",
                };
                filepick::pick(ask, move |app, file| {
                    if !file.is_empty() {
                        app.export_backup(&file, &chosen);
                    }
                });
            }
        }
        false
    }
}

pub struct Color {
    text: String,
    hue: i32,
}

pub fn color(app: &mut App) {
    let now = theme::hex(&app.settings.seed_color).unwrap_or(theme::BRAND);
    open(app, Color { text: format!("#{now:06X}"), hue: hct::hue(now).round() as i32 % 360 });
}

impl Color {
    fn rgb(&self) -> Option<u32> {
        let x = self.text.trim();
        theme::hex(&if x.starts_with('#') { x.to_string() } else { format!("#{x}") })
    }
}

impl Dlg for Color {
    fn head(&self, _: &App) -> Head {
        Head { width: 400, ..Head::new(t("Цвет", "Color")) }
    }

    fn rows(&self, _: &App) -> Vec<R> {
        let wrong = if self.rgb().is_some() { String::new() } else { t("Неверное значение", "Invalid value") };
        let shown = O { color: self.rgb().unwrap_or(0x808080), on: true, ..opt("", "") };
        vec![
            row("swatches", "seen", "").opts(vec![shown]),
            row("hue", "hue", "").at(self.hue),
            field("text", "#106B57", self.text.clone()).title("HEX").on(true).error(wrong),
        ]
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        vec![cancel(), btn("save", t("Сохранить", "Save"), "main").off(self.rgb().is_none())]
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        match id {
            "hue" => {
                self.hue = v.parse().unwrap_or(0);
                self.text = format!("#{:06X}", hct::from(self.hue as f64, 48.0, 50.0) & 0xffffff);
            }
            "text" => {
                self.text = v.into();
                if let Some(c) = self.rgb() {
                    self.hue = hct::hue(c).round() as i32 % 360;
                }
            }
            "save" => {
                if let Some(c) = self.rgb() {
                    app.set_seed_color(&format!("#{c:06x}"));
                }
                return false;
            }
            _ => {}
        }
        true
    }
}

pub struct ServerDns {
    remarks: String,
    name: String,
    choice: String,
    custom: bool,
    text: String,
}

pub fn server_dns(app: &mut App, remarks: &str) {
    let now = app.server_dns(remarks);
    let known = pages::dns_presets().iter().any(|p| p.0 == now);
    let name = by_remarks(&app.servers, remarks).map(|s| s.name.clone()).unwrap_or_default();
    let (choice, text) = if known { (now, String::new()) } else { (String::new(), now) };
    open(app, ServerDns { remarks: remarks.into(), name, choice, custom: !known, text });
}

impl Dlg for ServerDns {
    fn head(&self, _: &App) -> Head {
        Head { width: 420, ..Head::new(t("DNS для «%1»", "DNS for \"%1\"").replace("%1", &self.name)) }
    }

    fn rows(&self, _: &App) -> Vec<R> {
        let mut out: Vec<R> = pages::dns_presets()
            .into_iter()
            .map(|(v, name)| row("radio", format!("at:{v}"), name).on(!self.custom && self.choice == v))
            .collect();
        out.push(row("radio", "own", t("Свой", "Custom")).on(self.custom));
        if self.custom {
            let wrong = !self.text.trim().is_empty() && !valid_dns(self.text.trim());
            out.push(row("gap", "g", ""));
            out.push(field("text", "https://dns.example/dns-query", self.text.clone()).on(true).error(if wrong {
                t("Неверный адрес", "Invalid address")
            } else {
                String::new()
            }));
        }
        out
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        vec![cancel(), btn("save", t("Готово", "Done"), "main").off(self.custom && !valid_dns(self.text.trim()))]
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        match id {
            "own" => self.custom = true,
            "text" => self.text = v.into(),
            "save" => {
                app.set_server_dns(&self.remarks, if self.custom { self.text.trim() } else { &self.choice });
                return false;
            }
            _ => {
                if let Some(v) = id.strip_prefix("at:") {
                    self.custom = false;
                    self.choice = v.into();
                }
            }
        }
        true
    }
}
