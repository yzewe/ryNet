use std::path::Path;

use serde_json::{Value, json};

use crate::app::{App, PINGS, Phase, SPEED, SUBS, Speed, UPDATE, update_file};
use crate::autopick::{Measured, save_speed_history, speed_file, speed_history};
use crate::connect::NET_MS;
use crate::endpoints::API;
use crate::model::{Settings, by_remarks};
use crate::rt;
use crate::update::{self, Found};
use crate::util::*;
use crate::{backup, net, platform, reports, store};

const SLEPT_MS: i64 = 60_000;

fn write_failed() -> String {
    t("Не удалось записать файл", "Couldn't write the file")
}

fn fit(image: image::DynamicImage) -> image::GrayImage {
    let mut flat = image.to_rgba8();
    for p in flat.pixels_mut() {
        let a = p[3] as u32;
        for c in 0..3 {
            p[c] = ((p[c] as u32 * a + 255 * (255 - a)) / 255) as u8;
        }
        p[3] = 255;
    }
    let flat = image::DynamicImage::ImageRgba8(flat);
    let big = flat.width().max(flat.height()) > 2400;
    if big { flat.resize(2400, 2400, image::imageops::FilterType::Triangle) } else { flat }.to_luma8()
}

fn clipboard_image() -> Option<image::DynamicImage> {
    let mut c = arboard::Clipboard::new().ok()?;
    if let Ok(i) = c.get_image() {
        let raw = image::RgbaImage::from_raw(i.width as u32, i.height as u32, i.bytes.into_owned())?;
        return Some(image::DynamicImage::ImageRgba8(raw));
    }
    let text = c.get_text().ok()?;
    let line = text.lines().next()?.trim();
    let path = line.strip_prefix("file://").map(percent_decode).unwrap_or_else(|| line.to_string());
    image::open(Path::new(&path)).ok()
}

impl App {
    pub fn open_speed(&mut self, remarks: &str) {
        let Some(s) = by_remarks(&self.servers, remarks) else { return };
        self.speed = Some(Speed { profile: s.remarks.clone(), name: s.name.clone(), kind: s.kind.clone(), ..Default::default() });
        self.mark(SPEED);
        self.dialogs_speed();
    }

    pub fn start_speed(&mut self) {
        let Some(was) = self.speed.clone() else { return };
        let Some(body) = self.current_body() else { return };
        let Some(opts) = self.tune() else { return };
        self.core.send(json!({"cmd": "speed", "text": body, "profile": was.profile, "options": opts}));
        self.speed = Some(Speed { profile: was.profile, name: was.name, kind: was.kind, running: true, ..Default::default() });
        self.mark(SPEED);
    }

    pub fn stop_speed(&mut self) {
        self.core.send(json!({"cmd": "speedCancel"}));
    }

    pub fn close_speed(&mut self) {
        if self.speed.take().is_some_and(|s| s.running) {
            self.stop_speed();
        }
        self.mark(SPEED);
    }

    pub fn clear_speed_history(&mut self) {
        let _ = std::fs::remove_file(speed_file());
        self.mark(SPEED);
    }

    pub fn on_speed(&mut self, e: &Obj) {
        let Some(s) = &mut self.speed else { return };
        let f = |o: &Obj, k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        match str_of(e, "ev").as_str() {
            "speed" => {
                let (phase, value, fraction) = (long_of(e, "phase"), f(e, "value"), f(e, "fraction"));
                let now = now_ms();
                if phase == s.phase && fraction < 1.0 && now - self.speed_shown < 250 {
                    return;
                }
                self.speed_shown = now;
                (s.phase, s.value, s.fraction) = (phase, value, fraction);
                match phase {
                    1 if value > 0.0 => s.ping = value,
                    2 if fraction >= 1.0 => s.download = value,
                    3 if fraction >= 1.0 => s.upload = value,
                    _ => {}
                }
            }
            "speedServer" => {
                let o = e.get("server").and_then(Value::as_object).cloned().unwrap_or_default();
                s.target =
                    ["sponsor", "name"].iter().map(|k| str_of(&o, k)).filter(|x| !x.trim().is_empty()).collect::<Vec<_>>().join(" · ");
            }
            _ => {
                s.running = false;
                match e.get("report").and_then(Value::as_object) {
                    Some(r) if !r.is_empty() => {
                        s.phase = 4;
                        (s.ping, s.jitter, s.download, s.upload) = (f(r, "ping"), f(r, "jitter"), f(r, "download"), f(r, "upload"));
                        let m = Measured { at: now_ms(), name: s.name.clone(), ping: s.ping, download: s.download, upload: s.upload };
                        let mut all = speed_history();
                        all.insert(0, m);
                        save_speed_history(&all);
                    }
                    _ => {
                        let err = str_of(e, "error").trim().to_string();
                        s.error = if err.is_empty() { t("Не удалось замерить", "Couldn't measure") } else { err };
                    }
                }
            }
        }
        self.mark(SPEED);
    }

    pub fn plugins(&mut self, op: &str, arg: Value, file: Option<String>, done: impl FnOnce(&mut App, Obj) + 'static) {
        let mut cmd = json!({"cmd": "plugins", "op": op, "arg": arg});
        if let Some(file) = file {
            let small = std::fs::metadata(&file).is_ok_and(|m| m.len() <= 16 << 20);
            match std::fs::read(&file).ok().filter(|_| small) {
                Some(bytes) => cmd["data"] = json!(b64(&bytes)),
                None => {
                    let err = t("Файл не читается или слишком большой", "The file can't be read or is too large");
                    done(self, object(json!({"error": err})));
                    return;
                }
            }
        }
        self.core.request(cmd, done);
    }

    pub fn export_backup(&mut self, file: &str, parts: &[String]) {
        if file.is_empty() || parts.is_empty() {
            return;
        }
        let made = backup::encode(&self.settings, &self.subs, store::body, parts);
        self.say(match made {
            Ok(bytes) if store::write(Path::new(file), &bytes) => t("Резервная копия сохранена", "Backup saved"),
            Ok(_) => write_failed(),
            Err(e) => e,
        });
    }

    pub fn can_import(&mut self) -> bool {
        let busy = matches!(self.phase, Phase::On | Phase::Wait) || self.stopping || self.blocked || self.busy();
        if busy {
            self.say(t(
                "Сначала отключите VPN и дождитесь обновления подписок",
                "Turn off the VPN first and wait for subscriptions to update",
            ));
        }
        !busy
    }

    pub fn import_backup(&mut self, file: &str, parts: &[String]) {
        if parts.is_empty() || !self.can_import() {
            return;
        }
        let read = backup::read(file).and_then(|b| backup::decode(&b, &self.settings, parts));
        let (mut settings, list) = match read {
            Ok(r) => r,
            Err(e) => return self.say(e),
        };
        for (sub, body) in &list {
            if let Err(e) = store::save_body(&sub.id, body) {
                return self.say(e);
            }
        }
        self.subs.retain(|old| !list.iter().any(|(s, _)| s.id == old.id));
        self.subs.extend(list.into_iter().map(|(s, _)| s));
        if cfg!(windows) && settings.ping_mode == "icmp" {
            settings.ping_mode = "tcp".into();
        }
        if parts.iter().any(|p| p == "subs") {
            self.pings.clear();
            self.mark(PINGS);
        }
        self.change_settings(settings);
        self.update_geo();
        self.mark(SUBS);
        self.load_servers(None);
        self.say(t("Резервная копия загружена", "Backup restored"));
    }

    pub fn check_services(&mut self, remarks: &str, done: impl FnOnce(&mut App, Obj) + 'static) {
        let (Some(body), Some(mut opts)) = (self.current_body(), self.tune()) else { return done(self, Obj::new()) };
        opts.remove("chain");
        self.core.request(json!({"cmd": "services", "text": body, "profile": remarks, "options": opts}), |app, r| {
            done(app, r.get("services").and_then(Value::as_object).cloned().unwrap_or_default());
        });
    }

    pub fn read_qr(&mut self, file: Option<String>, done: impl FnOnce(&mut App, String) + Send + 'static) {
        let read = move || match file {
            Some(f) => image::open(f).ok(),
            None => clipboard_image(),
        };
        rt::spawn(
            move || read().map(fit),
            |app, gray| {
                let Some(gray) = gray else { return done(app, String::new()) };
                let cmd = json!({"cmd": "qr", "w": gray.width(), "h": gray.height(), "gray": b64(gray.as_raw())});
                app.core.request(cmd, |app, r| done(app, str_of(&r, "text").trim().to_string()));
            },
        );
    }

    pub fn pair_start(&mut self, done: impl FnOnce(&mut App, String) + 'static) {
        self.core.request(json!({"cmd": "pairStart", "host": net::lan_ip()}), |app, r| done(app, str_of(&r, "url")));
    }

    pub fn pair_stop(&mut self) {
        self.core.send(json!({"cmd": "pairStop"}));
    }

    pub fn on_paired(&mut self, e: &Obj) {
        let hwid = str_of(e, "hwid");
        if !hwid.is_empty() && hwid != self.settings.hwid {
            self.change_settings(Settings { hwid, ..self.settings.clone() });
        }
        let servers = str_of(e, "servers");
        if !servers.is_empty() {
            self.add_server(&servers);
        }
        for u in strings(e.get("subs")) {
            self.add(&u);
        }
    }

    pub fn export_diag(&mut self, file: &str) {
        if file.is_empty() {
            return;
        }
        let log = std::fs::read(store::path("core.log")).unwrap_or_default();
        let s = by_remarks(&self.servers, &self.profile());
        let info = json!({
            "app": platform::VERSION, "device": platform::system(), "connMode": self.settings.conn_mode, "routing": self.mode(),
            "pingMode": self.settings.ping_mode, "userRules": self.settings.effective_rules(), "profile": self.profile(),
            "kind": s.map(|s| s.kind.as_str()), "transport": s.map(|s| s.description.as_str()), "subscriptions": self.subs.len(),
        });
        let info = serde_json::to_vec_pretty(&info).unwrap_or_default();
        let ok = store::write(Path::new(file), &reports::zip(&[("core.log", &log), ("info.json", &info)]));
        let name = Path::new(file).file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.say(if ok { t("Журнал сохранён: %1", "Log saved: %1").replace("%1", &name) } else { write_failed() });
    }

    pub fn write_text(&mut self, file: &str, text: &str, done: String) {
        if !file.is_empty() {
            let ok = store::write(Path::new(file), text.as_bytes());
            self.say(if ok { done } else { write_failed() });
        }
    }

    pub fn copy(&mut self, text: &str) {
        self.ui.copy(text);
    }

    pub fn copy_said(&mut self, text: &str) {
        self.copy(text);
        self.say(t("Скопировано", "Copied"));
    }

    pub fn expiry_alerts(&mut self) {
        if !self.settings.notifications {
            return;
        }
        let now = now_s();
        for s in self.subs.iter().filter(|s| s.expire > now) {
            let days = (s.expire - now) / 86400;
            if days > 3 {
                continue;
            }
            let when = match (ru(), days) {
                (true, 0) => "день".into(),
                (true, _) => format!("{days} дн."),
                (false, ..=1) => "a day".into(),
                _ => format!("{days} days"),
            };
            let text =
                t("Подписка «%1» закончится через %2", "Subscription \"%1\" expires in %2").replace("%2", &when).replace("%1", &s.name());
            platform::notify_once(&format!("expire-{}-{days}", s.id), "ryNet", &text);
        }
    }

    pub fn clock_tick(&mut self) {
        let now = now_ms();
        if now - self.tick_at > crate::app::CLOCK as i64 + SLEPT_MS {
            self.net_change.once(1500, App::network_changed);
        }
        self.tick_at = now;
        self.auto_update_subs();
        self.update_tick();
        self.mark(SUBS);
    }

    pub fn network_changed(&mut self) {
        let live = matches!(self.phase, Phase::On | Phase::Wait);
        if live && self.online && now_ms() - self.online_at > NET_MS as i64 {
            self.core.send_quiet(json!({"cmd": "network"}));
        }
        self.auto_update_subs();
    }

    pub fn set_online(&mut self, on: bool) {
        self.online = on;
        self.net_change.stop();
        if !on {
            return;
        }
        self.online_at = now_ms();
        if self.settings.auto_select && self.phase == Phase::On {
            self.auto_net.once(NET_MS, App::auto_net_pick);
        }
        self.auto_update_subs();
    }

    pub fn report_tick(&mut self) {
        if self.phase != Phase::On || !self.settings.send_logs || !self.settings.debug_log || self.reporting {
            return;
        }
        let due = reports::worked(60_000);
        let now = now_ms();
        if now < self.report_retry_at || !reports::state().allowed(now) || (!due && reports::unsent() < reports::SOON_BYTES) {
            return;
        }
        self.reporting = true;
        let kind = self.connected.as_ref().and_then(|c| by_remarks(&self.servers, &c.1)).map(|s| s.kind.clone()).unwrap_or_default();
        let info = json!({
            "app": platform::VERSION, "device": platform::system(), "routing": self.mode(), "kind": kind, "subscriptions": self.subs.len(),
        });
        rt::spawn(
            move || reports::send(info),
            |app, ok| {
                app.reporting = false;
                if !ok {
                    app.report_retry_at = now_ms() + reports::RETRY_MS;
                }
            },
        );
    }

    fn update_tick(&mut self) {
        let now = now_ms();
        let fresh = (0..update::EVERY_MS).contains(&(now - self.update_at));
        if self.settings.update_check && !fresh && now >= self.update_retry_at {
            self.check_update(false);
        }
    }

    pub fn check_update(&mut self, manual: bool) {
        if std::mem::replace(&mut self.update_checking, true) {
            return;
        }
        self.update_none = false;
        self.mark(UPDATE);
        let known = self.install;
        let work = move || {
            let body = net::get(&format!("{API}/v1/releases"), update::MAX_RELEASES, 20, None)?;
            let found = update::parse_release(&body).filter(|f| update::newer(platform::VERSION, &f.version));
            let Some(mut found) = found else { return Some((None, known)) };
            let install = known.unwrap_or_else(update::detect);
            if !update::alias(install).is_empty() {
                let list = net::get(&format!("{API}/v1/downloads"), update::MAX_DOWNLOADS, 20, None);
                if let Some((file, sha256, link)) = list.and_then(|l| update::parse_download(&l, install, &found.version)) {
                    found = Found { file, sha256, link, ..found };
                }
            }
            Some((Some(found), Some(install)))
        };
        rt::spawn(work, move |app, got| {
            app.update_checking = false;
            app.mark(UPDATE);
            let Some((found, install)) = got else {
                app.update_retry_at = now_ms() + update::RETRY_MS;
                if manual {
                    app.say(t("Не удалось проверить обновления", "Couldn't check for updates"));
                }
                return;
            };
            app.install = install;
            app.update_at = now_ms();
            app.update_retry_at = 0;
            let was = app.update.take().map(|f| f.version);
            app.update_none = found.is_none();
            app.update = found;
            let saved = json!({"checkedAt": app.update_at, "found": app.update.as_ref().map_or(json!({}), Found::to_json)});
            store::write_json(&update_file(), &object(saved));
            match &app.update {
                Some(f) if !manual && was.as_ref() != Some(&f.version) && app.settings.notifications => {
                    let text = t("Доступна версия %1", "Version %1 is available").replace("%1", &f.version);
                    platform::notify_once(&format!("update-{}", f.version), "ryNet", &text);
                }
                None if manual => app.say(t("Установлена последняя версия", "You have the latest version")),
                _ => {}
            }
        });
    }
}
