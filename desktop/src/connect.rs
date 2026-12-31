use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use serde_json::{Value, json};

use crate::app::{App, CONN, PINGS, Phase, Picked, SETTINGS, endpoints_of};
use crate::model::{Server, Settings, best, by_remarks, split_flag};
use crate::rules::Target;
use crate::util::*;
use crate::{dialogs, fmt, net, platform, rt, rules, store, sysproxy};

pub const NET_MS: u64 = 4000;
const FAILING_GAP_MS: i64 = 60_000;

fn ping_code(mode: &str) -> i64 {
    match mode {
        "tcp" => 0,
        "icmp" => 2,
        "proxy2" => 3,
        _ => 1,
    }
}

impl App {
    pub fn options(&self) -> Result<Obj, String> {
        let s = &self.settings;
        let sub = self.current();
        let mut o = s.to_json();
        o.remove("sets");
        o.insert("routingMode".into(), json!(self.mode()));
        o.insert("serverDns".into(), json!(s.server_dns_arg()));
        o.insert("userRules".into(), json!(s.effective_rules()));
        o.insert("dns".into(), json!(s.dns_for(sub.map(|s| s.id.as_str()), s.profile.as_deref())));
        o.insert("proxyHosts".into(), json!(net::check_hosts(&s.ip_url)));
        o.insert("services".into(), s.services.iter().map(|s| s.query()).collect());
        if let Some(r) = sub.and_then(|s| s.routing.as_deref()).and_then(parse_object) {
            o.insert("subRouting".into(), Value::Object(r));
        }
        o.remove("chain");
        o.remove("fragment");
        if let Some((sub, profile)) = s.chain_entry() {
            let body = store::body(&sub).ok_or_else(|| {
                t(
                    "Вход цепочки был в удалённой подписке — выберите его заново",
                    "The chain entry was in a removed subscription: pick it again",
                )
            })?;
            o.insert("chain".into(), json!({"config": body, "profile": profile}));
        }
        if s.fragment {
            o.insert("fragment".into(), json!({"length": s.fragment_length, "interval": s.fragment_interval}));
        }
        let mut servers = Vec::new();
        for (targets, tag) in rules::server_tags(&s.active()) {
            let mut list: Vec<Value> = self
                .expanded(&targets)
                .iter()
                .filter_map(|(sub, profile)| Some(json!({"config": store::body(sub)?, "profile": profile})))
                .collect();
            if list.is_empty() {
                continue;
            }
            let mut main = object(list.remove(0));
            main.insert("tag".into(), json!(tag));
            if !list.is_empty() {
                main.insert("backups".into(), Value::Array(list));
            }
            servers.push(Value::Object(main));
        }
        if !servers.is_empty() {
            o.insert("servers".into(), Value::Array(servers));
        }
        Ok(o)
    }

    fn expanded(&self, targets: &[rules::Target]) -> Vec<rules::Target> {
        let mut out = Vec::new();
        for (sub, profile) in targets {
            let names = match self.best_lists.get(sub) {
                Some(all) if profile.is_empty() => best(all, self.pings_of(sub)),
                _ if profile.is_empty() => Vec::new(),
                _ => vec![profile.clone()],
            };
            for name in names {
                let one = (sub.clone(), name);
                if !out.contains(&one) {
                    out.push(one);
                }
            }
        }
        out
    }

    fn best_missing(&self) -> Option<String> {
        let on = self.settings.active();
        let all = on.iter().filter(|r| r.action == "server").flat_map(|r| &r.servers);
        all.filter(|(sub, profile)| profile.is_empty() && !self.best_lists.contains_key(sub)).map(|t| t.0.clone()).next()
    }

    pub fn options_or_say(&mut self) -> Option<Obj> {
        self.options().map_err(|e| self.say(e)).ok()
    }

    pub fn tune(&mut self) -> Option<Obj> {
        let mut o = self.options_or_say()?;
        o.remove("servers");
        Some(o)
    }

    pub fn connect(&mut self) {
        if self.phase == Phase::Wait {
            return;
        }
        if self.settings.auto_select && !self.stopping && self.core.alive() {
            self.auto_pick(true, false, false, false);
        } else {
            self.connect_selected();
        }
    }

    pub fn need_tun(&mut self) -> bool {
        if self.settings.conn_mode != "tun" || self.tun_capable {
            return false;
        }
        let proxy = |app: &mut App| {
            app.set("connMode", json!("proxy"), false);
            app.connect();
        };
        let through = t("Включить через прокси", "Use proxy mode");
        let ask = dialogs::Confirm::new(
            t("Нужны права для режима «Весь трафик»", "“All traffic” mode needs permission"),
            t(
                "Чтобы направлять через VPN все приложения, один раз подтвердите права администратора. Либо включите режим прокси.",
                "To send every app through the VPN, confirm administrator rights once. Or use proxy mode.",
            ),
            t("Разрешить", "Allow"),
            |app| {
                app.connect_granted = true;
                app.grant_tun();
            },
        )
        .or(through, proxy);
        dialogs::confirm(self, ask);
        true
    }

    pub fn connect_selected(&mut self) {
        self.moving = false;
        self.start_selected(false);
    }

    pub fn move_to_selected(&mut self) {
        self.start_selected(self.phase == Phase::On);
    }

    fn start_selected(&mut self, moving: bool) {
        if self.phase == Phase::Wait {
            return;
        }
        if self.stopping {
            self.resume_after_stop = true;
            self.set_phase(Phase::Wait);
            return;
        }
        if !self.core.alive() {
            self.respawns.clear();
            self.swap_core(self.core.elevated);
        }
        let Some(sub) = self.current().map(|s| s.id.clone()) else { return };
        let Some(profile) = self.settings.profile.clone() else {
            self.say(t("Выберите сервер", "Choose a server"));
            return;
        };
        let Some(body) = store::body(&sub) else { return };
        if self.need_tun() {
            return;
        }
        if let Some(id) = self.best_missing() {
            let epoch = self.epoch;
            self.servers_of(&id.clone(), move |app, all| {
                app.best_lists.insert(id, all);
                if app.epoch == epoch {
                    app.start_selected(moving);
                }
            });
            return;
        }
        let Some(opts) = self.options_or_say() else { return };
        self.best_lists.clear();
        self.routes_now = self.routed();
        self.pending_server = match by_remarks(&self.servers, &profile).filter(|_| self.servers_sub == sub) {
            Some(s) => {
                Picked { sub: sub.clone(), remarks: s.remarks.clone(), name: s.name.clone(), flag: s.flag.clone(), link: s.link.clone() }
            }
            None => {
                let (flag, rest) = split_flag(&profile);
                Picked {
                    sub: sub.clone(),
                    remarks: profile.clone(),
                    name: if rest.is_empty() { profile.clone() } else { rest },
                    flag,
                    link: String::new(),
                }
            }
        };
        self.pending = Some((sub, profile.clone()));
        self.failure.clear();
        self.offline = false;
        self.server_down = false;
        self.moving = moving;
        if !moving {
            self.set_phase(Phase::Wait);
        }
        let s = &self.settings;
        let cmd = json!({
            "cmd": "start", "text": body, "profile": profile, "options": opts, "tun": s.conn_mode == "tun", "port": s.port,
            "killSwitch": s.kill_switch, "mtu": s.tun_mtu(), "keep": true, "keepFlows": moving,
        });
        self.pending_options = opts;
        self.core.send(cmd);
        self.guard_start();
    }

    pub fn disconnect(&mut self) {
        self.cancel_auto_pick();
        self.resume_after_stop = false;
        self.failure.clear();
        self.offline = false;
        self.server_down = false;
        if !self.stopping {
            self.epoch += 1;
            self.health.stop();
            if self.blocked && !self.core.alive() {
                self.swap_core(self.core.elevated);
            }
            self.stopping = true;
            self.core.send(json!({"cmd": "stop"}));
            self.proxy_off();
            self.blocked = false;
        }
        self.set_phase(Phase::Off);
    }

    pub fn toggle(&mut self) {
        if matches!(self.phase, Phase::On | Phase::Wait) || self.blocked { self.disconnect() } else { self.connect() }
    }

    pub fn grant_tun(&mut self) {
        if std::mem::replace(&mut self.granting, true) {
            return;
        }
        self.mark(SETTINGS);
        rt::spawn(platform::grant_tun, |app, done| {
            app.granting = false;
            app.mark(SETTINGS);
            if let Err(e) = done {
                app.connect_granted = false;
                if cfg!(target_os = "macos") && app.phase == Phase::On {
                    app.set("connMode", json!("proxy"), false);
                }
                let about = t(
                    "Выполните эту команду в терминале, затем ещё раз нажмите «Разрешить».",
                    "Run this command in a terminal, then press “Allow” again.",
                );
                return app.not_root(e, about);
            }
            if matches!(app.phase, Phase::On | Phase::Wait) {
                app.disconnect();
            }
            app.win_tun = false;
            app.restart_core();
            app.say(t("Режим «Весь трафик» разрешён", "“All traffic” mode allowed"));
        });
    }

    fn not_root(&mut self, e: String, about: String) {
        match e.strip_prefix(platform::BY_HAND) {
            Some(command) => dialogs::by_hand(self, command, about),
            None => self.say(e),
        }
    }

    pub fn revoke_tun(&mut self) {
        if std::mem::replace(&mut self.granting, true) {
            return;
        }
        self.revoking = true;
        self.mark(SETTINGS);
        rt::spawn(platform::revoke_tun, |app, done| {
            (app.granting, app.revoking) = (false, false);
            app.mark(SETTINGS);
            if let Err(e) = done {
                let about = t(
                    "Выполните эту команду в терминале, затем перезапустите ryNet.",
                    "Run this command in a terminal, then restart ryNet.",
                );
                return app.not_root(e, about);
            }
            app.win_tun = false;
            app.set("connMode", json!("proxy"), false);
            app.restart_core();
            app.set_tun_capable(false);
            app.say(t("Разрешение забрали, включён режим прокси", "Permission removed, proxy mode is on"));
        });
    }

    pub fn holds_proxy(&self) -> bool {
        self.settings.kill_switch && self.sys_proxy_on
    }

    pub fn proxy_off(&mut self) {
        if std::mem::take(&mut self.sys_proxy_on) {
            self.mark(CONN);
            self.serial(sysproxy::disable);
        }
    }

    pub fn proxy_on(&mut self, port: i64) {
        self.serial(move || {
            let ok = sysproxy::enable(port);
            rt::post(move |app| {
                if !ok {
                    app.say(t("Не удалось включить системный прокси", "Couldn't turn on the system proxy"));
                } else if app.phase != Phase::On {
                    app.serial(sysproxy::disable);
                } else {
                    app.sys_proxy_on = true;
                    app.mark(CONN);
                }
            });
        });
    }

    pub fn lookup_exit(&mut self, port: Option<i64>, attempt: u64) {
        let epoch = self.epoch;
        let url = self.settings.ip_url.clone();
        if attempt == 0 {
            self.exit_ip.clear();
            self.exit_flag.clear();
            self.mark(CONN);
        }
        rt::spawn(
            move || net::exit_ip(&url, port),
            move |app, got| {
                if epoch != app.epoch || app.phase != Phase::On {
                    return;
                }
                let Some((ip, country)) = got else {
                    if attempt < 2 {
                        rt::later(2000 * (attempt + 1), move |app| {
                            if epoch == app.epoch {
                                app.lookup_exit(port, attempt + 1);
                            }
                        });
                    }
                    return;
                };
                app.exit_ip = ip;
                app.exit_flag = fmt::flag_of(&country);
                app.mark(CONN);
                let Some((sub, profile)) = app.connected.clone() else { return };
                if app.exit_flag.is_empty() || app.mode() == "direct" || app.settings.chain_entry().is_some() || !app.is_current(&sub) {
                    return;
                }
                if let Some(p) = by_remarks(&app.servers, &profile).filter(|p| p.members.is_empty()) {
                    let endpoints = endpoints_of(std::slice::from_ref(p));
                    app.put_countries(&sub, &HashMap::from([(profile, country)]), &endpoints);
                }
            },
        );
    }

    fn send_ping(&mut self, body: String, names: Vec<String>, parallel: i64, tune: Obj) {
        let s = &self.settings;
        let cmd = json!({
            "cmd": "ping", "generation": self.ping_generation, "text": body, "names": names, "mode": ping_code(&s.ping_mode),
            "parallel": parallel, "timeoutMs": s.ping_timeout * 1000, "url": s.ping_url, "tune": tune,
        });
        self.core.send(cmd);
    }

    pub fn ping(&mut self, only: &[String]) {
        if self.pinging {
            return;
        }
        let Some(body) = self.current_body() else { return };
        let Some(tune) = self.tune() else { return };
        let names: Vec<String> = self
            .servers
            .iter()
            .filter(|s| s.usable() && (only.is_empty() || only.contains(&s.remarks)))
            .map(|s| s.remarks.clone())
            .collect();
        self.ui.frozen = Some((self.current_id(), self.pings.clone()));
        if only.is_empty() {
            self.pings.clear();
        } else {
            self.pings.retain(|n, _| !names.contains(n));
        }
        self.pinging = true;
        self.ping_generation += 1;
        self.ping_sub = self.settings.sub.clone();
        self.waiting = names.clone();
        self.mark(PINGS);
        self.send_ping(body, names, self.settings.ping_parallel, tune);
    }

    pub fn stop_ping(&mut self) {
        if self.pinging {
            self.core.send(json!({"cmd": "pingCancel"}));
        }
    }

    pub fn ping_some(&mut self, remarks: &[String], sub: &str) {
        if self.pinging {
            return;
        }
        let id = if sub.is_empty() { self.settings.sub.clone().unwrap_or_default() } else { sub.to_string() };
        let Some(body) = store::body(&id) else { return };
        let Some(mut tune) = self.tune() else { return };
        tune.insert("dns".into(), json!(self.settings.dns_for(Some(&id), remarks.first().map(String::as_str))));
        let here = self.settings.sub.as_ref() == Some(&id);
        let names: Vec<String> =
            remarks.iter().filter(|r| !here || by_remarks(&self.servers, r).is_some_and(|s| s.supported)).cloned().collect();
        if names.is_empty() {
            return;
        }
        self.ui.frozen = Some((id.clone(), self.pings_of(&id).clone()));
        let results = if here { &mut self.pings } else { self.pings_by_sub.entry(id.clone()).or_default() };
        results.retain(|n, _| !names.contains(n));
        self.ping_generation += 1;
        self.ping_sub = Some(id);
        self.pinging = true;
        self.waiting = names.clone();
        self.mark(PINGS);
        let parallel = self.settings.ping_parallel.min(names.len() as i64);
        self.send_ping(body, names, parallel, tune);
    }

    pub fn check_health(&mut self, again: bool) {
        if self.phase != Phase::On || (again && self.checking_health) || self.stopping {
            return;
        }
        let Some(target) = self.connected.clone() else { return };
        let Some(body) = store::body(&target.0) else { return };
        let epoch = self.epoch;
        self.checking_health = true;
        let cmd = json!({"cmd": "probe", "text": body, "profile": target.1, "options": self.active_options});
        self.core.request(cmd, move |app, r| {
            if epoch != app.epoch || app.phase != Phase::On {
                app.checking_health = false;
                return;
            }
            let ok = r.contains_key("ms");
            if ok || !app.online {
                app.checking_health = false;
                if ok && !app.follow(false) {
                    app.flaps.answered(&target, now_ms());
                    app.set_server_down(false);
                }
                return;
            }
            if again {
                rt::later(5000, |app| app.check_health(false));
                return;
            }
            app.checking_health = false;
            app.leave_server(target, body);
        });
    }

    fn leave_server(&mut self, target: Target, body: String) {
        self.flaps.failed(&target, now_ms());
        if self.settings.auto_select {
            self.auto_pick(false, true, false, false);
        } else if self.settings.auto_switch {
            self.switch_away(self.epoch, body, target.1);
        } else {
            self.set_server_down(true);
        }
    }

    pub fn on_failing(&mut self) {
        self.flaps.down();
        self.react_failing();
    }

    fn react_failing(&mut self) {
        if self.phase != Phase::On || self.stopping || self.follow(false) {
            return;
        }
        if !self.settings.health_check && !self.settings.auto_select {
            return self.renew();
        }
        if self.checking_health || self.auto_run.is_some() {
            return;
        }
        let now = now_ms();
        let again = self.connected.clone().filter(|t| self.flaps.repeated(t, now));
        let rest = self.last_failing + FAILING_GAP_MS - now;
        if again.is_none() && rest > 0 {
            self.failing_again.once(rest as u64, |app| {
                if app.flaps.is_down() {
                    app.react_failing();
                }
            });
            return;
        }
        self.last_failing = now;
        match again.and_then(|t| Some((store::body(&t.0)?, t))) {
            Some((body, target)) => self.leave_server(target, body),
            None => self.check_health(true),
        }
    }

    pub fn set_server_down(&mut self, on: bool) {
        if self.phase != Phase::On || on == self.server_down {
            return;
        }
        self.server_down = on;
        self.mark(CONN);
        if on {
            if self.settings.health_notify {
                self.alert("ryNet", &t("Сервер не отвечает", "Server not responding"));
            }
            self.renew();
        }
    }

    pub fn on_retrying(&mut self, e: &Obj) {
        if self.stopping {
            return;
        }
        self.failure = str_of(e, "message");
        let hold = self.holds_proxy();
        self.blocked = bool_of(e, "blocked", false) || hold;
        self.offline = bool_of(e, "offline", false);
        if self.phase == Phase::On {
            self.cancel_auto_pick();
            self.health.stop();
            self.epoch += 1;
            self.clear_connection();
            if !hold {
                self.proxy_off();
            }
            if self.settings.health_notify {
                self.alert("ryNet", &self.failure);
            }
        }
        self.set_phase(Phase::Wait);
        self.guard_start();
        self.renew();
        if self.offline || self.auto_run.is_some() || long_of(e, "attempt") % 3 != 2 {
            return;
        }
        if self.settings.auto_select {
            self.auto_pick(true, false, false, false);
        } else if let Some((sub, profile)) = self.pending.clone().filter(|_| self.settings.auto_switch)
            && let Some(body) = store::body(&sub)
        {
            self.switch_away(self.epoch, body, profile);
        }
    }

    pub fn retry_text(&self) -> String {
        if self.offline {
            return t("Нет сети\nVPN подключится, когда она появится", "No network\nVPN will connect once you're back online");
        }
        if self.failure.is_empty() {
            return String::new();
        }
        let tail = if self.blocked {
            t("Трафик закрыт, повторное подключение…", "Traffic blocked, reconnecting…")
        } else {
            t("Повторное подключение…", "Reconnecting…")
        };
        format!("{}\n{tail}", self.failure)
    }

    fn switch_away(&mut self, epoch: u64, body: String, from: String) {
        let avoid = self.flaps.avoid(now_ms());
        let used = if self.phase == Phase::On { &self.connected } else { &self.pending };
        let same = used.as_ref().is_some_and(|(sub, _)| self.is_current(sub));
        let mut candidates: Vec<Server> = self.servers.iter().filter(|s| same && s.usable() && s.remarks != from).cloned().collect();
        let fresh = |s: &Server| used.as_ref().is_some_and(|(sub, _)| !avoid.contains(&(sub.clone(), s.remarks.clone())));
        if candidates.iter().any(fresh) {
            candidates.retain(fresh);
        }
        candidates.sort_by_key(|s| self.pings.get(&s.remarks).and_then(|p| p.ms).unwrap_or(i64::MAX));
        candidates.truncate(5);
        if candidates.is_empty() {
            self.set_server_down(true);
            return;
        }
        let options = if self.phase == Phase::On { self.active_options.clone() } else { self.pending_options.clone() };
        let results: Rc<RefCell<Vec<(Option<i64>, usize)>>> = Rc::default();
        let candidates = Rc::new(candidates);
        let from = by_remarks(&self.servers, &from).map_or(from.clone(), |s| s.name.clone());
        for (i, c) in candidates.clone().iter().enumerate() {
            let (results, candidates, from) = (results.clone(), candidates.clone(), from.clone());
            let cmd = json!({"cmd": "probe", "text": body, "profile": c.remarks, "options": options});
            self.core.request(cmd, move |app, r| {
                results.borrow_mut().push((r.get("ms").and_then(num), i));
                if results.borrow().len() < candidates.len() || epoch != app.epoch {
                    return;
                }
                let best = results.borrow().iter().filter_map(|(ms, i)| Some(((*ms)?, *i))).min();
                let Some((_, best)) = best else {
                    app.set_server_down(true);
                    return;
                };
                let best = &candidates[best];
                app.say(
                    t("«%1» не отвечает — переключено на «%2»", "“%1” isn't responding — switched to “%2”")
                        .replace("%1", &from)
                        .replace("%2", &best.name),
                );
                app.change_settings(Settings { profile: Some(best.remarks.clone()), ..app.settings.clone() });
                if app.phase == Phase::Wait {
                    app.phase = Phase::Off;
                }
                app.connect();
            });
        }
    }
}
