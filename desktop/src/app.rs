use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

use serde_json::{Value, json};

use crate::autopick::{AutoInfo, Run};
use crate::corelink::Core;
use crate::dialogs::{Dialogs, Plugins};
use crate::fmt;
use crate::logs::Log;
use crate::model::{self, Ping, Server, Settings, Sub, by_remarks};
use crate::rt::{self, Alarm};
use crate::rules::Target;
use crate::rulesops::Routed;
use crate::tray::Tray;
use crate::update::{Found, Install};
use crate::util::*;
use crate::view::Ui;
use crate::{net, platform, store, sysproxy, update};

pub const SUBS: u32 = 1;
pub const SERVERS: u32 = 1 << 1;
pub const PINGS: u32 = 1 << 2;
pub const CONN: u32 = 1 << 3;
pub const STATS: u32 = 1 << 4;
pub const SETTINGS: u32 = 1 << 5;
pub const NAV: u32 = 1 << 6;
pub const NOTICE: u32 = 1 << 7;
pub const SPEED: u32 = 1 << 8;
pub const AUTO: u32 = 1 << 9;
pub const ENTRY: u32 = 1 << 10;
pub const UPDATE: u32 = 1 << 11;
pub const LOG: u32 = 1 << 12;
pub const DIALOG: u32 = 1 << 13;
pub const THEME: u32 = 1 << 14;
pub const ALL: u32 = u32::MAX;

const COUNTRY_TTL: i64 = 7 * 24 * 3600 * 1000;
const START_GUARD: u64 = 120_000;
const RETRY_MS: u64 = 30_000;
const EXPIRY: u64 = 6 * 3600 * 1000;
pub const CLOCK: u64 = 60_000;

pub type Pings = HashMap<String, Ping>;
pub type Then = Box<dyn FnOnce(&mut App)>;
type Job = Box<dyn FnOnce() + Send>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Off,
    Wait,
    On,
    Fail,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picked {
    pub sub: String,
    pub remarks: String,
    pub name: String,
    pub flag: String,
    pub link: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Speed {
    pub sub: String,
    pub profile: String,
    pub name: String,
    pub kind: String,
    pub running: bool,
    pub phase: i64,
    pub value: f64,
    pub fraction: f64,
    pub ping: f64,
    pub jitter: f64,
    pub download: f64,
    pub upload: f64,
    pub target: String,
    pub error: String,
}

pub struct App {
    pub ui: Ui,
    pub mini: crate::mini::State,
    pub core: Core,
    pub dirty: u32,
    pub subs: Vec<Sub>,
    pub settings: Settings,
    pub servers: Vec<Server>,
    pub servers_sub: String,
    pub loading: u64,
    pub reading: bool,
    pub peek: String,
    pub every: BTreeMap<String, Vec<Server>>,
    pub reload: bool,
    pub startup_ping: bool,

    pub phase: Phase,
    pub failure: String,
    pub blocked: bool,
    pub offline: bool,
    pub server_down: bool,
    pub stopping: bool,
    pub resume_after_stop: bool,
    pub moving: bool,
    pub restart_after_stop: bool,
    pub reconnect_after_ready: bool,
    pub epoch: u64,
    pub since: i64,
    pub connected: Option<Target>,
    pub connected_server: Picked,
    pub pending: Option<Target>,
    pub pending_server: Picked,
    pub pending_options: Obj,
    pub active_options: Obj,
    pub routes_now: Routed,
    pub best_lists: HashMap<String, Vec<Server>>,
    pub proxy_port: Option<i64>,
    pub local_busy: bool,
    pub exit_ip: String,
    pub exit_flag: String,
    pub upload: i64,
    pub download: i64,
    pub stats_on: bool,
    pub sys_proxy_on: bool,
    pub tun_capable: bool,
    pub win_tun: bool,
    pub granting: bool,
    pub revoking: bool,
    pub online: bool,
    pub online_at: i64,
    pub core_version: String,
    pub hwid_default: String,
    pub smart_rules: Obj,
    pub respawns: Vec<i64>,
    pub checking_health: bool,
    pub last_failing: i64,
    pub flaps: crate::flaps::Flaps,
    pub pause: crate::pause::Pause,
    pub usage: Option<Obj>,
    pub failing_again: Alarm,

    pub pings: Pings,
    pub pings_by_sub: HashMap<String, Pings>,
    pub pinging: bool,
    pub ping_generation: i64,
    pub ping_sub: Option<String>,
    pub waiting: Vec<String>,

    pub fetching: usize,
    pub add_error: String,
    pub hwid_retry: String,
    pub sub_tried: HashMap<String, i64>,
    pub renewed: HashMap<String, i64>,
    pub renewing: Option<String>,

    pub nav: String,
    pub settings_page: String,
    pub adding: bool,
    pub connect_granted: bool,
    pub intro_link: String,
    pub plug: Plugins,
    pub lists: crate::geo::Lists,
    pub entry_pick: bool,
    pub entry_sub: String,
    pub entry_servers: Vec<Server>,
    pub notice: String,
    pub visible: bool,
    pub focused: bool,
    pub dialogs: Dialogs,

    pub speed: Option<Speed>,
    pub speed_shown: i64,
    pub log: Log,

    pub auto_run: Option<Run>,
    pub auto_seq: u64,
    pub auto_info: AutoInfo,
    pub auto_full_at: i64,
    pub auto_deep_at: i64,
    pub auto_servers: BTreeMap<String, Vec<String>>,
    pub auto_groups: BTreeMap<String, Vec<Server>>,
    pub auto_transports: Vec<String>,

    pub update: Option<Found>,
    pub update_at: i64,
    pub update_retry_at: i64,
    pub update_checking: bool,
    pub update_none: bool,
    pub update_step: crate::update::Step,
    pub install: Option<Install>,
    pub reporting: bool,
    pub report_retry_at: i64,
    pub tick_at: i64,

    pub tray: Tray,
    pub ping_flush: Alarm,
    pub health: Alarm,
    pub start_guard: Alarm,
    pub auto: Alarm,
    pub auto_net: Alarm,
    pub net_change: Alarm,
    pub clock: Alarm,
    pub expiry: Alarm,
    pub notice_timer: Alarm,
    pub reroute_wait: Alarm,
    pub lists_wait: Alarm,
    jobs: Option<Sender<Job>>,
    worker: Option<JoinHandle<()>>,
}

impl App {
    pub fn new(ui: Ui) -> App {
        let (subs, mut settings) = store::load();
        if settings.sub.is_none() {
            settings.sub = subs.first().map(|s| s.id.clone());
        }
        let win_tun = cfg!(windows) && settings.conn_mode == "tun" && platform::check_win_tun();
        let core = Core::new(settings.debug_log, win_tun, None);
        let (jobs, inbox) = channel::<Job>();
        let worker = std::thread::spawn(move || inbox.into_iter().for_each(|job| job()));
        let saved = store::read_json(&update_file());
        let startup_ping = settings.ping_on_start;
        let app = App {
            ui,
            mini: Default::default(),
            core,
            dirty: ALL,
            subs,
            settings,
            servers: Vec::new(),
            servers_sub: String::new(),
            loading: 0,
            reading: false,
            peek: String::new(),
            every: BTreeMap::new(),
            reload: false,
            startup_ping,
            phase: Phase::Off,
            failure: String::new(),
            blocked: false,
            offline: false,
            server_down: false,
            stopping: false,
            resume_after_stop: false,
            moving: false,
            restart_after_stop: false,
            reconnect_after_ready: false,
            epoch: 0,
            since: 0,
            connected: None,
            connected_server: Picked::default(),
            pending: None,
            pending_server: Picked::default(),
            pending_options: Obj::new(),
            active_options: Obj::new(),
            routes_now: Routed::default(),
            best_lists: HashMap::new(),
            proxy_port: None,
            local_busy: false,
            exit_ip: String::new(),
            exit_flag: String::new(),
            upload: 0,
            download: 0,
            stats_on: false,
            sys_proxy_on: false,
            tun_capable: false,
            win_tun,
            granting: false,
            revoking: false,
            online: true,
            online_at: 0,
            core_version: String::new(),
            hwid_default: String::new(),
            smart_rules: Obj::new(),
            respawns: Vec::new(),
            checking_health: false,
            last_failing: 0,
            flaps: Default::default(),
            pause: Default::default(),
            usage: None,
            failing_again: Alarm::default(),
            pings: Pings::new(),
            pings_by_sub: HashMap::new(),
            pinging: false,
            ping_generation: 0,
            ping_sub: None,
            waiting: Vec::new(),
            fetching: 0,
            add_error: String::new(),
            hwid_retry: String::new(),
            sub_tried: HashMap::new(),
            renewed: HashMap::new(),
            renewing: None,
            nav: "home".into(),
            settings_page: String::new(),
            adding: false,
            connect_granted: false,
            intro_link: String::new(),
            plug: Plugins::default(),
            lists: Default::default(),
            entry_pick: false,
            entry_sub: String::new(),
            entry_servers: Vec::new(),
            notice: String::new(),
            visible: true,
            focused: true,
            dialogs: Dialogs::default(),
            speed: None,
            speed_shown: 0,
            log: Log::default(),
            auto_run: None,
            auto_seq: 0,
            auto_info: AutoInfo::load(),
            auto_full_at: 0,
            auto_deep_at: 0,
            auto_servers: BTreeMap::new(),
            auto_groups: BTreeMap::new(),
            auto_transports: Vec::new(),
            update: saved
                .get("found")
                .and_then(Value::as_object)
                .and_then(Found::from_json)
                .filter(|f| update::newer(platform::VERSION, &f.version)),
            update_at: long_of(&saved, "checkedAt"),
            update_retry_at: 0,
            update_checking: false,
            update_none: false,
            update_step: Default::default(),
            install: None,
            reporting: false,
            report_retry_at: 0,
            tick_at: now_ms(),
            tray: Tray::default(),
            ping_flush: Alarm::default(),
            health: Alarm::default(),
            start_guard: Alarm::default(),
            auto: Alarm::default(),
            auto_net: Alarm::default(),
            net_change: Alarm::default(),
            clock: Alarm::default(),
            expiry: Alarm::default(),
            notice_timer: Alarm::default(),
            reroute_wait: Alarm::default(),
            lists_wait: Alarm::default(),
            jobs: Some(jobs),
            worker: Some(worker),
        };
        app.serial(sysproxy::recover);
        app
    }

    pub fn start(&mut self, autostart: bool) {
        self.pause.fresh();
        self.watch_screen();
        net::watch(|| rt::post(App::medium_changed));
        self.load_servers(None);
        self.auto_update_subs();
        self.clock.every(CLOCK, |app| {
            app.report_tick();
            app.clock_tick();
        });
        self.tray.start(self.tray_state());
        self.expiry_alerts();
        self.expiry.every(EXPIRY, App::expiry_alerts);
        self.reconnect_after_ready = autostart;
    }

    #[cfg(target_os = "macos")]
    pub fn start_alone(&mut self) {
        if self.core_version.is_empty() {
            self.reconnect_after_ready = true;
        } else {
            self.connect();
        }
    }

    pub fn shutdown(mut self) {
        self.cancel_auto_pick();
        self.jobs = None;
        if let Some(w) = self.worker.take() {
            for _ in 0..100 {
                if w.is_finished() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        sysproxy::disable();
        if self.blocked && !self.core.alive() {
            self.swap_core(self.core.elevated);
        }
        self.core.shutdown();
        self.tray.close();
    }

    pub fn serial(&self, job: impl FnOnce() + Send + 'static) {
        if let Some(j) = &self.jobs {
            let _ = j.send(Box::new(job));
        }
    }

    pub fn mark(&mut self, bits: u32) {
        self.dirty |= bits;
    }

    pub fn flush(&mut self) {
        let bits = std::mem::take(&mut self.dirty);
        if bits == 0 {
            return;
        }
        if self.online && bits & (CONN | SETTINGS | SUBS) != 0 {
            self.watch_lists();
        }
        if bits & (CONN | SETTINGS | SERVERS) != 0 {
            self.tray.update(self.tray_state());
        }
        crate::view::sync(self, bits);
    }

    pub fn current(&self) -> Option<&Sub> {
        self.settings.sub.as_ref().and_then(|id| self.sub(id)).or_else(|| self.subs.first())
    }

    pub fn sub(&self, id: &str) -> Option<&Sub> {
        self.subs.iter().find(|s| s.id == id)
    }

    pub fn current_id(&self) -> String {
        self.current().map(|s| s.id.clone()).unwrap_or_default()
    }

    pub fn is_current(&self, id: &str) -> bool {
        self.current().is_some_and(|s| s.id == id)
    }

    pub fn current_body(&self) -> Option<String> {
        store::body(&self.current()?.id)
    }

    pub fn peeked(&self) -> bool {
        !self.entry_pick && !self.is_current(&self.peek) && self.sub(&self.peek).is_some()
    }

    pub fn listed(&self) -> String {
        match self.entry_pick {
            true => self.entry_sub.clone(),
            _ if self.peeked() => self.peek.clone(),
            _ => self.current_id(),
        }
    }

    pub fn servers_in(&self, id: &str) -> &[Server] {
        if self.is_current(id) {
            &self.servers
        } else if self.entry_pick {
            &self.entry_servers
        } else {
            self.every.get(id).map_or(&[], Vec::as_slice)
        }
    }

    pub fn sub_name(&self, id: &str) -> String {
        self.sub(id).map(Sub::name).unwrap_or_default()
    }

    pub fn profile(&self) -> String {
        self.settings.profile.clone().unwrap_or_default()
    }

    pub fn status(&self) -> i32 {
        if self.blocked && self.phase != Phase::Wait { 3 } else { self.phase as i32 }
    }

    pub fn status_title(&self) -> String {
        if self.blocked && self.phase != Phase::Wait {
            return t("Интернет заблокирован", "Internet blocked");
        }
        match self.phase {
            Phase::On if self.server_down => t("Сервер не отвечает", "Server not responding"),
            Phase::On => t("Подключено", "Connected"),
            Phase::Wait if self.auto_run.is_some() => t("Подбор сервера…", "Picking a server…"),
            Phase::Wait => t("Подключение…", "Connecting…"),
            Phase::Fail => t("Ошибка подключения", "Connection error"),
            Phase::Off if self.pause.on => crate::pause::title(),
            Phase::Off => t("Не подключено", "Not connected"),
        }
    }

    pub fn expiry_alert(&self) -> String {
        let Some(s) = self.current().filter(|s| s.expire > 0) else { return String::new() };
        let left = s.expire - now_s();
        if left < 0 {
            t("Подписка закончилась", "Subscription expired")
        } else if left / 86400 > 3 {
            String::new()
        } else {
            t("Подписка закончится ", "Subscription expires ") + &fmt::until(s.expire)
        }
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.notice = text.into();
        self.mark(NOTICE);
        if self.notice.is_empty() {
            self.notice_timer.stop();
        } else {
            self.notice_timer.once(6000, |app| app.say(""));
        }
    }

    pub fn set_nav(&mut self, nav: &str) {
        self.ui.arranging = false;
        if std::mem::take(&mut self.entry_pick) {
            self.mark(ENTRY);
        }
        if self.nav != nav {
            self.nav = nav.into();
            self.ui.leave();
            self.mark(NAV);
        }
    }

    pub fn set_settings_page(&mut self, page: &str) {
        self.settings_page = page.into();
        self.mark(NAV);
    }

    pub fn set_adding(&mut self, on: bool) {
        self.adding = on;
        self.intro_link.clear();
        self.mark(NAV);
    }

    pub fn set_tun_capable(&mut self, on: bool) {
        self.tun_capable = on;
        self.mark(SETTINGS);
        if on && std::mem::take(&mut self.connect_granted) && self.phase != Phase::On {
            rt::later(0, App::connect);
        }
    }

    pub fn proxy(&self) -> Option<i64> {
        self.proxy_port.filter(|_| self.phase == Phase::On)
    }

    pub fn set_phase(&mut self, p: Phase) {
        if p == Phase::Wait && matches!(self.phase, Phase::Off | Phase::Fail) {
            self.pause.fresh();
        }
        self.phase = p;
        if p != Phase::Wait {
            self.start_guard.stop();
        }
        if p != Phase::On {
            self.server_down = false;
        }
        self.mark(CONN);
    }

    pub fn guard_start(&self) {
        self.start_guard.once(START_GUARD, |app| {
            if (app.phase != Phase::Wait && !app.moving) || app.stopping {
                return;
            }
            app.swap_core(app.core.elevated);
            app.reconnect_after_ready = false;
            app.resume_after_stop = false;
            app.on_error(&object(json!({
                "message": t("Не удалось подключиться: служба VPN не ответила", "Couldn't connect: the VPN service didn't respond"),
            })));
        });
    }

    pub fn swap_core(&mut self, elevated: bool) {
        let left = self.core.drain();
        let after = self.core.close(self.blocked || matches!(self.phase, Phase::On | Phase::Wait));
        self.core = Core::new(self.settings.debug_log, elevated, Some(after));
        self.fail_replies(left, stopped_text());
    }

    fn fail_replies(&mut self, replies: Vec<crate::corelink::Reply>, why: String) {
        for reply in replies {
            let e = object(json!({"error": why}));
            rt::later(0, move |app| reply(app, e));
        }
    }

    fn want_elevated(&mut self) -> bool {
        if !cfg!(windows) || self.settings.conn_mode != "tun" {
            return false;
        }
        if !self.win_tun {
            self.win_tun = platform::check_win_tun();
        }
        self.win_tun
    }

    pub fn restart_core(&mut self) {
        let elevated = self.want_elevated();
        self.restart_core_as(elevated);
    }

    pub fn restart_core_as(&mut self, elevated: bool) {
        if self.phase == Phase::On || self.phase == Phase::Wait || self.blocked {
            self.disconnect();
        }
        self.swap_core(elevated);
        self.stopping = false;
        self.resume_after_stop = false;
    }

    pub fn change_settings(&mut self, next: Settings) {
        let was = std::mem::replace(&mut self.settings, next);
        let now = &self.settings;
        let differs = |f: fn(&Settings) -> Value| f(&was) != f(now);
        let auto = differs(|s| json!([s.auto_select, s.auto_interval, s.auto_whitelist, s.reserve_only_on_whitelists]));
        let health = differs(|s| json!([s.health_check, s.health_sec, s.auto_select]));
        let theme = differs(|s| json!([s.theme, s.wallpaper_colors, s.seed_color]));
        if auto {
            self.cancel_auto_pick();
            self.auto_schedule();
        }
        if health && self.phase == Phase::On {
            self.start_health();
        }
        store::save(&self.subs, &self.settings);
        self.mark(SETTINGS | if theme { THEME } else { 0 });
        crate::view::restyle(self);
    }

    pub fn start_health(&mut self) {
        self.health.stop();
        if self.settings.health_check || self.settings.auto_select {
            let ms = self.settings.health_sec.clamp(model::HEALTH_STEPS[0], 3600) as u64 * 1000;
            self.health.every(ms, |app| app.check_health(true));
        }
    }

    pub fn apply(&mut self, next: Settings, reconnect: bool) {
        if reconnect {
            self.cancel_auto_pick();
        }
        let mode_changed = next.conn_mode != self.settings.conn_mode;
        self.change_settings(next);
        if cfg!(windows) && mode_changed {
            let resume = reconnect && matches!(self.phase, Phase::On | Phase::Wait);
            self.restart_core();
            if resume {
                self.reconnect_after_ready = true;
                self.set_phase(Phase::Wait);
                self.guard_start();
            }
            return;
        }
        if reconnect && self.phase == Phase::On {
            self.connect_selected();
        }
    }

    pub fn core_line(&mut self, id: u64, e: Obj) {
        if id != self.core.id() {
            return;
        }
        if let Some(reply) = self.core.reply_for(&e) {
            reply(self, e);
            return;
        }
        if str_of(&e, "ev") == "exited" {
            let left = self.core.drain();
            self.fail_replies(left, stopped_text());
        }
        self.on_event(&e);
    }

    pub fn core_overdue(&mut self, id: u64) {
        if id == self.core.id() {
            let late = self.core.overdue();
            self.fail_replies(late, t("Служба VPN не ответила за 60 секунд", "The VPN service didn't respond within 60 seconds"));
        }
    }

    fn on_event(&mut self, e: &Obj) {
        match str_of(e, "ev").as_str() {
            "ready" => self.on_ready(e),
            "caps" => self.set_tun_capable(bool_of(e, "tun", false)),
            "network" => self.set_online(bool_of(e, "online", false)),
            "failing" => self.on_failing(),
            "recovered" => {
                self.flaps.back();
                self.set_server_down(false);
            }
            "retrying" => self.on_retrying(e),
            "started" => self.on_started(e),
            "lists" => self.lists_arrived(),
            "stopped" => self.on_stopped(),
            "error" => self.on_error(e),
            "stats" => {
                self.upload = long_of(e, "up");
                self.download = long_of(e, "down");
                self.mark(STATS);
            }
            "ping" | "pingDone" if !self.pinging || long_of(e, "generation") != self.ping_generation => {}
            "ping" => self.on_ping(e),
            "pingDone" => {
                self.ping_flush.stop();
                self.pinging = false;
                self.waiting.clear();
                self.mark(PINGS);
                if let Some(sub) = self.ping_sub.clone().filter(|_| self.settings.exit_flags) {
                    self.ask_countries(&sub);
                }
            }
            "speed" | "speedServer" | "speedDone" => self.on_speed(e),
            "probe" => match e.get("ms").and_then(num) {
                Some(ms) => self.say(t("Пинг: %1 мс", "Ping: %1 ms").replace("%1", &ms.to_string())),
                None => self.say(str_of(e, "error")),
            },
            "paired" => {
                let expired = bool_of(e, "expired", false);
                if !expired {
                    self.on_paired(e);
                }
                self.dialogs_paired(expired);
            }
            "exited" => self.on_exited(),
            _ => {}
        }
    }

    fn on_ready(&mut self, e: &Obj) {
        self.online = true;
        self.mark(CONN);
        let caps = bool_of(e, "tunCapable", false);
        self.set_tun_capable(caps);
        if caps && !cfg!(windows) {
            rt::spawn(platform::firewall_ready, App::set_tun_capable);
        }
        self.core_version = str_of(e, "version");
        self.core.send_quiet(json!({"cmd": "stats", "on": self.stats_on}));
        if self.settings.has_lists() {
            self.update_geo();
        }
        self.core.request(json!({"cmd": "caps"}), |app, r| {
            app.hwid_default = str_of(&r, "hwid");
            app.mark(SETTINGS);
        });
        self.core.request(json!({"cmd": "smartRules"}), |app, r| {
            app.smart_rules = r.get("rules").and_then(Value::as_object).cloned().unwrap_or_default();
            app.mark(SETTINGS);
        });
        if std::mem::take(&mut self.reload) {
            self.load_servers(None);
        }
        if std::mem::take(&mut self.reconnect_after_ready) {
            self.phase = Phase::Off;
            self.connect();
        }
        if bool_of(e, "blocked", false) && !self.stopping && !matches!(self.phase, Phase::Wait | Phase::On) {
            self.blocked = true;
            self.set_phase(Phase::Fail);
        }
    }

    fn on_ping(&mut self, e: &Obj) {
        let name = str_of(e, "name");
        let p = Ping { ms: e.get("ms").and_then(num), error: str_of(e, "error").trim().to_string() };
        self.waiting.retain(|w| *w != name);
        match self.ping_sub.clone().filter(|s| self.settings.sub.as_ref() != Some(s)) {
            Some(other) => self.pings_by_sub.entry(other).or_default().insert(name, p),
            None => self.pings.insert(name, p),
        };
        if !self.ping_flush.active() {
            self.ping_flush.once(50, |app| app.mark(PINGS));
        }
    }

    fn on_exited(&mut self) {
        let reconnect = matches!(self.phase, Phase::On | Phase::Wait);
        self.cancel_auto_pick();
        self.health.stop();
        self.epoch += 1;
        self.pinging = false;
        self.waiting.clear();
        self.mark(PINGS);
        if self.revoking {
            self.proxy_off();
            self.swap_core(false);
            self.on_stopped();
            return;
        }
        let hold = self.holds_proxy();
        if !hold {
            self.proxy_off();
        }
        let now = now_ms();
        self.respawns.retain(|at| now - at <= 60_000);
        if self.respawns.len() < 3 {
            self.respawns.push(now);
            self.reconnect_after_ready = reconnect;
            self.stopping = false;
            self.resume_after_stop = false;
            self.restart_after_stop = false;
            self.swap_core(self.core.elevated);
            self.say(t("Служба VPN перезапущена", "VPN service restarted"));
            if reconnect {
                self.set_phase(Phase::Wait);
            }
            return;
        }
        self.failure = stopped_text();
        self.blocked = hold || self.settings.kill_switch && self.settings.conn_mode == "tun" && (reconnect || self.blocked);
        self.set_phase(Phase::Fail);
        if reconnect {
            rt::later(RETRY_MS, |app| {
                if app.phase == Phase::Fail && !app.core.alive() {
                    app.connect();
                }
            });
        }
    }

    fn on_started(&mut self, e: &Obj) {
        if self.stopping {
            return;
        }
        let switched = self.phase == Phase::On;
        self.moving = false;
        if self.auto_run.as_ref().is_some_and(|r| r.retry) {
            self.phase = Phase::On;
            self.cancel_auto_pick();
        }
        self.failure.clear();
        self.blocked = false;
        self.offline = false;
        self.server_down = false;
        self.connected = self.pending.clone();
        self.connected_server = self.pending_server.clone();
        if !switched || self.since == 0 {
            self.since = now_ms();
        }
        self.epoch += 1;
        self.active_options = self.pending_options.clone();
        self.checking_health = false;
        self.start_health();
        self.set_phase(Phase::On);
        self.auto_schedule();
        let port = (str_of(e, "mode") == "proxy").then(|| long_of(e, "port"));
        self.proxy_port = port;
        self.set_local_busy(e.get("proxy") == Some(&json!(false)));
        self.lookup_exit(port, 0);
        match port.filter(|_| self.settings.system_proxy && sysproxy::available()) {
            Some(port) => self.proxy_on(port),
            None => self.proxy_off(),
        }
    }

    fn on_stopped(&mut self) {
        self.cancel_auto_pick();
        let restart = std::mem::take(&mut self.restart_after_stop);
        self.epoch += 1;
        self.health.stop();
        self.stopping = false;
        self.blocked = false;
        self.clear_connection();
        self.proxy_off();
        self.set_phase(Phase::Off);
        let resume = std::mem::take(&mut self.resume_after_stop);
        if restart {
            self.restart_core();
        }
        if resume {
            self.connect();
        }
    }

    fn set_local_busy(&mut self, busy: bool) {
        if std::mem::replace(&mut self.local_busy, busy) != busy {
            self.mark(SETTINGS);
        }
    }

    pub fn clear_connection(&mut self) {
        self.set_local_busy(false);
        self.flaps.back();
        self.failing_again.stop();
        self.connected = None;
        self.connected_server = Picked::default();
        self.since = 0;
        self.exit_ip.clear();
        self.exit_flag.clear();
        self.mark(CONN);
    }

    pub fn on_error(&mut self, e: &Obj) {
        let message = str_of(e, "message");
        if bool_of(e, "elevatedFailed", false) {
            self.set_tun_capable(false);
            self.say(message);
            self.win_tun = false;
            if matches!(self.phase, Phase::Wait | Phase::On) {
                self.reconnect_after_ready = true;
                self.set_phase(Phase::Wait);
            }
            self.swap_core(false);
            return;
        }
        if self.stopping {
            return;
        }
        self.moving = false;
        let hold = self.holds_proxy();
        self.blocked = bool_of(e, "blocked", false) || hold;
        if bool_of(e, "kept", false) {
            if let Some((sub, profile)) = self.connected.clone() {
                self.change_settings(Settings { sub: Some(sub), profile: Some(profile), ..self.settings.clone() });
                self.load_servers(None);
            }
            self.say(message);
            self.set_phase(Phase::On);
            self.auto_schedule();
            return;
        }
        self.health.stop();
        self.epoch += 1;
        self.cancel_auto_pick();
        self.failure = message.clone();
        self.clear_connection();
        if !hold {
            self.proxy_off();
        }
        self.set_phase(Phase::Fail);
        self.alert("ryNet", &message);
        self.renew();
    }

    pub fn alert(&self, title: &str, text: &str) {
        if self.settings.notifications && !self.focused {
            platform::notify(title, text);
        }
    }

    pub fn parse_servers(&self, reply: &Obj, sub: &str) -> Vec<Server> {
        let mut out: Vec<Server> = array(reply.get("profiles")).iter().filter_map(Value::as_object).map(Server::from).collect();
        if self.settings.exit_flags {
            let known = countries_of(&store::read_json(&countries_file()), sub, &endpoints_of(&out));
            flag_by_country(&mut out, &known);
        }
        if self.settings.split_subs.iter().any(|s| s == sub) {
            out = model::split_balancers(out);
        }
        if self.settings.dedupe_subs.iter().any(|s| s == sub) { model::dedupe(out) } else { out }
    }

    pub fn describe(&mut self, body: &str, then: impl FnOnce(&mut App, Obj) + 'static) {
        self.core.request(json!({"cmd": "describe", "text": body}), then);
    }

    fn ask_countries(&mut self, sub: &str) {
        let Some(body) = store::body(sub) else { return };
        let Ok(mut opts) = self.options() else { return };
        opts.remove("servers");
        let sub = sub.to_string();
        self.describe(&body.clone(), move |app, d| {
            let list: Vec<Server> = array(d.get("profiles")).iter().filter_map(Value::as_object).map(Server::from).collect();
            let endpoints = endpoints_of(&list);
            let known = countries_of(&store::read_json(&countries_file()), &sub, &endpoints);
            let names: Vec<String> = app
                .pings_of(&sub)
                .iter()
                .filter(|(n, p)| p.ms.is_some() && !known.contains_key(*n) && endpoints.contains_key(*n))
                .map(|(n, _)| n.clone())
                .collect();
            if names.is_empty() {
                return;
            }
            let cmd = json!({
                "cmd": "countries", "text": body, "names": names, "parallel": app.settings.ping_parallel,
                "timeoutMs": app.settings.ping_timeout * 1000, "tune": opts,
            });
            app.core.request(cmd, move |app, r| {
                let found = r.get("countries").and_then(Value::as_object).into_iter().flatten();
                let found = found.map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_uppercase())).collect();
                app.put_countries(&sub, &found, &endpoints);
            });
        });
    }

    pub fn pings_of(&self, sub: &str) -> &Pings {
        static NONE: std::sync::OnceLock<Pings> = std::sync::OnceLock::new();
        if self.settings.sub.as_deref() == Some(sub) {
            return &self.pings;
        }
        self.pings_by_sub.get(sub).unwrap_or_else(|| NONE.get_or_init(Pings::new))
    }

    pub fn put_countries(&mut self, sub: &str, found: &HashMap<String, String>, endpoints: &HashMap<String, String>) {
        if !self.settings.exit_flags {
            return;
        }
        let mut all = store::read_json(&countries_file());
        let mut o = all.get(sub).and_then(Value::as_object).cloned().unwrap_or_default();
        let now = now_ms();
        let mut stored = HashMap::new();
        for (name, country) in found {
            if let Some(ep) = endpoints.get(name) {
                o.insert(name.clone(), json!({"c": country, "e": ep, "at": now}));
                stored.insert(name.clone(), country.clone());
            }
        }
        if stored.is_empty() {
            return;
        }
        o.retain(|_, v| (0..COUNTRY_TTL).contains(&(now - v.as_object().map_or(0, |v| long_of(v, "at")))));
        all.insert(sub.into(), Value::Object(o));
        store::write_json(&countries_file(), &all);
        if self.is_current(sub) {
            flag_by_country(&mut self.servers, &stored);
            self.mark(SERVERS);
        }
    }

    pub fn set_stats(&mut self, on: bool) {
        if on != self.stats_on {
            self.stats_on = on;
            self.core.send_quiet(json!({"cmd": "stats", "on": on}));
        }
    }

    pub fn busy(&self) -> bool {
        self.fetching > 0
    }

    pub fn tray_event(&mut self, e: rv_tray::Event) {
        use rv_tray::Event::*;
        match e {
            Ready(ok) => {
                self.tray.available = ok;
                self.mark(SETTINGS);
            }
            Open => self.show_window(),
            Peek(x, y) => crate::mini::peek(self, x, y),
            Toggle => self.toggle(),
            Quit => crate::quit(),
            Link(url) => self.open_link(&url),
            File(path) => self.show_link(crate::subs::Link::Plugin(path)),
            Server(id) => {
                if by_remarks(&self.servers, &id).is_some() {
                    self.select_server(&id);
                    if !matches!(self.phase, Phase::On | Phase::Wait) {
                        self.connect();
                    }
                }
            }
        }
    }

    fn tray_state(&self) -> rv_tray::State {
        let current = self.profile();
        let label = |flag: &str, name: &str| format!("{flag} {name}").trim().to_string();
        let live = &self.connected_server;
        let used = if live.remarks.is_empty() { &current } else { &live.remarks };
        let server = by_remarks(&self.servers, used).map_or_else(|| label(&live.flag, &live.name), |s| label(&s.flag, &s.name));
        rv_tray::State {
            on: self.phase == Phase::On && !self.blocked,
            busy: self.phase == Phase::Wait,
            blocked: self.blocked && self.phase != Phase::Wait,
            title: self.status_title(),
            server,
            servers: self.servers.iter().filter(|s| s.usable()).map(|s| (s.remarks.clone(), label(&s.flag, &s.name))).collect(),
            current,
        }
    }

    pub fn show_window(&mut self) {
        crate::view::show(self);
    }
}

fn stopped_text() -> String {
    t("Служба VPN остановилась", "VPN service stopped")
}

pub fn countries_file() -> PathBuf {
    store::path("countries.json")
}

pub fn update_file() -> PathBuf {
    store::path("update.json")
}

pub fn endpoints_of(list: &[Server]) -> HashMap<String, String> {
    list.iter().flat_map(|p| std::iter::once(p).chain(&p.members)).map(|p| (p.remarks.clone(), p.server.clone())).collect()
}

fn countries_of(all: &Obj, sub: &str, endpoints: &HashMap<String, String>) -> HashMap<String, String> {
    let now = now_ms();
    let entries = all.get(sub).and_then(Value::as_object).into_iter().flatten();
    entries
        .filter_map(|(name, e)| {
            let e = e.as_object()?;
            let c = str_of(e, "c");
            let good = (0..COUNTRY_TTL).contains(&(now - long_of(e, "at"))) && c.len() == 2 && endpoints.get(name) == Some(&str_of(e, "e"));
            good.then(|| (name.clone(), c))
        })
        .collect()
}

fn flag_by_country(list: &mut [Server], known: &HashMap<String, String>) {
    for p in list {
        if let Some(c) = known.get(&p.remarks) {
            p.flag = fmt::flag_of(c);
        }
        flag_by_country(&mut p.members, known);
    }
}
