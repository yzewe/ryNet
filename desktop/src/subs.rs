use std::collections::HashSet;

use serde_json::{Value, json};

use crate::app::{App, ENTRY, NAV, PINGS, Phase, SERVERS, SUBS, Then, countries_file};
use crate::backup::valid_link;
use crate::fmt;
use crate::local::{self, Incoming};
use crate::model::{Server, Settings, Sub, by_remarks, plugin_of};
use crate::re;
use crate::rules;
use crate::util::*;
use crate::{dialogs, platform, store};

const RETRY_S: i64 = 30 * 60;

pub enum Link {
    Route(String),
    Plugin(String),
    Servers { text: String, names: Vec<String> },
    Sub { url: String, name: String, have: Option<String>, title: String },
}

fn same_link(a: &str, b: &str) -> bool {
    let key = |u: &str| {
        let u = before(u.trim(), "#");
        let rest = after(u, "://");
        let host = rest.split(['/', '?']).next().unwrap_or_default().to_lowercase();
        let tail = &rest[host.len().min(rest.len())..];
        let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
        (host, path.strip_suffix('/').unwrap_or(path).to_string(), query.to_string())
    };
    key(a) == key(b)
}

impl App {
    pub fn load_servers(&mut self, then: Option<Then>) {
        self.loading += 1;
        let generation = self.loading;
        let id = self.current_id();
        if id != self.servers_sub || id.is_empty() {
            self.servers.clear();
            self.servers_sub = id.clone();
            self.mark(SERVERS);
        }
        let body = store::body(&id).filter(|_| !id.is_empty());
        self.reading = body.is_some();
        let Some(body) = body else { return };
        self.describe(&body, move |app, r| {
            if generation != app.loading || !app.is_current(&id) {
                return;
            }
            app.reading = false;
            app.mark(SERVERS);
            let err = str_of(&r, "error").trim().to_string();
            if !r.contains_key("profiles") && !err.is_empty() {
                app.reload = true;
                return;
            }
            app.servers = app.parse_servers(&r, &id);
            let selected = app.settings.profile.as_ref().and_then(|p| by_remarks(&app.servers, p));
            if !selected.is_some_and(Server::usable) {
                let profile = app.servers.iter().find(|s| s.usable()).map(|s| s.remarks.clone());
                app.change_settings(Settings { profile, ..app.settings.clone() });
            }
            if !err.is_empty() {
                app.say(err);
            }
            app.mark(SERVERS);
            if std::mem::take(&mut app.startup_ping) {
                app.ping(&[]);
            }
            if let Some(then) = then {
                then(app);
            }
        });
    }

    fn headers(&self) -> Result<Value, String> {
        let mut out = Obj::new();
        for line in self.settings.sub_headers.lines().filter(|l| !l.trim().is_empty()) {
            let (name, value) = line.split_once(':').unwrap_or_default();
            if !re!("^[!#$%&'*+.^_`|~0-9A-Za-z-]+$").is_match(name.trim()) {
                return Err(t("Заголовки: Имя: значение", "Headers: Name: value"));
            }
            out.insert(name.trim().into(), json!(value.trim()));
        }
        Ok(Value::Object(out))
    }

    pub fn fetch(&mut self, url: &str, id: Option<String>, relink: bool, name: Option<String>) {
        if url == local::URL {
            return;
        }
        let headers = match self.headers() {
            Ok(h) => h,
            Err(e) => return self.say(e),
        };
        let is_new = id.is_none();
        self.add_error.clear();
        self.fetching += 1;
        self.mark(SUBS);
        let s = &self.settings;
        let agent = if s.sub_client == "happ" { "Happ/4.3.0" } else { platform::agent() };
        let mut cmd = json!({
            "cmd": "fetch", "url": url, "agent": agent, "headers": headers, "sendHwid": s.send_hwid, "hwid": s.hwid,
            "happRetry": s.sub_client == "rynet",
        });
        let changer = id.as_ref().and_then(|id| self.settings.sub_plugins.get(id));
        let wait = 60_000 + if plugin_of(url).is_some() { 15_000 } else { 0 } + if changer.is_some() { 75_000 } else { 0 };
        if let Some(plugin) = changer {
            cmd["plugin"] = json!(plugin);
        }
        if let Some(id) = &id {
            cmd["sub"] = json!(id);
        }
        let url = url.to_string();
        self.core.request_in(wait, cmd, move |app, r| {
            app.fetching = app.fetching.saturating_sub(1);
            app.mark(SUBS);
            let plugin = plugin_of(&url).is_some();
            if plugin {
                dialogs::plugins::served(app);
            }
            if let Some(id) = &id {
                match app.sub(id) {
                    Some(was) if relink || was.url == url => {}
                    _ => return,
                }
            }
            let err = str_of(&r, "error").trim().to_string();
            if !err.is_empty() && id.is_some() && app.renewing == id {
                app.renewing = None;
                return;
            }
            if !err.is_empty() {
                if relink {
                    app.sub_edited(&id.unwrap_or_default(), err);
                } else if is_new && !plugin {
                    app.not_added(err);
                } else {
                    app.say(err);
                }
                if is_new && bool_of(&r, "needHwid", false) && !app.settings.send_hwid && app.hwid_retry != url {
                    app.hwid_retry = url;
                    app.mark(NAV);
                }
                return;
            }
            if is_new && !app.hwid_retry.is_empty() {
                app.hwid_retry.clear();
                app.mark(NAV);
            }
            let bad = || t("Не удалось прочитать подписку", "Couldn't read the subscription");
            let sub = r.get("sub").and_then(Value::as_object).and_then(Sub::from).ok_or_else(bad);
            let saved = sub.and_then(|s| store::save_body(&s.id, &str_of(&r, "body")).map(|_| s));
            match saved {
                Err(e) if relink => app.sub_edited(&id.unwrap_or_default(), e),
                Err(e) => app.say(e),
                Ok(sub) => app.fetched(sub, url, is_new, relink, name),
            }
        });
    }

    fn fetched(&mut self, mut sub: Sub, url: String, is_new: bool, relink: bool, name: Option<String>) {
        let id = sub.id.clone();
        self.cancel_auto_pick();
        if self.ping_sub.as_ref() == Some(&id) {
            self.ping_generation += 1;
            self.core.send(json!({"cmd": "pingCancel"}));
            self.pinging = false;
            self.waiting.clear();
            self.ping_sub = None;
            self.ping_flush.stop();
        }
        self.pings_by_sub.remove(&id);
        if self.settings.sub.as_ref() == Some(&id) {
            self.pings.clear();
        }
        match self.subs.iter_mut().find(|s| s.id == id) {
            Some(s) => {
                sub.custom_name = if relink { name } else { s.custom_name.clone() };
                *s = sub.clone();
            }
            None => {
                if name.is_some() && sub.title.as_deref().unwrap_or_default().trim().is_empty() {
                    sub.custom_name = name;
                }
                self.subs.push(sub.clone());
            }
        }
        let mut next = self.settings.clone();
        let plugin = plugin_of(&url).is_some();
        if (is_new && !plugin || next.sub.is_none()) && next.sub.as_ref() != Some(&id) {
            self.switch_sub(&mut next, Some(id.clone()));
        }
        if is_new {
            self.set_adding(false);
            self.peek.clear();
        }
        self.change_settings(next);
        self.mark(SUBS | PINGS);
        let renewed = self.renewing.take_if(|r| *r == id).is_some();
        self.load_servers(Some(Box::new(move |app| {
            app.follow(renewed);
        })));
        self.reload(&id);
        if is_new {
            self.link_added(&url);
        }
        if relink {
            self.sub_edited(&id, String::new());
        }
        if plugin && !renewed && self.settings_page == "Plugin" {
            self.say(t("Серверы добавлены в список", "Servers added to the list"));
        } else if !is_new && !relink && self.settings.refresh_notices {
            self.refresh_notice(&sub);
        }
        if self.settings.has_lists() {
            self.update_geo();
        }
    }

    pub fn switch_sub(&mut self, next: &mut Settings, to: Option<String>) {
        let pings = std::mem::take(&mut self.pings);
        if let Some(old) = &self.settings.sub {
            self.pings_by_sub.insert(old.clone(), pings);
            if let Some(p) = &self.settings.profile {
                next.last_servers.insert(old.clone(), p.clone());
            }
        }
        next.profile = to.as_ref().and_then(|id| next.last_servers.get(id).cloned());
        self.pings = to.as_ref().and_then(|id| self.pings_by_sub.get(id).cloned()).unwrap_or_default();
        if to.as_ref() == Some(&self.peek) {
            self.peek.clear();
        }
        next.sub = to;
        self.mark(PINGS | SUBS);
    }

    fn refresh_notice(&mut self, sub: &Sub) {
        let Some(body) = store::body(&sub.id) else { return };
        let id = sub.id.clone();
        let title = sub.name();
        self.describe(&body, move |app, r| {
            let all = app.parse_servers(&r, &id);
            let n = all
                .iter()
                .map(|p| if p.members.is_empty() { p.usable() as usize } else { p.members.iter().filter(|m| m.usable()).count() })
                .sum::<usize>();
            let servers = plural(n as i64, "сервер", "сервера", "серверов", "server");
            app.say(
                t("Подписка «%1» обновлена · %2", "Subscription “%1” updated · %2").replace("%1", title.trim()).replace("%2", &servers),
            );
        });
    }

    pub fn add_server(&mut self, text: &str) -> bool {
        let input = local::server_input(text);
        match local::merge(&store::body(local::ID).unwrap_or_default(), &input) {
            Ok(_) => {
                self.add_local(&input);
                true
            }
            Err(e) => {
                self.say(e);
                false
            }
        }
    }

    pub fn add(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
        } else if let Some(to) = local::offer(text) {
            dialogs::send_subs(self, to);
        } else if local::is_servers(text) {
            self.add_local(text);
        } else if valid_link(text) {
            self.fetch(text, None, false, None);
        } else {
            self.not_added(t("Не похоже на ссылку подписки или сервера", "This doesn't look like a subscription or server link"));
        }
    }

    pub fn open_link(&mut self, link: &str) {
        if rules::is_link(link) {
            self.show_link(Link::Route(link.trim().into()));
            return;
        }
        if let Some(to) = local::offer(link) {
            self.show_window();
            dialogs::send_subs(self, to);
            return;
        }
        match local::deep_link(link) {
            Some(Incoming::Servers(text)) => {
                let names = local::preview(&text);
                if names.is_empty() {
                    self.say(t("Не похоже на ссылку на сервер или конфиг", "This doesn't look like a server link or config"));
                    self.show_window();
                } else {
                    self.show_link(Link::Servers { text, names });
                }
            }
            Some(Incoming::Sub { url, name }) => {
                let same = self.subs.iter().find(|s| s.id != local::ID && same_link(&s.url, &url));
                let link = Link::Sub { have: same.map(|s| s.id.clone()), title: same.map(Sub::name).unwrap_or_default(), url, name };
                self.show_link(link);
            }
            None => {}
        }
    }

    pub fn accept_link(&mut self, link: Link) {
        match link {
            Link::Servers { text, .. } => self.add_local(&text),
            Link::Sub { url, name, have, .. } => {
                if let Some((url, id)) = have.and_then(|id| self.sub(&id).map(|s| (s.url.clone(), s.id.clone()))) {
                    self.fetch(&url, Some(id), false, None);
                } else {
                    let name = name.trim().to_string();
                    self.fetch(&url, None, false, Some(name).filter(|n| !n.is_empty()));
                }
            }
            _ => {}
        }
    }

    pub fn retry_with_hwid(&mut self) {
        let url = std::mem::take(&mut self.hwid_retry);
        if !url.is_empty() {
            self.mark(NAV);
            self.change_settings(Settings { send_hwid: true, ..self.settings.clone() });
            self.fetch(&url, None, false, None);
        }
    }

    fn add_local(&mut self, text: &str) {
        let merged = local::merge(&store::body(local::ID).unwrap_or_default(), text);
        if let Err(e) = merged.and_then(|b| store::save_body(local::ID, &b)) {
            self.say(e);
            return;
        }
        match self.subs.iter_mut().find(|s| s.id == local::ID) {
            Some(s) => s.updated = now_s(),
            None => self.subs.push(local::sub()),
        }
        self.set_adding(false);
        self.mark(SUBS);
        if self.settings.sub.as_deref() == Some(local::ID) {
            store::save(&self.subs, &self.settings);
            self.load_servers(None);
        } else {
            self.select_sub(local::ID);
        }
        let count = local::preview(text).len() as i64;
        let said = if count > 1 {
            t("Добавлено в «%1»: %2", "Added to “%1”: %2").replace("%2", &plural(count, "сервер", "сервера", "серверов", "server"))
        } else {
            t("Сервер добавлен в «%1»", "Server added to “%1”")
        };
        self.say(said.replace("%1", &local::title()));
        self.link_added(text);
    }

    fn is_connected(&self, sub: &str, remarks: &str) -> bool {
        self.connected.as_ref().is_some_and(|(s, r)| s == sub && r == remarks)
    }

    pub fn remove_local(&mut self, remarks: &str) {
        if self.sub(local::ID).is_none() {
            return;
        }
        if self.is_connected(local::ID, remarks) {
            self.disconnect();
        }
        match local::without(&store::body(local::ID).unwrap_or_default(), remarks) {
            None => self.remove(local::ID),
            Some(next) => {
                let mut s = self.settings.clone();
                s.pin(local::ID, remarks, false);
                self.save_local(&next, s);
            }
        }
    }

    fn save_local(&mut self, body: &str, next: Settings) {
        if let Err(e) = store::save_body(local::ID, body) {
            self.say(e);
            return;
        }
        self.change_settings(next);
        if self.is_current(local::ID) {
            self.load_servers(None);
        }
        self.reload(local::ID);
    }

    pub fn rename_local(&mut self, remarks: &str, name: &str) {
        let to = name.trim().to_string();
        if to.is_empty() || to == remarks || self.sub(local::ID).is_none() {
            return;
        }
        let body = local::renamed(&store::body(local::ID).unwrap_or_default(), remarks, &to);
        let mut next = self.settings.clone();
        if next.pinned(Some(local::ID)).iter().any(|p| p == remarks) {
            next.pin(local::ID, remarks, false);
            next.pin(local::ID, &to, true);
        }
        let here = next.sub.as_deref() == Some(local::ID);
        if here && next.profile.as_deref() == Some(remarks) {
            next.profile = Some(to.clone());
        }
        if next.last_servers.get(local::ID).is_some_and(|r| r == remarks) {
            next.last_servers.insert(local::ID.into(), to.clone());
        }
        if next.chain_sub == local::ID && next.chain_profile == remarks {
            next.chain_profile = to.clone();
        }
        next.rename_server(local::ID, remarks, &to);
        if here && let Some(p) = self.pings.remove(remarks) {
            self.pings.insert(to.clone(), p);
        }
        if self.is_connected(local::ID, remarks) {
            self.connected = Some((local::ID.into(), to));
        }
        self.save_local(&body, next);
    }

    pub fn refresh(&mut self, id: &str) {
        let id = if id.is_empty() { self.current_id() } else { id.to_string() };
        if let Some(url) = self.sub(&id).map(|s| s.url.clone()) {
            self.fetch(&url, Some(id), false, None);
        }
    }

    pub fn refresh_all(&mut self) {
        for s in self.subs.clone() {
            self.fetch(&s.url, Some(s.id), false, None);
        }
    }

    pub fn remove(&mut self, id: &str) {
        let Some(at) = self.subs.iter().position(|s| s.id == id) else { return };
        if self.connected.as_ref().is_some_and(|(s, _)| s == id) {
            self.disconnect();
        }
        store::remove_body(id);
        let mut all = store::read_json(&countries_file());
        if all.remove(id).is_some() {
            store::write_json(&countries_file(), &all);
        }
        self.subs.remove(at);
        let mut next = self.settings.clone();
        if next.chain_sub == id {
            next.chain_sub.clear();
            next.chain_profile.clear();
            next.chain = false;
        }
        if next.sub.as_deref() == Some(id) {
            let first = self.subs.first().map(|s| s.id.clone());
            self.switch_sub(&mut next, first);
        }
        next.last_servers.remove(id);
        next.forget_sub(id);
        for list in [&mut next.split_subs, &mut next.dedupe_subs, &mut next.auto_skip_subs, &mut next.auto_wl_subs] {
            list.retain(|s| s != id);
        }
        self.pings_by_sub.remove(id);
        self.change_settings(next);
        self.mark(SUBS);
        self.load_servers(None);
    }

    pub fn move_sub(&mut self, id: &str, to: usize) {
        let Some(from) = self.subs.iter().position(|s| s.id == id) else { return };
        if to < self.subs.len() && to != from {
            let s = self.subs.remove(from);
            self.subs.insert(to, s);
            store::save(&self.subs, &self.settings);
            self.mark(SUBS);
        }
    }

    pub fn edit_sub(&mut self, id: &str, name: &str, url: &str, split: bool, dedupe: bool) {
        let Some(sub) = self.sub(id).cloned() else { return };
        let mut next = self.settings.clone();
        for (list, on) in [(&mut next.split_subs, split), (&mut next.dedupe_subs, dedupe)] {
            if on != list.iter().any(|s| s == id) {
                list.retain(|s| s != id);
                if on {
                    list.push(id.into());
                }
            }
        }
        if next != self.settings {
            self.change_settings(next);
            self.mark(SUBS);
            if self.is_current(id) {
                self.load_servers(None);
            } else if id == self.entry_sub {
                self.show_entry_sub(id);
            }
            self.reload(id);
        }
        let custom = Some(name.trim().to_string()).filter(|n| !n.is_empty() && Some(n) != sub.title.as_ref());
        let link = url.trim();
        if sub.is_local() || link.is_empty() || link == sub.url {
            if custom != sub.custom_name {
                if let Some(s) = self.subs.iter_mut().find(|s| s.id == id) {
                    s.custom_name = custom;
                }
                store::save(&self.subs, &self.settings);
                self.mark(SUBS);
            }
            self.sub_edited(id, String::new());
        } else if valid_link(link) {
            self.fetch(link, Some(id.into()), true, custom);
        } else {
            self.sub_edited(id, t("Неверная ссылка подписки", "Invalid subscription link"));
        }
    }

    pub fn check_balancers(&mut self, id: &str, done: impl FnOnce(&mut App, bool) + 'static) {
        if let Some(body) = store::body(id) {
            self.describe(&body, |app, r| {
                let any = array(r.get("profiles")).iter().any(|p| !array(p.get("members")).is_empty());
                done(app, any);
            });
        }
    }

    fn select_sub(&mut self, id: &str) {
        if self.blocked || matches!(self.phase, Phase::Wait | Phase::On) {
            self.show_sub(id);
            return;
        }
        let mut next = Settings { auto_select: false, ..self.settings.clone() };
        self.switch_sub(&mut next, Some(id.into()));
        self.change_settings(next);
        self.load_servers(None);
    }

    pub fn show_sub(&mut self, id: &str) {
        self.peek = id.into();
        self.mark(SERVERS);
        self.reload(id);
    }

    fn reload(&mut self, id: &str) {
        if self.peeked() && self.peek == id {
            let id = id.to_string();
            self.servers_of(&id.clone(), move |app, all| {
                app.every.insert(id, all);
                app.mark(SERVERS);
            });
        }
    }

    pub fn choose(&mut self, sub: &str, remarks: &str) {
        if self.is_current(sub) { self.select_server(remarks) } else { self.auto_choose(sub, remarks, false) }
    }

    pub fn select_server(&mut self, remarks: &str) {
        if !by_remarks(&self.servers, remarks).is_some_and(Server::usable) {
            return;
        }
        let connecting = self.phase == Phase::Wait;
        if connecting && self.settings.profile.as_deref() == Some(remarks) && !self.settings.auto_select {
            return;
        }
        if connecting {
            self.disconnect();
        }
        self.change_settings(Settings { profile: Some(remarks.into()), auto_select: false, ..self.settings.clone() });
        if connecting || matches!(self.phase, Phase::On | Phase::Fail) || self.blocked {
            self.connect();
        }
    }

    pub fn connect_to(&mut self, sub: &str, remarks: &str) {
        if !self.is_current(sub) {
            self.auto_choose(sub, remarks, true);
            return;
        }
        self.select_server(remarks);
        if self.phase != Phase::On {
            self.connect();
        }
    }

    pub fn servers_of(&mut self, id: &str, done: impl FnOnce(&mut App, Vec<Server>) + 'static) {
        if self.is_current(id) && !self.servers.is_empty() {
            let all = self.servers.clone();
            done(self, all);
            return;
        }
        let Some(body) = store::body(id) else { return done(self, Vec::new()) };
        let id = id.to_string();
        self.describe(&body, move |app, r| {
            let all = app.parse_servers(&r, &id);
            done(app, all);
        });
    }

    pub fn show_entry_sub(&mut self, id: &str) {
        self.entry_sub = id.into();
        self.entry_servers = if self.is_current(id) { self.servers.clone() } else { Vec::new() };
        self.mark(ENTRY);
        if id.is_empty() || self.is_current(id) {
            return;
        }
        let id = id.to_string();
        self.servers_of(&id.clone(), move |app, all| {
            if app.entry_sub == id {
                app.entry_servers = all;
                app.mark(ENTRY);
            }
        });
    }

    pub fn copy_links(&mut self, id: &str) {
        self.servers_of(id, |app, list| {
            let mut seen = HashSet::new();
            let all = list.iter().flat_map(|s| std::iter::once(s).chain(&s.members)).map(|s| s.link.as_str());
            let links: Vec<&str> = all.filter(|l| !l.is_empty() && seen.insert(l.to_string())).collect();
            if links.is_empty() {
                app.say(t("Нет серверов для копирования", "No servers to copy"));
                return;
            }
            let text = links.join("\n");
            app.copy(&text);
            app.say(
                t("Скопировано: %1", "Copied %1").replace("%1", &plural(links.len() as i64, "сервер", "сервера", "серверов", "server")),
            );
        });
    }

    fn dead(&self) -> Vec<String> {
        let known = store::body(local::ID).unwrap_or_default();
        let failed = self.pings_of(local::ID).iter().filter(|(_, p)| p.ms.is_none_or(|ms| ms < 0)).map(|(n, _)| n.clone());
        failed.filter(|r| local::without(&known, r).is_none_or(|less| less != known)).collect()
    }

    pub fn ask_remove_dead(&mut self) {
        if self.pings_of(local::ID).is_empty() {
            return self.say(t("Сначала проверьте пинг серверов", "Check server ping first"));
        }
        let dead = self.dead();
        if dead.is_empty() {
            return self.say(t("Нерабочих серверов нет", "No unreachable servers"));
        }
        let count = plural(dead.len() as i64, "сервер", "сервера", "серверов", "server");
        let ask = dialogs::Confirm::new(
            t("Удалить нерабочие серверы?", "Delete unreachable servers?"),
            t("Не ответили на последнюю проверку: %1.", "Didn't respond to the last check: %1.").replace("%1", &count),
            t("Удалить серверы", "Delete servers"),
            move |app| app.remove_dead(&dead),
        );
        dialogs::confirm(self, ask.delete());
    }

    fn remove_dead(&mut self, dead: &[String]) {
        let Some(mut next) = store::body(local::ID) else { return };
        let mut gone = 0;
        for r in dead {
            match local::without(&next, r) {
                Some(less) if less == next => {}
                Some(less) => {
                    next = less;
                    gone += 1;
                }
                None => {
                    next.clear();
                    gone += 1;
                    break;
                }
            }
        }
        if gone == 0 {
            return;
        }
        if dead.iter().any(|r| self.is_connected(local::ID, r)) {
            self.disconnect();
        }
        if next.is_empty() {
            self.remove(local::ID);
        } else {
            let mut s = self.settings.clone();
            dead.iter().for_each(|r| s.pin(local::ID, r, false));
            self.save_local(&next, s);
        }
        self.say(t("Удалено: %1", "Deleted %1").replace("%1", &plural(gone, "сервер", "сервера", "серверов", "server")));
    }

    pub fn auto_update_subs(&mut self) {
        if !self.settings.auto_update || !self.online {
            return;
        }
        let now = now_s();
        for s in self.subs.clone() {
            let due = now - s.updated > s.interval_hours.unwrap_or(24).max(1) * 3600;
            if due && now - self.sub_tried.get(&s.id).copied().unwrap_or(0) >= RETRY_S {
                self.sub_tried.insert(s.id.clone(), now);
                self.refresh(&s.id);
            }
        }
    }

    pub fn sub_left(&self, s: &Sub) -> Vec<String> {
        let mut facts = Vec::new();
        if s.total > 0 {
            facts.push(t("%1 из %2", "%1 of %2").replace("%1", &fmt::bytes(s.upload + s.download)).replace("%2", &fmt::bytes(s.total)));
        }
        if s.expire > 0 {
            facts.push(if s.expire < now_s() {
                t("Закончилась", "Expired")
            } else {
                t("Закончится ", "Expires ") + &fmt::until(s.expire)
            });
        }
        facts
    }

    pub fn sub_facts(&self, s: &Sub) -> String {
        let mut facts = self.sub_left(s);
        if s.updated > 0 {
            facts.push(t("Обновлена ", "Updated ") + &fmt::ago(now_s() - s.updated));
        }
        facts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links() {
        assert!(same_link("https://A.com/x/", "https://a.com/x#name"));
        assert!(!same_link("https://a.com/x?t=1", "https://a.com/x?t=2"));
        assert!(!same_link("https://a.com:8443/x", "https://a.com/x"));
    }
}
