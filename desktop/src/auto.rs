use std::collections::HashMap;

use crate::model::{Server, Settings};
use crate::re;
use crate::rules::Target;

const WHITELIST_PENALTY: i64 = 100_000;
const LOSS_MS: i64 = 150;
const PIN_MS: i64 = 60;
const SWITCH_MIN_MS: i64 = 80;
const SWITCH_SHARE: i64 = 30;
const LEARNED_KEEP: usize = 256;
const FREE_BYTES: i64 = 32 * 1024;
const FREE_MS: i64 = 1500;
pub const SPEED_DOWN: &str = "https://speed.cloudflare.com/__down?bytes=";
pub const TRANSPORTS: [&str; 6] = ["TCP", "XHTTP", "gRPC", "WebSocket", "HTTPUpgrade", "Hysteria"];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Net {
    #[default]
    Free,
    Whitelist,
    Offline,
}

impl Net {
    pub fn key(self) -> &'static str {
        match self {
            Net::Free => "free",
            Net::Whitelist => "whitelist",
            Net::Offline => "offline",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Probe {
    pub host: String,
    pub ms: i64,
    pub home: bool,
}

pub fn hosts(text: &str) -> Vec<String> {
    crate::rules::split(text)
}

pub fn direct_url(host: &str, home: bool) -> String {
    let url = match host {
        h if h.contains("://") => h.to_string(),
        "google.com" | "www.google.com" => "https://www.google.com/".into(),
        "cloudflare.com" | "www.cloudflare.com" => format!("{SPEED_DOWN}{FREE_BYTES}"),
        h => format!("https://{h}/"),
    };
    if home { url } else { format!("{url}#body={FREE_BYTES}&within={FREE_MS}") }
}

pub fn classify(probes: &[Probe]) -> Net {
    let ok = |home: bool| probes.iter().any(|p| p.home == home && p.ms >= 0);
    if ok(false) {
        Net::Free
    } else if ok(true) {
        Net::Whitelist
    } else if probes.is_empty() {
        Net::Free
    } else {
        Net::Offline
    }
}

pub fn named_for_whitelists(remarks: &str, sub_title: &str) -> bool {
    let re = re!(r"^(lte|бс|б/с|wl|whitelists?|бел[а-яё]*\s+спис[а-яё]*|мобильн[а-яё]*)([^a-zа-яё0-9]|$)");
    let hit = |s: &str| {
        let s = s.to_lowercase();
        let mut prev = ' ';
        s.char_indices().any(|(i, c)| {
            let start = !prev.is_alphanumeric();
            prev = c;
            start && re.is_match(&s[i..])
        })
    };
    hit(remarks) || hit(sub_title)
}

pub fn is_udp(s: &Server) -> bool {
    re!(r"(?i)(hysteria|tuic|wireguard|\bquic\b)").is_match(&s.kind)
}

pub fn transport(s: &Server) -> &'static str {
    let kind = s.kind.to_lowercase();
    TRANSPORTS[1..].iter().find(|t| kind.contains(&t.to_lowercase())).unwrap_or(&TRANSPORTS[0])
}

pub fn sig(s: &Server) -> String {
    format!("{}|{}", if s.server.is_empty() { &s.remarks } else { &s.server }, s.sni)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Learned {
    pub yes: Vec<String>,
    pub no: Vec<String>,
}

pub fn learn(old: &Learned, passed: &[String], failed: &[String], squeezed: &[String]) -> Learned {
    if passed.is_empty() && squeezed.is_empty() {
        return old.clone();
    }
    let mut yes: Vec<String> = old.yes.iter().filter(|k| !passed.contains(k) && !squeezed.contains(k)).cloned().collect();
    yes.extend_from_slice(passed);
    let mut no: Vec<String> =
        old.no.iter().filter(|k| !passed.contains(k) && !failed.contains(k) && !squeezed.contains(k)).cloned().collect();
    no.extend(failed.iter().filter(|k| !old.yes.contains(k)).cloned());
    no.extend_from_slice(squeezed);
    yes.drain(..yes.len().saturating_sub(LEARNED_KEEP));
    no.drain(..no.len().saturating_sub(LEARNED_KEEP));
    Learned { yes, no }
}

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub sub: String,
    pub sub_title: String,
    pub server: Server,
    pub yes: bool,
    pub no: bool,
    pub pinned: bool,
    pub prior: Option<i64>,
    pub mark: Option<bool>,
    pub named: bool,
    pub samples: Vec<i64>,
    pub carried: bool,
    pub squeezed: bool,
}

fn answers(samples: &[i64]) -> Vec<i64> {
    samples.iter().copied().filter(|ms| *ms >= 0).collect()
}

fn median(mut ok: Vec<i64>) -> i64 {
    ok.sort_unstable();
    ok[ok.len() / 2]
}

impl Entry {
    pub fn target(&self) -> Target {
        (self.sub.clone(), self.server.remarks.clone())
    }

    pub fn is(&self, t: Option<&Target>) -> bool {
        t.is_some_and(|t| t.0 == self.sub && t.1 == self.server.remarks)
    }

    pub fn tried(&self) -> bool {
        !self.samples.is_empty()
    }

    pub fn answered(&self) -> bool {
        self.samples.first().is_some_and(|ms| *ms >= 0)
    }

    pub fn whitelist(&self) -> bool {
        self.mark.unwrap_or(self.yes || self.named)
    }

    pub fn bypass(&self) -> bool {
        self.whitelist() || self.yes
    }

    pub fn reserve(&self) -> bool {
        self.mark.unwrap_or(false)
    }

    pub fn ms(&self) -> i64 {
        let ok = answers(&self.samples);
        if self.squeezed || ok.is_empty() { -1 } else { median(ok) }
    }
}

pub fn order(all: &[Entry], which: &[usize], current: Option<&Target>, prefer: impl Fn(&Entry) -> bool) -> Vec<usize> {
    let mut out = which.to_vec();
    out.sort_by_key(|i| {
        let e = &all[*i];
        (!e.is(current), !prefer(e), !e.pinned, e.prior.unwrap_or(i64::MAX))
    });
    out
}

pub fn whitelist_order(all: &[Entry], which: &[usize], current: Option<&Target>, prefer: impl Fn(&Entry) -> bool) -> Vec<usize> {
    let mut out = which.to_vec();
    out.sort_by_key(|i| {
        let e = &all[*i];
        let kind = if e.whitelist() {
            0
        } else if is_udp(&e.server) {
            3
        } else if !e.no {
            1
        } else {
            2
        };
        (kind, !prefer(e), !e.is(current), e.prior.unwrap_or(i64::MAX))
    });
    out
}

pub fn switches(best: i64, current: i64, margin: i64, best_samples: usize, current_samples: usize) -> bool {
    let need = margin.max(SWITCH_MIN_MS).max(current * SWITCH_SHARE / 100);
    best_samples >= 2 && current_samples >= 2 && best + need < current
}

fn score(e: &Entry, mode: Net, pins: bool, speed: i64) -> i64 {
    let ok = answers(&e.samples);
    if ok.is_empty() {
        return i32::MAX as i64;
    }
    let loss = (e.samples.len() - ok.len()) as i64 * LOSS_MS;
    let pin = if pins && e.pinned { PIN_MS } else { 0 };
    let bypass = if mode == Net::Free && e.bypass() { WHITELIST_PENALTY } else { 0 };
    median(ok) + loss - speed - pin + bypass
}

#[derive(Default)]
pub struct Pick {
    pub chosen: Option<usize>,
    pub scores: HashMap<usize, i64>,
}

pub fn choose(
    all: &[Entry],
    mode: Net,
    s: &Settings,
    current: Option<&Target>,
    failed: bool,
    quick: bool,
    speeds: &HashMap<String, i64>,
) -> Pick {
    let mut out = Pick::default();
    let marks = s.auto_wl_marked();
    let rank = |e: &Entry| {
        let base = if e.carried {
            0
        } else if e.squeezed {
            4
        } else {
            2
        };
        base + match mode {
            Net::Whitelist => i32::from(marks && !e.whitelist()),
            _ => i32::from(mode == Net::Free && e.bypass()),
        }
    };
    for (i, e) in all.iter().enumerate().filter(|(_, e)| e.tried()) {
        let speed = if s.auto_speed { speeds.get(&e.server.name).copied().unwrap_or(0) } else { 0 };
        out.scores.insert(i, score(e, mode, s.auto_pins, speed));
    }
    let Some(top) = all.iter().filter(|e| e.answered()).map(rank).min() else { return out };
    let mut ranked: Vec<usize> = (0..all.len()).filter(|i| all[*i].answered() && rank(&all[*i]) == top).collect();
    ranked.sort_by_key(|i| out.scores[i]);
    let mut pool: Vec<usize> =
        ranked.iter().copied().filter(|i| s.auto_transports.iter().any(|t| t == transport(&all[*i].server))).collect();
    if pool.is_empty() {
        pool = ranked;
    }
    let best = pool[0];
    let cur = pool.iter().copied().find(|i| all[*i].is(current));
    let count = |i: usize| answers(&all[i].samples).len();
    out.chosen = Some(match cur {
        Some(cur) if !failed => {
            let go = if quick {
                out.scores[&best] + s.auto_margin < out.scores[&cur]
            } else {
                switches(out.scores[&best], out.scores[&cur], s.auto_margin, count(best), count(cur))
            };
            if go { best } else { cur }
        }
        _ => best,
    });
    out
}

pub fn held_back(mode: Net, reserve: bool) -> bool {
    reserve && mode != Net::Whitelist
}
