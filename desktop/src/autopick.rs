use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;

use serde_json::{Value, json};

use crate::app::{AUTO, App, PINGS, Phase, SUBS};
use crate::auto::{self, Entry, Learned, Net, Probe};
use crate::connect::NET_MS;
use crate::fmt;
use crate::model::{Ping, Server, Settings};
use crate::re;
use crate::rules::Target;
use crate::util::*;
use crate::{net, rt, store};

const CARRY_URL: &str = "https://www.google.com/#body=32768&within=3000";
const PROBE_MS: u64 = 3500;
const RACE_MS: u64 = 700;
const WHITELIST_MS: i64 = 5 * 60_000;
const DEEP_MS: i64 = 60 * 60_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Candidate {
    pub sub: String,
    pub profile: String,
    pub name: String,
    pub flag: String,
    pub sub_title: String,
    pub ms: i64,
    pub score: i64,
    pub whitelist: bool,
    pub learned: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AutoInfo {
    pub at: i64,
    pub mode: String,
    pub network: String,
    pub probes: Vec<(String, i64, bool)>,
    pub candidates: Vec<Candidate>,
    pub total: i64,
    pub running: bool,
    pub next: i64,
    pub chosen: Option<Target>,
}

fn auto_file() -> std::path::PathBuf {
    store::path("auto-state.json")
}

fn learned_file() -> std::path::PathBuf {
    store::path("auto-learned.json")
}

fn load_learned() -> Learned {
    let o = store::read_json(&learned_file());
    Learned { yes: strings(o.get("yes")), no: strings(o.get("no")) }
}

impl AutoInfo {
    pub fn load() -> AutoInfo {
        let o = store::read_json(&auto_file());
        let probe = |p: &Obj| (str_of(p, "host"), int_of(p, "ms", -1), bool_of(p, "home", false));
        let candidate = |c: &Obj| Candidate {
            sub: str_of(c, "sub"),
            profile: str_of(c, "profile"),
            name: str_of(c, "name"),
            flag: str_of(c, "flag"),
            sub_title: str_of(c, "subTitle"),
            ms: int_of(c, "ms", -1),
            score: int_of(c, "score", 0),
            whitelist: bool_of(c, "whitelist", false),
            learned: bool_of(c, "learned", false),
        };
        AutoInfo {
            at: long_of(&o, "at"),
            mode: str_of(&o, "mode"),
            network: str_of(&o, "network"),
            probes: array(o.get("probes")).iter().filter_map(Value::as_object).map(probe).collect(),
            candidates: array(o.get("candidates")).iter().filter_map(Value::as_object).map(candidate).collect(),
            total: int_of(&o, "total", 0),
            chosen: o.get("chosen").and_then(Value::as_object).map(|c| (str_of(c, "sub"), str_of(c, "profile"))),
            ..Default::default()
        }
    }

    fn save(&self) {
        let probes: Vec<Value> = self.probes.iter().map(|(host, ms, home)| json!({"host": host, "ms": ms, "home": home})).collect();
        let candidate = |c: &Candidate| {
            json!({
                "sub": c.sub, "profile": c.profile, "name": c.name, "flag": c.flag, "subTitle": c.sub_title, "ms": c.ms, "score": c.score,
                "whitelist": c.whitelist, "learned": c.learned,
            })
        };
        let mut o = object(json!({
            "at": self.at, "mode": self.mode, "network": self.network, "probes": probes, "total": self.total, "running": false, "next": 0,
            "candidates": self.candidates.iter().map(candidate).collect::<Vec<_>>(),
        }));
        if let Some((sub, profile)) = &self.chosen {
            o.insert("chosen".into(), json!({"sub": sub, "profile": profile}));
        }
        store::write_json(&auto_file(), &o);
    }
}

type Got = HashMap<usize, Obj>;
type Ended = Box<dyn FnOnce(&mut App, u64, Got)>;

struct Batch {
    queue: Vec<usize>,
    url: String,
    race: bool,
    raced: bool,
    next: usize,
    active: usize,
    got: Got,
    done: Ended,
}

pub struct Run {
    id: u64,
    initial: bool,
    failed: bool,
    pub retry: bool,
    light: bool,
    look: bool,
    current: Option<Target>,
    bodies: HashMap<String, String>,
    tune: Obj,
    ping_url: String,
    timeout: i64,
    describing: usize,
    learned: Learned,
    by_sub: HashMap<String, VecDeque<Entry>>,
    all: Vec<Entry>,
    errors: HashMap<usize, String>,
    probes: Vec<Probe>,
    waiting: usize,
    mode: Net,
    network: String,
    small: bool,
    carry_left: Vec<usize>,
    wanted: Vec<String>,
    batches: HashMap<u64, Batch>,
}

impl Run {
    fn prefers(&self, e: &Entry) -> bool {
        self.wanted.iter().any(|w| w == auto::transport(&e.server))
    }

    fn order(&self, which: &[usize], whitelist: bool) -> Vec<usize> {
        let by = if whitelist { auto::whitelist_order } else { auto::order };
        by(&self.all, which, self.current.as_ref(), &|e: &Entry| self.prefers(e))
    }

    fn is_current(&self, i: usize) -> bool {
        self.all[i].is(self.current.as_ref())
    }
}

fn too_slow(r: &Obj) -> bool {
    let e = str_of(r, "error");
    e.starts_with("Слишком медленно") || e.starts_with("Too slow")
}

fn first(l: Vec<usize>, n: usize) -> Vec<usize> {
    l.into_iter().take(n).collect()
}

impl App {
    fn auto_delay(&self) -> i64 {
        let full = self.settings.auto_interval.max(0) * 60_000;
        if self.auto_info.mode == "whitelist" && self.settings.auto_whitelist == "auto" {
            return if full > 0 { full.min(WHITELIST_MS) } else { WHITELIST_MS };
        }
        full
    }

    pub fn auto_schedule(&mut self) {
        self.auto.stop();
        let delay = if self.settings.auto_select && self.phase == Phase::On { self.auto_delay() } else { 0 };
        if delay > 0 {
            self.auto.once(delay as u64, App::auto_tick);
        }
        self.auto_info.next = if delay > 0 { now_ms() + delay } else { 0 };
        self.mark(AUTO);
    }

    fn run(&mut self, id: u64) -> Option<&mut Run> {
        self.auto_run.as_mut().filter(|r| r.id == id)
    }

    fn new_run(&mut self) -> Run {
        self.auto_seq += 1;
        Run {
            id: self.auto_seq,
            initial: false,
            failed: false,
            retry: false,
            light: false,
            look: false,
            current: None,
            bodies: HashMap::new(),
            tune: Obj::new(),
            ping_url: self.settings.ping_url.clone(),
            timeout: self.settings.ping_timeout.clamp(3, 8),
            describing: 0,
            learned: Learned::default(),
            by_sub: HashMap::new(),
            all: Vec::new(),
            errors: HashMap::new(),
            probes: Vec::new(),
            waiting: 0,
            mode: Net::Free,
            network: String::new(),
            small: false,
            carry_left: Vec::new(),
            wanted: self.settings.auto_transports.clone(),
            batches: HashMap::new(),
        }
    }

    pub fn auto_tick(&mut self) {
        if !self.settings.auto_select || self.auto_run.is_some() || self.stopping || self.phase != Phase::On {
            return;
        }
        let every = self.settings.auto_interval * 60_000;
        let due = every > 0 && now_ms() - self.auto_full_at >= every;
        if self.auto_info.mode != "whitelist" || self.settings.auto_whitelist != "auto" || due {
            self.auto_pick(false, false, true, false);
            return;
        }
        let run = self.new_run();
        let id = run.id;
        self.auto_run = Some(run);
        let free = auto::hosts(&self.settings.auto_free);
        self.auto_direct(id, Vec::new(), free, false, |app, _, probes| {
            app.auto_run = None;
            app.mark(AUTO);
            if probes.iter().any(|p| p.ms >= 0) { app.auto_pick(false, false, true, false) } else { app.auto_schedule() }
        });
    }

    pub fn auto_check(&mut self) {
        if self.auto_run.is_none() && !self.stopping && self.phase != Phase::Wait {
            let look = self.phase != Phase::On || !self.settings.auto_select;
            self.auto_pick(false, false, false, look);
        }
    }

    pub fn medium_changed(&mut self) {
        if self.settings.auto_select && self.phase == Phase::On {
            self.auto_net.once(NET_MS, App::auto_net_pick);
        }
        self.net_change.once(1500, App::network_changed);
    }

    pub fn auto_net_pick(&mut self) {
        self.auto_pick(false, false, false, false);
    }

    pub fn auto_pick(&mut self, initial: bool, failed: bool, periodic: bool, look: bool) {
        if initial && self.auto_run.as_ref().is_some_and(|r| r.look) {
            self.auto_run = None;
        }
        let allowed = self.settings.auto_select || look;
        if !allowed || self.auto_run.is_some() || self.stopping || (!initial && !look && self.phase != Phase::On) {
            return;
        }
        if initial && self.need_tun() {
            return;
        }
        let Some(mut tune) = self.tune() else { return };
        let mut run = self.new_run();
        tune.remove("subRouting");
        tune.remove("chain");
        tune.insert("pingTimeout".into(), json!(run.timeout));
        run.tune = tune;
        run.initial = initial;
        run.failed = failed;
        run.retry = initial && self.phase == Phase::Wait;
        run.look = look;
        run.light = periodic && now_ms() - self.auto_deep_at < DEEP_MS;
        run.current = self.connected.clone().or_else(|| self.settings.sub.clone().zip(self.settings.profile.clone()));
        for s in self.subs.iter().filter(|s| !self.settings.auto_skip_subs.contains(&s.id)) {
            if let Some(b) = store::body(&s.id) {
                run.bodies.insert(s.id.clone(), b);
            }
        }
        if run.bodies.is_empty() && !look {
            self.say(t("Добавьте подписку", "Add a subscription"));
            return;
        }
        run.learned = load_learned();
        run.network = net::current().1.name();
        run.small = self.settings.auto_save_data && net::metered();
        run.describing = run.bodies.len();
        let (id, retry, bodies) = (run.id, run.retry, run.bodies.clone());
        self.auto_run = Some(run);
        self.auto.stop();
        if initial {
            if !retry {
                self.pending_server = Default::default();
            }
            self.set_phase(Phase::Wait);
            rt::later(60_000, move |app| app.auto_done(id));
        }
        self.auto_info.running = true;
        self.mark(AUTO);
        if bodies.is_empty() {
            self.auto_start(id);
        }
        for (sub, body) in bodies {
            self.describe(&body, move |app, r| app.auto_described(id, sub, r));
        }
    }

    fn auto_described(&mut self, id: u64, sub: String, r: Obj) {
        let Some(run) = self.auto_run.as_ref().filter(|r| r.id == id) else { return };
        let s = &self.settings;
        let info = self.sub(&sub);
        let title = info.map(|s| s.name()).unwrap_or_default();
        let panel = info.and_then(|s| s.title.clone()).unwrap_or_default();
        let empty = Vec::new();
        let (pins, skip) = (s.pinned(Some(&sub)), s.auto_skip.get(&sub).unwrap_or(&empty));
        let pings = self.pings_of(&sub);
        let marks = s.auto_wl_marked();
        let chain = s.chain_entry();
        let mut list = VecDeque::new();
        for p in self.parse_servers(&r, &sub) {
            let group = !p.members.is_empty();
            let members = if group { p.members.clone() } else { vec![p.clone()] };
            for x in members {
                let covers = |l: &[String]| l.contains(&x.remarks) || (group && l.contains(&p.remarks));
                let entry = chain.as_ref().is_some_and(|(a, b)| *a == sub && *b == x.remarks);
                if !x.usable() || covers(skip) || entry {
                    continue;
                }
                let sig = auto::sig(&x);
                list.push_back(Entry {
                    sub: sub.clone(),
                    sub_title: title.clone(),
                    yes: run.learned.yes.contains(&sig),
                    no: run.learned.no.contains(&sig),
                    pinned: covers(pins),
                    prior: pings.get(&x.remarks).and_then(|p| p.ms).filter(|ms| *ms >= 0),
                    mark: marks.then(|| s.is_auto_wl(&sub, &x.remarks) || (group && s.is_auto_wl(&sub, &p.remarks))),
                    named: auto::named_for_whitelists(&x.remarks, &panel),
                    server: x,
                    ..Default::default()
                });
            }
        }
        let Some(run) = self.run(id) else { return };
        run.by_sub.insert(sub, list);
        run.describing -= 1;
        if run.describing == 0 {
            self.auto_start(id);
        }
    }

    fn auto_start(&mut self, id: u64) {
        let order: Vec<String> = self.subs.iter().map(|s| s.id.clone()).collect();
        let (whitelist, home, free) =
            (self.settings.auto_whitelist.clone(), auto::hosts(&self.settings.auto_home), auto::hosts(&self.settings.auto_free));
        let Some(run) = self.run(id) else { return };
        loop {
            let before = run.all.len();
            for sub in &order {
                if let Some(e) = run.by_sub.get_mut(sub).and_then(VecDeque::pop_front) {
                    run.all.push(e);
                }
            }
            if run.all.len() == before {
                break;
            }
        }
        run.by_sub.clear();
        if run.all.is_empty() {
            self.auto_done(id);
            return;
        }
        let every: Vec<usize> = (0..run.all.len()).filter(|i| whitelist == "always" || !run.all[*i].reserve()).collect();
        let ordinary: Vec<usize> = every.iter().copied().filter(|i| !run.all[*i].whitelist()).collect();
        let batch = match (run.small, run.initial, run.light) {
            (true, ..) => 5,
            (_, true, _) => 16,
            (.., true) => 8,
            _ => 32,
        };
        let mut lead = first(run.order(&ordinary, false), batch);
        for i in first(run.order(&every, true), if run.small || run.light { 3 } else { 8 }) {
            if !lead.contains(&i) {
                lead.push(i);
            }
        }
        run.waiting = 2;
        let initial = run.initial;
        if whitelist == "auto" {
            self.auto_direct(id, home, free, initial, |app, id, probes| {
                if let Some(run) = app.run(id) {
                    run.probes = probes;
                }
                app.auto_first(id);
            });
        } else {
            rt::later(0, move |app| app.auto_first(id));
        }
        self.auto_pings(id, lead, App::auto_first);
    }

    fn auto_direct(
        &mut self,
        id: u64,
        home: Vec<String>,
        free: Vec<String>,
        early: bool,
        done: impl FnOnce(&mut App, u64, Vec<Probe>) + 'static,
    ) {
        type Direct = (Vec<Probe>, HashSet<usize>, Option<Box<dyn FnOnce(&mut App, u64, Vec<Probe>)>>);
        let probe = |home: bool| move |host: String| Probe { host, ms: -1, home };
        let all: Vec<Probe> = home.into_iter().map(probe(true)).chain(free.into_iter().map(probe(false))).collect();
        let sites: Vec<String> = all.iter().map(|p| auto::direct_url(&p.host, p.home)).collect();
        let state: Rc<RefCell<Direct>> = Rc::new(RefCell::new((all, HashSet::new(), Some(Box::new(done)))));
        let finish = {
            let state = state.clone();
            move |app: &mut App, cut: bool| {
                if app.run(id).is_none() {
                    return;
                }
                let Some(done) = state.borrow_mut().2.take() else { return };
                let out = {
                    let s = state.borrow();
                    s.0.iter().enumerate().filter(|(k, _)| !cut || s.1.contains(k)).map(|(_, p)| p.clone()).collect()
                };
                done(app, id, out);
            }
        };
        let late = finish.clone();
        rt::later(if sites.is_empty() { 0 } else { PROBE_MS * 2 + 1000 }, move |app| late(app, false));
        for (k, url) in sites.into_iter().enumerate() {
            let (state, finish) = (state.clone(), finish.clone());
            self.core.request(json!({"cmd": "direct", "url": url, "timeoutMs": PROBE_MS * 2}), move |app, r| {
                let (enough, full) = {
                    let mut s = state.borrow_mut();
                    s.0[k].ms = r.get("ms").and_then(num).map_or(-1, |ms| ms.max(1));
                    s.1.insert(k);
                    (early && !s.0[k].home && s.0[k].ms >= 0, s.1.len() == s.0.len())
                };
                if enough || full {
                    finish(app, enough);
                }
            });
        }
    }

    fn auto_batch(&mut self, id: u64, which: Vec<usize>, url: &str, race: bool, done: impl FnOnce(&mut App, u64, Got) + 'static) {
        self.auto_seq += 1;
        let key = self.auto_seq;
        let Some(run) = self.run(id) else { return };
        let wait = if which.is_empty() { 0 } else { run.timeout as u64 * 4000 + 10_000 };
        let batch = Batch { queue: which, url: url.into(), race, raced: false, next: 0, active: 0, got: Got::new(), done: Box::new(done) };
        run.batches.insert(key, batch);
        rt::later(wait, move |app| app.auto_batch_end(id, key));
        self.auto_batch_send(id, key);
    }

    fn auto_batch_send(&mut self, id: u64, key: u64) {
        let parallel = self.settings.ping_parallel.clamp(1, 16) as usize;
        let mut out = Vec::new();
        {
            let s = &self.settings;
            let Some(run) = self.auto_run.as_mut().filter(|r| r.id == id) else { return };
            let Some(b) = run.batches.get_mut(&key) else { return };
            while b.active < parallel && b.next < b.queue.len() {
                let i = b.queue[b.next];
                b.next += 1;
                b.active += 1;
                let e = &run.all[i];
                let mut opts = run.tune.clone();
                opts.insert("pingUrl".into(), json!(b.url));
                opts.insert("dns".into(), json!(s.dns_for(Some(&e.sub), Some(&e.server.remarks))));
                out.push((i, json!({"cmd": "probe", "text": run.bodies.get(&e.sub), "profile": e.server.remarks, "options": opts})));
            }
        }
        for (i, cmd) in out {
            self.core.request(cmd, move |app, r| {
                let Some(b) = app.run(id).and_then(|run| run.batches.get_mut(&key)) else { return };
                b.active -= 1;
                if b.race && r.contains_key("ms") && !std::mem::replace(&mut b.raced, true) {
                    rt::later(RACE_MS, move |app| app.auto_batch_end(id, key));
                }
                b.got.insert(i, r);
                if b.got.len() == b.queue.len() { app.auto_batch_end(id, key) } else { app.auto_batch_send(id, key) }
            });
        }
    }

    fn auto_batch_end(&mut self, id: u64, key: u64) {
        if let Some(b) = self.run(id).and_then(|run| run.batches.remove(&key)) {
            (b.done)(self, id, b.got);
        }
    }

    fn auto_pings(&mut self, id: u64, which: Vec<usize>, then: impl FnOnce(&mut App, u64) + 'static) {
        let Some(run) = self.run(id) else { return };
        let (url, race) = (run.ping_url.clone(), run.initial);
        self.auto_batch(id, which, &url, race, move |app, id, got| {
            if let Some(run) = app.run(id) {
                for (i, r) in got {
                    let ms = r.get("ms").and_then(num);
                    run.all[i].samples.push(ms.map_or(-1, |ms| ms.max(1)));
                    if ms.is_none() {
                        run.errors.insert(i, str_of(&r, "error"));
                    }
                }
            }
            then(app, id);
        });
    }

    fn auto_first(&mut self, id: u64) {
        let whitelist = self.settings.auto_whitelist.clone();
        let free = auto::hosts(&self.settings.auto_free);
        let Some(run) = self.run(id) else { return };
        run.waiting = run.waiting.saturating_sub(1);
        if run.waiting > 0 {
            return;
        }
        run.mode = match whitelist.as_str() {
            "always" => Net::Whitelist,
            "never" => Net::Free,
            _ => auto::classify(&run.probes),
        };
        if run.mode != Net::Whitelist || whitelist != "auto" || run.initial {
            self.auto_widen(id);
            return;
        }
        self.auto_direct(id, Vec::new(), free, false, |app, id, again| {
            if let Some(run) = app.run(id).filter(|_| again.iter().any(|p| p.ms >= 0)) {
                run.probes.retain(|p| p.home);
                run.probes.extend(again);
                run.mode = Net::Free;
            }
            app.auto_widen(id);
        });
    }

    fn auto_widen(&mut self, id: u64) {
        let Some(run) = self.run(id) else { return };
        let kept: Vec<usize> = (0..run.all.len()).filter(|i| !auto::held_back(run.mode, run.all[*i].reserve())).collect();
        if kept.len() < run.all.len() {
            let errors = std::mem::take(&mut run.errors);
            run.errors = kept.iter().enumerate().filter_map(|(new, old)| Some((new, errors.get(old)?.clone()))).collect();
            run.all.retain(|e| !auto::held_back(run.mode, e.reserve()));
        }
        if run.all.iter().any(Entry::answered) {
            self.auto_known(id);
            return;
        }
        let rest: Vec<usize> = (0..run.all.len()).filter(|i| !run.all[*i].tried()).collect();
        let rest = first(run.order(&rest, run.mode != Net::Free), if run.small { 5 } else { 24 });
        self.auto_pings(id, rest, App::auto_known);
    }

    fn auto_known(&mut self, id: u64) {
        let Some(run) = self.run(id) else { return };
        let known = (0..run.all.len()).filter(|i| run.mode == Net::Whitelist && run.all[*i].whitelist() && !run.all[*i].tried());
        let known = known.take(8).collect();
        self.auto_pings(id, known, |app, id| app.auto_lead(id, 0));
    }

    fn auto_lead(&mut self, id: u64, round: u32) {
        let Some(run) = self.run(id) else { return };
        let mut lead: Vec<usize> = (0..run.all.len()).filter(|i| run.all[*i].answered()).collect();
        lead.sort_by_key(|i| (!run.prefers(&run.all[*i]), run.all[*i].samples[0]));
        lead.truncate(3);
        for i in 0..run.all.len() {
            if run.is_current(i) && run.all[i].answered() && !lead.contains(&i) {
                lead.push(i);
            }
        }
        if run.initial || lead.len() < 2 || round >= if run.light { 1 } else { 2 } {
            self.auto_carry(id, 0);
            return;
        }
        self.auto_pings(id, lead, move |app, id| app.auto_lead(id, round + 1));
    }

    fn auto_carry(&mut self, id: u64, round: u32) {
        let Some(run) = self.run(id) else { return };
        if run.mode != Net::Whitelist {
            self.auto_done(id);
            return;
        }
        if round == 0 {
            let best = |e: &Entry| e.samples.iter().copied().filter(|ms| *ms >= 0).min().unwrap_or(i64::MAX);
            let mut left: Vec<usize> = (0..run.all.len()).filter(|i| run.all[*i].answered()).collect();
            left.sort_by_key(|i| (!run.all[*i].whitelist(), !run.is_current(*i), best(&run.all[*i])));
            run.carry_left = left;
        }
        if round >= 3 || run.carry_left.is_empty() || run.all.iter().any(|e| e.carried) {
            self.auto_done(id);
            return;
        }
        let n = run.carry_left.len().min(if run.small { 3 } else { 6 });
        let chunk: Vec<usize> = run.carry_left.drain(..n).collect();
        fn mark(app: &mut App, id: u64, got: &Got) -> Vec<usize> {
            let Some(run) = app.run(id) else { return Vec::new() };
            let mut unknown = Vec::new();
            for (i, r) in got {
                if r.contains_key("ms") {
                    run.all[*i].carried = true;
                } else if too_slow(r) {
                    run.all[*i].squeezed = true;
                } else {
                    unknown.push(*i);
                }
            }
            unknown
        }
        self.auto_batch(id, chunk.clone(), CARRY_URL, false, move |app, id, got| {
            let mut again = mark(app, id, &got);
            again.extend(chunk.iter().filter(|i| !got.contains_key(i)));
            let url = format!("{}32768#body=32768&within=3000", auto::SPEED_DOWN);
            app.auto_batch(id, again, &url, false, move |app, id, got| {
                mark(app, id, &got);
                app.auto_carry(id, round + 1);
            });
        });
    }

    fn auto_done(&mut self, id: u64) {
        if self.run(id).is_none() {
            return;
        }
        let Some(mut run) = self.auto_run.take() else { return };
        self.mark(AUTO);
        let mut speeds: HashMap<String, i64> = HashMap::new();
        for h in speed_history() {
            speeds.entry(h.name).or_insert(((h.download / 1e6 / 5.0) as i64).clamp(0, 40));
        }
        let pick = auto::choose(&run.all, run.mode, &self.settings, run.current.as_ref(), run.failed, run.initial, &speeds);
        if run.mode == Net::Whitelist {
            let sigs = |f: fn(&Entry) -> bool| uniq(run.all.iter().filter(|e| e.tried() && f(e)).map(|e| auto::sig(&e.server)).collect());
            let l = auto::learn(&load_learned(), &sigs(|e| e.carried), &sigs(|e| !e.answered()), &sigs(|e| e.squeezed));
            store::write_json(&learned_file(), &object(json!({"yes": l.yes, "no": l.no})));
        }
        for (i, e) in run.all.iter().enumerate().filter(|(_, e)| e.tried()) {
            let ms = e.ms();
            let p = if ms >= 0 {
                Ping { ms: Some(ms), error: String::new() }
            } else {
                Ping { ms: None, error: run.errors.remove(&i).unwrap_or_else(|| t("Не проходит", "Fails")) }
            };
            let here = self.settings.sub.as_ref() == Some(&e.sub);
            let to = if here { &mut self.pings } else { self.pings_by_sub.entry(e.sub.clone()).or_default() };
            to.insert(e.server.remarks.clone(), p);
        }
        self.mark(PINGS);
        let score = |i: usize| pick.scores.get(&i).copied().unwrap_or(0);
        let mut shown: Vec<usize> = (0..run.all.len()).filter(|i| run.all[*i].tried()).collect();
        shown.sort_by_key(|i| (run.all[*i].ms() < 0, score(*i)));
        let candidate = |i: usize| {
            let e = &run.all[i];
            Candidate {
                sub: e.sub.clone(),
                profile: e.server.remarks.clone(),
                name: e.server.name.clone(),
                flag: e.server.flag.clone(),
                sub_title: e.sub_title.clone(),
                ms: e.ms(),
                score: score(i),
                whitelist: e.whitelist(),
                learned: e.yes,
            }
        };
        let info = AutoInfo {
            at: now_ms(),
            mode: run.mode.key().into(),
            network: run.network.clone(),
            probes: run.probes.iter().map(|p| (p.host.clone(), p.ms, p.home)).collect(),
            candidates: shown.into_iter().take(12).map(candidate).collect(),
            total: run.all.len() as i64,
            running: false,
            next: 0,
            chosen: pick.chosen.map(|i| run.all[i].target()),
        };
        let was = std::mem::replace(&mut self.auto_info, info);
        self.auto_info.save();
        if run.look {
            return;
        }
        if !run.initial {
            self.auto_full_at = now_ms();
            if !run.light {
                self.auto_deep_at = self.auto_full_at;
            }
        }
        let Some(chosen) = pick.chosen else {
            if !run.initial {
                if run.failed {
                    self.set_server_down(true);
                }
                self.auto_schedule();
            } else if self.settings.profile.is_none() {
                self.failure = t("Нет доступных серверов", "No reachable servers");
                self.set_phase(Phase::Fail);
            } else if !run.retry {
                self.phase = Phase::Off;
                self.connect_selected();
            }
            return;
        };
        let c = run.all[chosen].clone();
        if !run.initial && !run.failed && c.is(run.current.as_ref()) {
            self.auto_schedule();
            return;
        }
        if let Some(from) = run.current.as_ref().filter(|_| !run.initial && self.settings.auto_notify) {
            self.auto_notify(&was, from, &c, run.failed);
        }
        let (initial, auto_seq) = (run.initial, run.id);
        let mut hold = self.new_run();
        hold.retry = run.retry;
        hold.initial = initial;
        let hold_id = hold.id;
        debug_assert!(hold_id > auto_seq);
        self.auto_run = Some(hold);
        self.choose_target(&c.sub, &c.server.remarks, true);
        self.load_servers(Some(Box::new(move |app| {
            if app.run(hold_id).is_none() || !app.settings.auto_select {
                return;
            }
            app.auto_run = None;
            app.mark(AUTO);
            if initial {
                app.phase = Phase::Off;
            }
            app.connect_selected();
        })));
    }

    fn choose_target(&mut self, sub: &str, remarks: &str, auto: bool) {
        let mut next = self.settings.clone();
        if next.sub.as_deref() != Some(sub) {
            self.switch_sub(&mut next, Some(sub.into()));
        }
        next.profile = Some(remarks.into());
        next.auto_select = auto;
        self.change_settings(next);
        self.mark(SUBS);
    }

    fn auto_notify(&mut self, was: &AutoInfo, from: &Target, to: &Entry, failed: bool) {
        let old = self.auto_info.candidates.iter().find(|c| c.sub == from.0 && c.profile == from.1);
        let from_name = old.map_or(from.1.clone(), |c| c.name.clone());
        let from_ms = old.map_or(-1, |c| c.ms);
        let name = format!("{} {}", to.server.flag, to.server.name).trim().to_string();
        let ms = if to.ms() >= 0 { t(" (%1 мс)", " (%1 ms)").replace("%1", &to.ms().to_string()) } else { String::new() };
        let to = format!("{}{ms}", t("«%1»", "\"%1\"").replace("%1", &name));
        let from = t("«%1»", "\"%1\"").replace("%1", &from_name);
        let switched = t("Переключился на %1.", "Switched to %1.").replace("%1", &to);
        let mode = self.auto_info.mode.as_str();
        let (title, text) = if mode == "whitelist" && was.mode != "whitelist" {
            let why = t("Зарубежные сайты не открываются напрямую.", "Foreign sites don't open directly.");
            (t("Похоже, включили белые списки", "Looks like whitelists are on"), format!("{why} {switched}"))
        } else if mode == "free" && was.mode == "whitelist" {
            let why = t("Зарубежные сайты снова открываются.", "Foreign sites open again.");
            (t("Обычный интернет вернулся", "Open internet is back"), format!("{why} {switched}"))
        } else if failed {
            (t("%1 не отвечает", "%1 isn't responding").replace("%1", &from), switched)
        } else if from_ms >= 0 {
            let text = t("%1 против %2 мс у %3. Переключился.", "%1 vs %2 ms on %3. Switched.");
            let text = text.replace("%2", &from_ms.to_string()).replace("%3", &from).replace("%1", &to);
            (t("Нашёлся сервер быстрее", "Found a faster server"), text)
        } else {
            (t("Нашёлся сервер быстрее", "Found a faster server"), switched)
        };
        self.alert(&title, &text);
        self.say(title);
    }

    pub fn cancel_auto_pick(&mut self) {
        self.auto.stop();
        self.auto_net.stop();
        let choosing = self.auto_run.take().is_some();
        self.auto_info.running = false;
        self.mark(AUTO);
        if choosing && self.phase == Phase::Wait {
            self.set_phase(Phase::Off);
        }
    }

    pub fn auto_choose(&mut self, sub: &str, remarks: &str) {
        let same = self.settings.sub.as_deref() == Some(sub) && self.settings.profile.as_deref() == Some(remarks);
        let connecting = self.phase == Phase::Wait;
        if connecting && same && !self.settings.auto_select {
            return;
        }
        if connecting {
            self.disconnect();
        }
        let reconnect = connecting || matches!(self.phase, Phase::On | Phase::Fail) || self.blocked;
        self.choose_target(sub, remarks, false);
        self.load_servers(Some(Box::new(move |app| {
            if reconnect {
                app.connect();
            }
        })));
    }

    pub fn load_auto_servers(&mut self, done: impl FnOnce(&mut App, BTreeMap<String, Vec<Server>>, Vec<String>) + 'static) {
        type Load = (usize, BTreeMap<String, Vec<Server>>, Option<Box<dyn FnOnce(&mut App, BTreeMap<String, Vec<Server>>, Vec<String>)>>);
        let bodies: Vec<(String, String)> = self.subs.iter().filter_map(|s| Some((s.id.clone(), store::body(&s.id)?))).collect();
        let load: Rc<RefCell<Load>> = Rc::new(RefCell::new((bodies.len(), BTreeMap::new(), Some(Box::new(done)))));
        let finish = |app: &mut App, load: &Rc<RefCell<Load>>| {
            let (by_sub, done) = {
                let mut l = load.borrow_mut();
                (std::mem::take(&mut l.1), l.2.take())
            };
            let have: HashSet<&str> = by_sub.values().flatten().map(auto::transport).collect();
            let transports = auto::TRANSPORTS.iter().filter(|x| have.contains(*x)).map(|x| x.to_string()).collect();
            app.auto_servers = by_sub.iter().map(|(s, l)| (s.clone(), l.iter().map(|x| x.remarks.clone()).collect())).collect();
            let mut next = app.settings.clone();
            next.auto_skip.retain(|sub, l| {
                l.retain(|r| app.auto_servers.get(sub).is_some_and(|k| k.contains(r)));
                !l.is_empty()
            });
            if next.auto_skip != app.settings.auto_skip {
                app.change_settings(next);
            }
            if let Some(done) = done {
                done(app, by_sub, transports);
            }
        };
        if bodies.is_empty() {
            finish(self, &load);
            return;
        }
        for (sub, body) in bodies {
            let load = load.clone();
            self.describe(&body, move |app, r| {
                let all = app.parse_servers(&r, &sub);
                let each = all.into_iter().flat_map(|p| if p.members.is_empty() { vec![p] } else { p.members });
                let left = {
                    let mut l = load.borrow_mut();
                    l.1.insert(sub, each.filter(Server::usable).collect());
                    l.0 -= 1;
                    l.0
                };
                if left == 0 {
                    finish(app, &load);
                }
            });
        }
    }

    pub fn auto_passed(&self) -> Vec<String> {
        load_learned().yes
    }

    pub fn auto_mark_sub(&mut self, sub: &str, whitelist: bool, on: bool) {
        let mut next = self.settings.clone();
        let (subs, servers) = marks(&mut next, whitelist);
        subs.retain(|s| s != sub);
        if on {
            subs.push(sub.into());
        }
        servers.remove(sub);
        self.change_settings(next);
        self.mark(AUTO);
    }

    pub fn auto_mark_server(&mut self, sub: &str, remarks: &str, whitelist: bool, on: bool) {
        let known = self.auto_servers.get(sub).cloned().unwrap_or_default();
        let mut next = self.settings.clone();
        let (subs, servers) = marks(&mut next, whitelist);
        let mut now = servers.remove(sub).unwrap_or_default();
        if subs.iter().any(|s| s == sub) {
            subs.retain(|s| s != sub);
            now = known;
        }
        now.retain(|r| r != remarks);
        if on {
            now.push(remarks.into());
        }
        if !now.is_empty() {
            servers.insert(sub.into(), now);
        }
        self.change_settings(next);
        self.mark(AUTO);
    }
}

fn marks(s: &mut Settings, whitelist: bool) -> (&mut Vec<String>, &mut BTreeMap<String, Vec<String>>) {
    if whitelist { (&mut s.auto_wl_subs, &mut s.auto_wl) } else { (&mut s.auto_skip_subs, &mut s.auto_skip) }
}

pub fn auto_hosts(text: &str) -> Option<String> {
    let list = auto::hosts(text);
    let good = !list.is_empty() && list.iter().all(|h| re!(r"(?i)^(https?://)?[\w.-]+\.[a-z]{2,}(/\S*)?$").is_match(h));
    good.then(|| list.join(", "))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measured {
    pub at: i64,
    pub name: String,
    pub ping: f64,
    pub download: f64,
    pub upload: f64,
}

pub fn speed_file() -> std::path::PathBuf {
    store::path("speedtests.json")
}

pub fn speed_history() -> Vec<Measured> {
    let text = std::fs::read(speed_file()).unwrap_or_default();
    let all: Vec<Value> = serde_json::from_slice(&text).unwrap_or_default();
    let f = |o: &Obj, k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let one = |o: &Obj| Measured {
        at: long_of(o, "at"),
        name: str_of(o, "name"),
        ping: f(o, "ping"),
        download: f(o, "download"),
        upload: f(o, "upload"),
    };
    all.iter().filter_map(Value::as_object).map(one).collect()
}

pub fn save_speed_history(all: &[Measured]) {
    let one = |m: &Measured| json!({"at": m.at, "name": m.name, "ping": m.ping, "download": m.download, "upload": m.upload});
    let list: Value = all.iter().take(20).map(one).collect();
    store::write(&speed_file(), list.to_string().as_bytes());
}

pub fn checked_ago(info: &AutoInfo) -> String {
    if info.at > 0 { fmt::ago((now_ms() - info.at) / 1000) } else { String::new() }
}
