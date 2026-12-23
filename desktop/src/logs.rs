use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use crate::re;
use crate::store;
use crate::util::*;

const TAIL: u64 = 256 << 10;
const KEEP: usize = 2000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub time: String,
    pub level: String,
    pub tag: String,
    pub text: String,
}

impl Line {
    pub fn raw(&self) -> String {
        if self.time.is_empty() {
            return self.text.clone();
        }
        let tag = if self.tag.is_empty() { String::new() } else { format!("{}: ", self.tag) };
        format!("{} {} {tag}{}", self.time, self.level, self.text)
    }
}

#[derive(Default)]
pub struct Log {
    pub level: String,
    pub query: String,
    pub paused: bool,
    pub warnings: usize,
    pub errors: usize,
    pub shown: Vec<Line>,
    all: Vec<Line>,
    stamp: (u64, Option<std::time::SystemTime>),
}

fn epoch(date: &str) -> Option<i64> {
    let n = |a: usize, b: usize| date.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (h, mi, s) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400 + h * 3600 + mi * 60 + s)
}

pub fn parse(l: &str) -> Line {
    let re = re!(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\S*)\s+(ERROR|WARN|INFO|DEBUG|TRACE)\s+(?:([\w:]+):\s+)?(.*)$");
    let Some(c) = re.captures(l) else { return Line { text: l.into(), ..Default::default() } };
    let time = match epoch(&c[1]).filter(|_| c[1].ends_with('Z')) {
        Some(at) => {
            let (.., h, m, s) = local_time(at);
            format!("{h:02}:{m:02}:{s:02}")
        }
        None => c[1][11..19].to_string(),
    };
    let tag = c.get(3).map_or("", |m| m.as_str());
    Line { time, level: c[2].into(), tag: tag.rsplit("::").next().unwrap_or_default().into(), text: c[4].into() }
}

fn tail() -> Option<Vec<Line>> {
    let mut f = File::open(store::path("core.log")).ok()?;
    let size = f.metadata().ok()?.len();
    let from = size.saturating_sub(TAIL);
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut b = Vec::new();
    f.read_to_end(&mut b).ok()?;
    let text = String::from_utf8_lossy(&b);
    let text = re!("\x1B\\[[0-9;]*m").replace_all(&text, "");
    let all: Vec<&str> = text.split('\n').skip((from > 0) as usize).filter(|l| !l.trim().is_empty()).collect();
    Some(all[all.len().saturating_sub(KEEP)..].iter().map(|l| parse(l.trim_end_matches('\r'))).collect())
}

impl Log {
    fn matches(&self, l: &Line) -> bool {
        let level = match self.level.as_str() {
            "info" => !matches!(l.level.as_str(), "WARN" | "ERROR"),
            "warn" => l.level == "WARN",
            "error" => l.level == "ERROR",
            _ => true,
        };
        let q = self.query.trim();
        level && (q.is_empty() || l.raw().to_lowercase().contains(&q.to_lowercase()))
    }

    pub fn total(&self) -> usize {
        self.all.len()
    }

    pub fn refilter(&mut self) {
        self.shown = self.all.iter().filter(|l| self.matches(l)).cloned().collect();
    }

    pub fn poll(&mut self) -> bool {
        if self.paused {
            return false;
        }
        let meta = std::fs::metadata(store::path("core.log")).ok();
        let stamp = (meta.as_ref().map_or(0, |m| m.len()), meta.and_then(|m| m.modified().ok()));
        if stamp == self.stamp {
            return false;
        }
        self.stamp = stamp;
        let all = tail().unwrap_or_default();
        if all == self.all {
            return false;
        }
        self.all = all;
        self.warnings = self.all.iter().filter(|l| l.level == "WARN").count();
        self.errors = self.all.iter().filter(|l| l.level == "ERROR").count();
        self.refilter();
        true
    }

    pub fn text(&self) -> String {
        self.shown.iter().map(Line::raw).collect::<Vec<_>>().join("\n")
    }

    pub fn clear(&mut self) {
        let _ = std::fs::OpenOptions::new().write(true).truncate(true).open(store::path("core.log"));
        *self = Log { level: self.level.clone(), query: self.query.clone(), paused: self.paused, ..Default::default() };
    }

    pub fn forget(&mut self) {
        self.all = Vec::new();
        self.shown = Vec::new();
        self.stamp = Default::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_split() {
        let l = parse("2026-12-23T10:11:12.123456+03:00  WARN rv_core::dns: slow answer");
        assert_eq!((l.time.as_str(), l.level.as_str(), l.tag.as_str(), l.text.as_str()), ("10:11:12", "WARN", "dns", "slow answer"));
        assert_eq!(parse("plain").text, "plain");
        assert_eq!(epoch("1970-01-02T00:00:01Z"), Some(86_401));
        assert_eq!(epoch("2000-03-01T00:00:00Z"), Some(951_868_800));
    }
}
