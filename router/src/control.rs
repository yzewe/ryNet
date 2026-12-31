use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use anyhow::{Context, Result};
use rv_core::{engine::Engine, ping::ProbeUrl};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tracing::{info, warn};

use crate::{
    fetch,
    plan::{self, DIRECT, Kind, REJECT, RouterConfig, Tables},
    router::Config,
};

pub type Choices = HashMap<String, Vec<String>>;

pub enum Cmd {
    Engine(Arc<Config>, Arc<Choices>),
    Choices(Arc<Choices>),
}

pub struct Loaded {
    pub cfg: RouterConfig,
    pub nodes: Vec<plan::Node>,
    pub members: HashMap<String, Vec<String>>,
    pub config: Arc<Config>,
    pub engine: Rc<Engine>,
    pub warnings: Vec<String>,
    pub rule_count: usize,
    pub at: SystemTime,
}

#[derive(Clone, Default)]
pub struct Health {
    pub delay: Option<Duration>,
    pub at: Option<Instant>,
    pub history: VecDeque<(u64, u32)>,
}

#[derive(Default)]
struct Retry {
    next: Option<Instant>,
    delay: Duration,
    error: Option<String>,
}

pub struct Controller {
    pub path: PathBuf,
    pub tun: String,
    pub loaded: RefCell<Rc<Loaded>>,
    pub health: RefCell<HashMap<(String, String), Health>>,
    pub selected: RefCell<HashMap<String, String>>,
    current: RefCell<HashMap<String, String>>,
    pub choices: RefCell<Arc<Choices>>,
    workers: RefCell<Vec<mpsc::UnboundedSender<Cmd>>>,
    due: RefCell<HashMap<String, Instant>>,
    retry: RefCell<HashMap<String, Retry>>,
    probing: RefCell<HashSet<(String, String)>>,
    dirty: Cell<bool>,
    reloading: Cell<bool>,
    gate: Rc<tokio::sync::Semaphore>,
    dials: mpsc::UnboundedSender<(String, bool)>,
    dial_rx: RefCell<Option<mpsc::UnboundedReceiver<(String, bool)>>>,
    pub connect_port: Cell<Option<u16>>,
    failures: RefCell<HashMap<String, (u32, Option<Instant>)>>,
    pub dial_counts: RefCell<HashMap<String, (u64, u64)>>,
    pub reloads: Cell<u64>,
    pub started: Instant,
}

const MAX_FAILED: u32 = 2;

fn unix() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn fetch_missing(cfg: &RouterConfig) {
    std::thread::scope(|s| {
        for sub in &cfg.subscriptions {
            if fetch::load(&cfg.cache, "subs", &sub.name).is_none() {
                s.spawn(move || match update_sub(cfg, sub) {
                    Ok(_) => {}
                    Err(e) => warn!(target: "rynet", "subscription {}: {e:#}", sub.name),
                });
            }
        }
    });
    for p in cfg.providers.iter().chain(&cfg.geoip).filter(|p| p.proxy.is_none()) {
        let kind = kind_of(cfg, p);
        if fetch::age(&cfg.cache, kind, &p.name).is_none() {
            match update_provider(&cfg.cache, kind, p, None) {
                Ok(_) => {}
                Err(e) => warn!(target: "rynet", "provider {}: {e:#}", p.name),
            }
        }
    }
}

fn kind_of(cfg: &RouterConfig, p: &plan::Provider) -> &'static str {
    if cfg.geoip.iter().any(|g| std::ptr::eq(g, p)) { "geoip" } else { "rules" }
}

pub fn update_sub(cfg: &RouterConfig, sub: &plan::Subscription) -> Result<bool> {
    let got = fetch::download(&sub.url, &sub.agent, &sub.headers, Duration::from_secs(30))?;
    let body = String::from_utf8(got.body).context("subscription is not UTF-8")?;
    let mut nodes = Vec::new();
    let mut w = Vec::new();
    plan::nodes_from(&sub.name, &body, sub.exclude.as_ref(), &mut nodes, &mut w);
    anyhow::ensure!(!nodes.is_empty(), "no usable servers in the answer{}", w.first().map(|w| format!(" ({w})")).unwrap_or_default());
    let old = fetch::load(&cfg.cache, "subs", &sub.name).map(|(d, _)| d);
    if old.as_deref() == Some(body.as_bytes()) {
        fetch::touch(&cfg.cache, "subs", &sub.name);
        return Ok(false);
    }
    fetch::store(&cfg.cache, "subs", &sub.name, body.as_bytes())?;
    info!(target: "rynet", "subscription {}: {} servers", sub.name, nodes.len());
    Ok(true)
}

pub fn update_provider(cache: &Path, kind: &str, p: &plan::Provider, via: Option<&str>) -> Result<bool> {
    let got = fetch::download_via(&p.url, "rynet-router", &[], Duration::from_secs(60), via)?;
    let old = fetch::load(cache, kind, &p.name).map(|(d, _)| d);
    if old.as_deref() == Some(&got.body[..]) {
        fetch::touch(cache, kind, &p.name);
        return Ok(false);
    }
    drop(old);
    let (d, c) = plan::parse_provider(p, &got.body)?;
    let names = d.lines().count();
    anyhow::ensure!(
        names > 0
            || !c.is_empty()
            || (matches!(p.behavior.as_str(), "classical" | "auto") && got.body.windows(8).any(|w| w == b"payload:")),
        "empty list"
    );
    if names == 0 && c.is_empty() {
        warn!(target: "rynet", "provider {}: nothing a router can match (process rules only)", p.name);
    }
    fetch::store(cache, kind, &p.name, &got.body)?;
    info!(target: "rynet", "provider {}: {names} names, {} networks", p.name, c.len());
    Ok(true)
}

fn mark(stage: &str) {
    if std::env::var_os("RYNET_MEMTRACE").is_some() {
        crate::trim();
        let rss = std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:")).map(|l| l.to_string()))
            .unwrap_or_default();
        eprintln!("memtrace {stage}: {rss}");
    }
}

pub fn assemble(path: &Path, fetch_now: bool) -> Result<Loaded> {
    assemble_with(path, fetch_now, None)
}

fn assemble_with(path: &Path, fetch_now: bool, previous: Option<&Config>) -> Result<Loaded> {
    mark("start");
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let cfg = RouterConfig::parse(&text)?;
    drop(text);
    if fetch_now {
        fetch_missing(&cfg);
    }
    let mut subs = HashMap::new();
    for s in &cfg.subscriptions {
        if let Some((d, _)) = fetch::load(&cfg.cache, "subs", &s.name) {
            subs.insert(s.name.clone(), String::from_utf8_lossy(&d).into_owned());
        }
    }
    let mut tables = Tables { providers: HashMap::new(), geoip: HashMap::new() };
    let mut warnings = Vec::new();
    for p in cfg.providers.iter().chain(&cfg.geoip) {
        let kind = kind_of(&cfg, p);
        let Some((data, _)) = fetch::load(&cfg.cache, kind, &p.name) else { continue };
        match plan::parse_provider(p, &data) {
            Ok((_, c)) if kind == "geoip" => {
                tables.geoip.insert(p.name.clone(), c);
            }
            Ok(v) => {
                tables.providers.insert(p.name.clone(), v);
            }
            Err(e) => warnings.push(format!("provider {}: {e:#}", p.name)),
        }
    }
    mark("lists parsed");
    let built = plan::build(&cfg, &subs, tables, previous)?;
    mark("profile and tables built");
    drop(subs);
    warnings.extend(built.warnings);
    let config = Arc::new(Config {
        profile: built.profile,
        geo: built.geo,
        fake_ip_filter: built.fake_ip_filter,
        fake: true,
        sniff_ports: cfg.sniff_ports.clone(),
        sums: built.sums,
    });
    let engine = config.build()?;
    crate::trim();
    mark("engine built");
    Ok(Loaded {
        cfg,
        nodes: built.nodes,
        members: built.members,
        config,
        engine,
        warnings,
        rule_count: built.rule_count,
        at: SystemTime::now(),
    })
}

impl Controller {
    pub fn new(path: PathBuf, tun: String, loaded: Loaded) -> Rc<Self> {
        let selected = load_state(&loaded.cfg.cache);
        let (dials, dial_rx) = mpsc::unbounded_channel();
        let c = Rc::new(Self {
            path,
            tun,
            loaded: RefCell::new(Rc::new(loaded)),
            health: Default::default(),
            selected: RefCell::new(selected),
            current: Default::default(),
            choices: Default::default(),
            workers: Default::default(),
            due: Default::default(),
            retry: Default::default(),
            probing: Default::default(),
            dirty: Cell::new(false),
            reloading: Cell::new(false),
            gate: Rc::new(tokio::sync::Semaphore::new(8)),
            dials,
            dial_rx: RefCell::new(Some(dial_rx)),
            connect_port: Cell::new(None),
            failures: Default::default(),
            dial_counts: Default::default(),
            reloads: Cell::new(0),
            started: Instant::now(),
        });
        c.recompute(false);
        c
    }

    pub fn dial_hook(&self) -> rv_core::engine::DialHook {
        let tx = self.dials.clone();
        Arc::new(move |tag: &str, ok: bool| {
            let _ = tx.send((tag.to_string(), ok));
        })
    }

    fn dialed(self: &Rc<Self>, tag: String, ok: bool) {
        {
            let mut d = self.dial_counts.borrow_mut();
            let e = d.entry(tag.clone()).or_default();
            if ok { e.0 += 1 } else { e.1 += 1 }
        }
        let l = self.loaded();
        let now = Instant::now();
        let mut f = self.failures.borrow_mut();
        let e = f.entry(tag.clone()).or_insert((0, None));
        if ok {
            let was_down = e.0 >= MAX_FAILED;
            *e = (0, None);
            drop(f);
            if was_down {
                for g in &l.cfg.groups {
                    let mut ls = Vec::new();
                    plan::leaves(&g.name, &l.members, &mut Vec::new(), &mut ls);
                    if ls.contains(&tag) {
                        self.spawn_probe(&l, tag.clone(), g.url.clone(), g.timeout, None);
                    }
                }
            }
            return;
        }
        e.0 += 1;
        if e.0 == 1 {
            drop(f);
            for g in &l.cfg.groups {
                let mut ls = Vec::new();
                plan::leaves(&g.name, &l.members, &mut Vec::new(), &mut ls);
                if ls.contains(&tag) {
                    self.spawn_probe(&l, tag.clone(), g.url.clone(), g.timeout, None);
                }
            }
            return;
        }
        if e.0 != MAX_FAILED || e.1.is_some_and(|t| now.duration_since(t) < Duration::from_secs(5)) {
            return;
        }
        e.1 = Some(now);
        drop(f);
        warn!(target: "rynet", "{tag}: {MAX_FAILED} failed connections in a row, marked down");
        let mut h = self.health.borrow_mut();
        let urls: Vec<String> = l.cfg.groups.iter().map(|g| g.url.clone()).collect();
        for url in urls {
            let e = h.entry((tag.clone(), url)).or_default();
            e.delay = None;
            e.at = Some(now);
        }
        drop(h);
        self.recompute(true);
    }

    pub fn attach(&self, workers: Vec<mpsc::UnboundedSender<Cmd>>) {
        *self.workers.borrow_mut() = workers;
    }

    pub fn loaded(&self) -> Rc<Loaded> {
        self.loaded.borrow().clone()
    }

    pub fn health_of(&self, leaf: &str, url: &str) -> Option<Health> {
        self.health.borrow().get(&(leaf.to_string(), url.to_string())).cloned()
    }

    fn state(&self, l: &Loaded, member: &str, url: &str, memo: &mut HashMap<String, Vec<String>>) -> (Vec<String>, bool, Option<Duration>) {
        if member == DIRECT {
            return (vec![DIRECT.into()], true, Some(Duration::ZERO));
        }
        if member == REJECT {
            return (vec![REJECT.into()], true, None);
        }
        let order = if l.members.contains_key(member) { self.decide(l, member, memo) } else { vec![member.to_string()] };
        let first = order.first().cloned().unwrap_or_else(|| REJECT.into());
        if first == DIRECT {
            return (order, true, Some(Duration::ZERO));
        }
        let h = self.health.borrow();
        let own = l.cfg.group(member).map(|g| g.url.as_str());
        let probe = h.get(&(first.clone(), url.to_string())).or_else(|| own.and_then(|u| h.get(&(first.clone(), u.to_string()))));
        match probe {
            Some(p) if p.at.is_some() => (order, p.delay.is_some(), p.delay),
            _ => (order, true, None),
        }
    }

    fn decide(&self, l: &Loaded, group: &str, memo: &mut HashMap<String, Vec<String>>) -> Vec<String> {
        if let Some(v) = memo.get(group) {
            return v.clone();
        }
        memo.insert(group.to_string(), vec![REJECT.to_string()]);
        let Some(g) = l.cfg.group(group) else { return vec![REJECT.into()] };
        let ms = l.members.get(group).cloned().unwrap_or_default();
        let fixed = self.selected.borrow().get(group).filter(|s| ms.contains(s)).cloned();
        let mut evaluated: Vec<(String, Vec<String>, bool, Option<Duration>)> = ms
            .iter()
            .map(|m| {
                let (o, a, d) = self.state(l, m, &g.url, memo);
                (m.clone(), o, a, d)
            })
            .collect();
        let flat = |list: &[&(String, Vec<String>, bool, Option<Duration>)]| {
            let mut out: Vec<String> = Vec::new();
            for (_, o, _, _) in list {
                for x in o {
                    if !out.contains(x) {
                        out.push(x.clone());
                    }
                }
            }
            out
        };
        let order = if evaluated.is_empty() {
            vec![REJECT.to_string()]
        } else if g.kind == Kind::Select || fixed.is_some() {
            let pick = fixed.unwrap_or_else(|| ms[0].clone());
            let chosen = evaluated.iter().find(|e| e.0 == pick).unwrap();
            if g.kind == Kind::Select { chosen.1.clone() } else { flat(&[chosen]) }
        } else {
            match g.kind {
                Kind::UrlTest => {
                    let mut alive: Vec<_> = evaluated.iter().filter(|e| e.2).collect();
                    alive.sort_by_key(|e| e.3.unwrap_or(Duration::MAX));
                    let best = alive.first().map(|e| e.3.unwrap_or(Duration::MAX));
                    let cur = self.current.borrow().get(group).cloned();
                    let keep = cur.as_ref().and_then(|c| alive.iter().position(|e| &e.0 == c)).filter(|&i| {
                        let d = alive[i].3.unwrap_or(Duration::MAX);
                        best.is_some_and(|b| d <= b.saturating_add(g.tolerance))
                    });
                    if let Some(i) = keep {
                        let e = alive.remove(i);
                        alive.insert(0, e);
                    }
                    let dead: Vec<_> = evaluated.iter().filter(|e| !e.2).collect();
                    if let Some(first) = alive.first() {
                        if cur.as_deref() != Some(first.0.as_str()) {
                            info!(target: "rynet", "group {group}: {} ({})", first.0, first.3.map_or("unknown".into(), |d| format!("{} ms", d.as_millis())));
                            self.current.borrow_mut().insert(group.to_string(), first.0.clone());
                        }
                    }
                    let all: Vec<_> = alive.into_iter().chain(dead).collect();
                    flat(&all)
                }
                Kind::Fallback => {
                    let alive: Vec<_> = evaluated.iter().filter(|e| e.2).collect();
                    let dead: Vec<_> = evaluated.iter().filter(|e| !e.2).collect();
                    if let Some(first) = alive.first().or(dead.first()) {
                        if self.current.borrow().get(group) != Some(&first.0) {
                            info!(target: "rynet", "group {group}: {}", first.0);
                            self.current.borrow_mut().insert(group.to_string(), first.0.clone());
                        }
                    }
                    let all: Vec<_> = alive.into_iter().chain(dead).collect();
                    flat(&all)
                }
                Kind::LoadBalance => {
                    evaluated.retain(|e| e.2);
                    if evaluated.is_empty() {
                        evaluated = ms
                            .iter()
                            .map(|m| {
                                let (o, a, d) = self.state(l, m, &g.url, memo);
                                (m.clone(), o, a, d)
                            })
                            .collect();
                    }
                    let list: Vec<_> = evaluated.iter().collect();
                    flat(&list)
                }
                Kind::Select => unreachable!(),
            }
        };
        memo.insert(group.to_string(), order.clone());
        order
    }

    pub fn recompute(&self, send: bool) {
        let l = self.loaded();
        let mut memo = HashMap::new();
        let mut out = Choices::new();
        for g in &l.cfg.groups {
            let mut order = self.decide(&l, &g.name, &mut memo);
            if order.is_empty() {
                order.push(REJECT.into());
            }
            out.insert(g.name.clone(), order);
        }
        let changed = *self.choices.borrow().as_ref() != out;
        if changed {
            *self.choices.borrow_mut() = Arc::new(out);
            if send {
                let c = self.choices.borrow().clone();
                for w in self.workers.borrow().iter() {
                    let _ = w.send(Cmd::Choices(c.clone()));
                }
            }
        }
    }

    pub fn now(&self, group: &str) -> Option<String> {
        let l = self.loaded();
        let g = l.cfg.group(group)?;
        let ms = l.members.get(group)?;
        if let Some(s) = self.selected.borrow().get(group).filter(|s| ms.contains(s)) {
            return Some(s.clone());
        }
        match g.kind {
            Kind::Select => ms.first().cloned(),
            _ => self.current.borrow().get(group).cloned().or_else(|| ms.first().cloned()),
        }
    }

    pub fn leaf(&self, group: &str) -> Option<String> {
        self.choices.borrow().get(group)?.first().cloned()
    }

    pub fn select(&self, group: &str, member: Option<&str>) -> Result<()> {
        let l = self.loaded();
        let g = l.cfg.group(group).context("no such group")?;
        match member {
            Some(m) => {
                anyhow::ensure!(l.members.get(group).is_some_and(|ms| ms.iter().any(|x| x == m)), "{m} is not in {group}");
                anyhow::ensure!(g.kind != Kind::LoadBalance, "{group} balances, it has no single choice");
                self.selected.borrow_mut().insert(group.into(), m.into());
            }
            None => {
                self.selected.borrow_mut().remove(group);
            }
        }
        save_state(&l.cfg.cache, &self.selected.borrow());
        info!(target: "rynet", "group {group}: {} by request", member.unwrap_or("automatic"));
        self.recompute(true);
        Ok(())
    }

    fn probe_due(self: &Rc<Self>) {
        let l = self.loaded();
        let now = Instant::now();
        let mut want: Vec<(String, String, Duration)> = Vec::new();
        for g in &l.cfg.groups {
            if self.due.borrow().get(&g.name).is_some_and(|t| *t > now) {
                continue;
            }
            self.due.borrow_mut().insert(g.name.clone(), now + g.interval);
            let mut leaves = Vec::new();
            plan::leaves(&g.name, &l.members, &mut Vec::new(), &mut leaves);
            for leaf in leaves {
                if leaf == DIRECT || leaf == REJECT {
                    continue;
                }
                let fresh = self
                    .health
                    .borrow()
                    .get(&(leaf.clone(), g.url.clone()))
                    .and_then(|h| h.at)
                    .is_some_and(|t| now.duration_since(t) < g.interval / 2);
                if !fresh && !want.iter().any(|w| w.0 == leaf && w.1 == g.url) {
                    want.push((leaf, g.url.clone(), g.timeout));
                }
            }
        }
        for (leaf, url, timeout) in want {
            self.spawn_probe(&l, leaf, url, timeout, None);
        }
    }

    pub fn spawn_probe(
        self: &Rc<Self>,
        l: &Rc<Loaded>,
        leaf: String,
        url: String,
        timeout: Duration,
        done: Option<tokio::sync::oneshot::Sender<Option<Duration>>>,
    ) {
        let key = (leaf.clone(), url.clone());
        if done.is_none() && !self.probing.borrow_mut().insert(key.clone()) {
            return;
        }
        let Some(probe_url) = ProbeUrl::parse(&url) else {
            self.probing.borrow_mut().remove(&key);
            if let Some(d) = done {
                let _ = d.send(None);
            }
            return;
        };
        let (me, engine, gate) = (self.clone(), l.engine.clone(), self.gate.clone());
        tokio::task::spawn_local(async move {
            let _permit = gate.acquire().await;
            let r = tokio::time::timeout(timeout, engine.probe(&leaf, &probe_url)).await.ok().flatten();
            me.record(&leaf, &url, r);
            me.probing.borrow_mut().remove(&key);
            if let Some(d) = done {
                let _ = d.send(r);
            }
        });
    }

    pub fn record(&self, leaf: &str, url: &str, r: Option<Duration>) {
        let mut h = self.health.borrow_mut();
        let e = h.entry((leaf.to_string(), url.to_string())).or_default();
        let was = e.at.map(|_| e.delay.is_some());
        e.delay = r;
        e.at = Some(Instant::now());
        if r.is_some() {
            self.failures.borrow_mut().remove(leaf);
        }
        if e.history.len() == 10 {
            e.history.pop_front();
        }
        e.history.push_back((unix(), r.map_or(0, |d| d.as_millis().clamp(1, u32::MAX as u128) as u32)));
        let flipped = was.map_or(r.is_none(), |w| w != r.is_some());
        drop(h);
        if flipped {
            match (was, r.is_some()) {
                (Some(_), true) => info!(target: "rynet", "{leaf}: answers again"),
                (_, false) => warn!(target: "rynet", "{leaf}: no answer via {url}"),
                _ => {}
            }
            self.recompute(true);
        } else {
            self.dirty.set(true);
        }
    }

    async fn refresh(self: &Rc<Self>, force: bool) -> bool {
        let l = self.loaded();
        let cfg = l.cfg.clone();
        let now = Instant::now();
        type Job = Box<dyn FnOnce() -> Result<bool> + Send>;
        let mut jobs: Vec<(String, Job)> = Vec::new();
        let due = |key: &str, age: Option<Duration>, interval: Duration| {
            let r = self.retry.borrow();
            let waiting = r.get(key).and_then(|r| r.next).is_some_and(|t| t > now);
            force || (!waiting && age.is_none_or(|a| a >= interval))
        };
        for s in &cfg.subscriptions {
            let key = format!("subs/{}", s.name);
            if due(&key, fetch::age(&cfg.cache, "subs", &s.name), s.interval) {
                let (c, s) = (cfg.clone(), s.clone());
                jobs.push((key, Box::new(move || update_sub(&c, &s))));
            }
        }
        for p in cfg.providers.iter().chain(&cfg.geoip) {
            let kind = kind_of(&cfg, p);
            let key = format!("{kind}/{}", p.name);
            if due(&key, fetch::age(&cfg.cache, kind, &p.name), p.interval) {
                let via = match (&p.proxy, self.connect_port.get()) {
                    (Some(g), Some(port)) => Some(format!("http://{}@127.0.0.1:{port}", hex(g))),
                    (Some(_), None) => continue,
                    _ => None,
                };
                let (cache, p) = (cfg.cache.clone(), p.clone());
                jobs.push((key, Box::new(move || update_provider(&cache, kind, &p, via.as_deref()))));
            }
        }
        let mut changed = false;
        for (key, job) in jobs {
            let r = tokio::task::spawn_blocking(job).await.unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
            let mut retry = self.retry.borrow_mut();
            let st = retry.entry(key.clone()).or_default();
            match r {
                Ok(c) => {
                    changed |= c;
                    *st = Retry::default();
                }
                Err(e) => {
                    st.delay = (st.delay * 2).clamp(Duration::from_secs(60), Duration::from_secs(1800));
                    st.next = Some(Instant::now() + st.delay);
                    warn!(target: "rynet", "{key}: {e:#}; next try in {} s", st.delay.as_secs());
                    st.error = Some(format!("{e:#}"));
                }
            }
        }
        changed
    }

    pub fn healthy(&self) -> (bool, &'static str) {
        let cfg = &self.loaded().cfg;
        if cfg.subscriptions.is_empty() && cfg.links.is_empty() {
            return (true, "no servers yet");
        }
        if self.started.elapsed() < Duration::from_secs(180) {
            return (true, "starting");
        }
        let fresh =
            self.health.borrow().values().any(|h| h.delay.is_some() && h.at.is_some_and(|t| t.elapsed() < Duration::from_secs(180)));
        if fresh { (true, "servers answer") } else { (false, "no server answered for 3 minutes") }
    }

    pub async fn write_config(self: &Rc<Self>, text: &str) -> Result<()> {
        let next = RouterConfig::parse(text).context("config")?;
        let current = self.loaded();
        let (new, old) = (next.api.as_ref(), current.cfg.api.as_ref());
        anyhow::ensure!(new.map(|a| a.listen) == old.map(|a| a.listen), "changing API access requires a local restart");
        if let Some(a) = new.filter(|a| Some(&a.secret) != old.map(|o| &o.secret)) {
            crate::setup::check(&a.secret)?;
        }
        self.replace(text).await
    }

    pub async fn first_password(self: &Rc<Self>, password: &str) -> Result<()> {
        let text = std::fs::read_to_string(&self.path).context("read config")?;
        self.replace(&crate::setup::with_password(&text, password)?).await
    }

    async fn replace(self: &Rc<Self>, text: &str) -> Result<()> {
        use crate::setup::put;

        anyhow::ensure!(!self.reloading.get(), "a reload is already running");
        let old = std::fs::read_to_string(&self.path).context("read previous config")?;
        let backup = self.path.with_extension("prev");
        anyhow::ensure!(backup != self.path, "backup path overlaps config");
        put(&backup, &old).context("backup previous config")?;
        put(&self.path, text).with_context(|| format!("write {}", self.path.display()))?;
        if let Err(e) = self.reload(true).await {
            put(&self.path, &old).context("failed to restore config from backup")?;
            return Err(e.context("kept the previous config"));
        }
        info!(target: "rynet", "config replaced from the panel");
        Ok(())
    }

    pub fn errors(&self) -> Vec<(String, String)> {
        self.retry.borrow().iter().filter_map(|(k, r)| Some((k.clone(), r.error.clone()?))).collect()
    }

    pub async fn reload(self: &Rc<Self>, fetch_missing: bool) -> Result<()> {
        self.apply(None, fetch_missing).await.map(|_| ())
    }

    async fn apply(self: &Rc<Self>, refresh: Option<bool>, fetch_missing: bool) -> Result<bool> {
        anyhow::ensure!(!self.reloading.replace(true), "a reload is already running");
        struct Done<'a>(&'a Cell<bool>);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _done = Done(&self.reloading);
        if let Some(force) = refresh {
            if !self.refresh(force).await {
                return Ok(false);
            }
        }
        let path = self.path.clone();
        let previous = self.loaded().config.clone();
        let built = tokio::task::spawn_blocking(move || {
            let r = assemble_with(&path, fetch_missing, Some(&previous));
            r.map(|l| (l.cfg, l.nodes, l.members, l.config, l.warnings, l.rule_count))
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))??;
        let (cfg, nodes, members, config, warnings, rule_count) = built;
        let engine = config.build()?;
        let l = Rc::new(Loaded { cfg, nodes, members, config: config.clone(), engine, warnings, rule_count, at: SystemTime::now() });
        for w in &l.warnings {
            warn!(target: "rynet", "{w}");
        }
        let leaves: HashSet<&str> = l.nodes.iter().map(|n| n.name.as_str()).collect();
        self.health.borrow_mut().retain(|(leaf, _), _| leaves.contains(leaf.as_str()));
        self.due.borrow_mut().clear();
        *self.loaded.borrow_mut() = l.clone();
        *self.choices.borrow_mut() = Arc::default();
        self.recompute(false);
        let c = self.choices.borrow().clone();
        for w in self.workers.borrow().iter() {
            let _ = w.send(Cmd::Engine(config.clone(), c.clone()));
        }
        self.reloads.set(self.reloads.get() + 1);
        info!(target: "rynet", "loaded: {} servers, {} groups, {} rules", l.nodes.len(), l.cfg.groups.len(), l.rule_count);
        tokio::task::spawn_local(async {
            tokio::time::sleep(Duration::from_secs(2)).await;
            crate::trim();
        });
        Ok(true)
    }

    pub async fn update_now(self: &Rc<Self>) -> Result<bool> {
        self.apply(Some(true), false).await
    }

    pub async fn run(self: Rc<Self>) {
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last_refresh = Instant::now() - Duration::from_secs(3600);
        let mut last_trim = Instant::now();
        let mut dials = self.dial_rx.borrow_mut().take().expect("controller runs once");
        loop {
            tokio::select! {
                _ = tick.tick() => {}
                Some((tag, ok)) = dials.recv() => {
                    self.dialed(tag, ok);
                    continue;
                }
            }
            self.probe_due();
            if last_trim.elapsed() >= Duration::from_secs(30) {
                last_trim = Instant::now();
                crate::trim();
            }
            if self.dirty.replace(false) {
                self.recompute(true);
            }
            if last_refresh.elapsed() >= Duration::from_secs(30) && !self.reloading.get() {
                last_refresh = Instant::now();
                let me = self.clone();
                tokio::task::spawn_local(async move {
                    if let Err(e) = me.apply(Some(false), false).await {
                        warn!(target: "rynet", "reload after update: {e:#}");
                    }
                });
            }
        }
    }

    pub fn snapshot(&self) -> Value {
        let l = self.loaded();
        json!({
            "servers": l.nodes.len(),
            "groups": l.cfg.groups.len(),
            "rules": l.rule_count,
            "warnings": l.warnings,
            "errors": self.errors().into_iter().map(|(k, e)| json!({"source": k, "error": e})).collect::<Vec<_>>(),
            "loaded": l.at.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
        })
    }
}

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<String> {
    let b: Option<Vec<u8>> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect();
    String::from_utf8(b?).ok()
}

pub async fn serve_connect(c: Rc<Controller>) {
    use base64::Engine as _;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = match tokio::net::TcpListener::bind("127.0.0.1:0").await {
        Ok(l) => l,
        Err(e) => return warn!(target: "rynet", "download proxy: {e}"),
    };
    c.connect_port.set(listener.local_addr().ok().map(|a| a.port()));
    loop {
        let Ok((mut s, _)) = listener.accept().await else { continue };
        let c = c.clone();
        tokio::task::spawn_local(async move {
            let mut buf = Vec::new();
            let mut tmp = [0u8; 1024];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                match tokio::time::timeout(Duration::from_secs(10), s.read(&mut tmp)).await {
                    Ok(Ok(n)) if n > 0 && buf.len() < 8192 => buf.extend_from_slice(&tmp[..n]),
                    _ => return,
                }
            }
            let head = String::from_utf8_lossy(&buf).into_owned();
            let mut lines = head.split("\r\n");
            let target = lines.next().and_then(|l| l.strip_prefix("CONNECT ")).and_then(|l| l.split(' ').next()).unwrap_or("").to_string();
            let group = lines
                .filter_map(|l| l.split_once(':'))
                .find(|(k, _)| k.trim().eq_ignore_ascii_case("proxy-authorization"))
                .and_then(|(_, v)| v.trim().strip_prefix("Basic ").map(str::to_owned))
                .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b.trim()).ok())
                .and_then(|b| String::from_utf8(b).ok())
                .and_then(|u| unhex(u.split(':').next().unwrap_or("")));
            let (Some((host, port)), Some(group)) = (target.rsplit_once(':'), group) else {
                let _ = s.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
                return;
            };
            let Ok(port) = port.parse::<u16>() else { return };
            let engine = c.loaded().engine.clone();
            match engine.connect_via(&group, host, port).await {
                Ok(mut remote) => {
                    if s.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await.is_ok() {
                        let _ = tokio::io::copy_bidirectional(&mut s, &mut remote).await;
                    }
                }
                Err(e) => {
                    warn!(target: "rynet", "download via {group} to {host}: {e}");
                    let _ = s.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n").await;
                }
            }
        });
    }
}

pub async fn serve_mixed(c: Rc<Controller>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let Some(addr) = c.loaded().cfg.mixed else { return };
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => return warn!(target: "rynet", "mixed {addr}: {e}"),
    };
    info!(target: "rynet", "http proxy on {addr}");
    let busy = Arc::new(tokio::sync::Semaphore::new(64));
    loop {
        let Ok((mut s, peer)) = listener.accept().await else { continue };
        let Ok(permit) = busy.clone().try_acquire_owned() else { continue };
        let c = c.clone();
        tokio::task::spawn_local(async move {
            let _permit = permit;
            let mut buf = Vec::new();
            let mut tmp = [0u8; 1024];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                match tokio::time::timeout(Duration::from_secs(10), s.read(&mut tmp)).await {
                    Ok(Ok(n)) if n > 0 && buf.len() < 8192 => buf.extend_from_slice(&tmp[..n]),
                    _ => return,
                }
            }
            let head = String::from_utf8_lossy(&buf).into_owned();
            let target =
                head.split("\r\n").next().and_then(|l| l.strip_prefix("CONNECT ")).and_then(|l| l.split(' ').next()).map(str::to_owned);
            let Some((host, port)) = target
                .as_deref()
                .and_then(|t| t.rsplit_once(':'))
                .and_then(|(h, p)| Some((h.trim_matches(['[', ']']).to_string(), p.parse::<u16>().ok()?)))
            else {
                let _ = s.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n").await;
                return;
            };
            let pinned = head
                .split("\r\n")
                .filter_map(|l| l.split_once(':'))
                .find(|(k, _)| k.trim().eq_ignore_ascii_case("proxy-authorization"))
                .and_then(|(_, v)| v.trim().strip_prefix("Basic ").map(str::to_owned))
                .and_then(|b| {
                    use base64::Engine as _;
                    base64::engine::general_purpose::STANDARD.decode(b.trim()).ok()
                })
                .and_then(|b| String::from_utf8(b).ok())
                .and_then(|u| unhex(u.split(':').next().unwrap_or("")));
            if let Some(tag) = pinned {
                let engine = c.loaded().engine.clone();
                match engine.connect_via(&tag, &host, port).await {
                    Ok(mut remote) => {
                        if s.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await.is_ok() {
                            let _ = tokio::io::copy_bidirectional(&mut s, &mut remote).await;
                        }
                    }
                    Err(e) => {
                        let _ = s
                            .write_all(
                                format!(
                                    "HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nX-Error: {}\r\n\r\n",
                                    e.to_string().replace(['\r', '\n'], " ")
                                )
                                .as_bytes(),
                            )
                            .await;
                    }
                }
                return;
            }
            let ip = match host.parse::<std::net::IpAddr>() {
                Ok(ip) => ip,
                Err(_) => std::net::IpAddr::V4(rv_core::dns::fake::ip_for(&host)),
            };
            if s.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await.is_err() {
                return;
            }
            let engine = c.loaded().engine.clone();
            if let Err(e) = engine.tcp_from(s, Some(peer), std::net::SocketAddr::new(ip, port)).await {
                tracing::debug!(target: "rynet", "mixed {host}:{port}: {e}");
            }
        });
    }
}

fn state_path(cache: &Path) -> PathBuf {
    cache.join("state.json")
}

fn load_state(cache: &Path) -> HashMap<String, String> {
    std::fs::read_to_string(state_path(cache))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("selected").and_then(Value::as_object).cloned())
        .map(|m| m.into_iter().filter_map(|(k, v)| Some((k, v.as_str()?.to_string()))).collect())
        .unwrap_or_default()
}

fn save_state(cache: &Path, selected: &HashMap<String, String>) {
    let body = json!({ "selected": selected }).to_string();
    let r = std::fs::create_dir_all(cache).and_then(|_| {
        let tmp = state_path(cache).with_extension("tmp");
        std::fs::write(&tmp, body)?;
        std::fs::rename(tmp, state_path(cache))
    });
    if let Err(e) = r {
        warn!(target: "rynet", "save state: {e}");
    }
}
