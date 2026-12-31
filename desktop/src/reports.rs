use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{Value, json};

use crate::endpoints::API;
use crate::util::*;
use crate::{net, platform, re, store};

pub const EVERY_MS: i64 = 2 * 60 * 60 * 1000;
pub const RETRY_MS: i64 = 30 * 60 * 1000;
pub const SOON_BYTES: i64 = 5 << 19;
const MAX_BYTES: usize = 12 << 20;
const GAP_MS: i64 = 15 * 60 * 1000;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const PER_DAY: usize = 16;
const MARK: usize = 160;

static LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Default)]
pub struct State {
    install: String,
    worked: i64,
    offset: usize,
    pub sent_at: i64,
    mark: Vec<u8>,
    sends: Vec<i64>,
}

fn file() -> PathBuf {
    store::path("reports.json")
}

fn log() -> PathBuf {
    store::path("core.log")
}

fn save(s: &State) {
    let o = json!({
        "install": s.install, "worked": s.worked, "offset": s.offset, "sentAt": s.sent_at, "mark": b64(&s.mark), "sends": s.sends,
    });
    store::write_json(&file(), &object(o));
}

pub fn state() -> State {
    let o = store::read_json(&file());
    let install = str_of(&o, "install");
    State {
        install: if re!("^[0-9a-f]{32}$").is_match(&install) { install } else { random_id(32) },
        worked: long_of(&o, "worked"),
        offset: long_of(&o, "offset").max(0) as usize,
        sent_at: long_of(&o, "sentAt"),
        mark: unb64(&str_of(&o, "mark")).unwrap_or_default(),
        sends: array(o.get("sends")).iter().filter_map(num).collect(),
    }
}

pub fn worked(ms: i64) -> bool {
    let _held = LOCK.lock();
    let mut s = state();
    s.worked += ms.clamp(0, EVERY_MS);
    save(&s);
    s.worked >= EVERY_MS
}

impl State {
    pub fn allowed(&self, now: i64) -> bool {
        let today = self.sends.iter().filter(|at| **at <= now && now - **at < DAY_MS).count();
        (now - self.sent_at >= GAP_MS || now < self.sent_at) && today < PER_DAY
    }
}

fn find_last(all: &[u8], what: &[u8]) -> Option<usize> {
    all.windows(what.len()).rposition(|w| w == what)
}

fn resume_at(log: &[u8], offset: usize, mark: &[u8]) -> usize {
    if mark.is_empty() {
        return if offset <= log.len() { offset } else { 0 };
    }
    if offset >= mark.len() && offset <= log.len() && &log[offset - mark.len()..offset] == mark {
        return offset;
    }
    find_last(log, mark).map_or(0, |at| at + mark.len())
}

pub fn unsent() -> i64 {
    let _held = LOCK.lock();
    let mut s = state();
    let work = || -> std::io::Result<i64> {
        let mut f = File::open(log())?;
        let size = f.metadata()?.len() as usize;
        if s.offset <= size {
            let mut same = s.mark.is_empty();
            if !same && s.offset >= s.mark.len() {
                let mut b = vec![0; s.mark.len()];
                f.seek(SeekFrom::Start((s.offset - s.mark.len()) as u64))?;
                same = f.read_exact(&mut b).is_ok() && b == s.mark;
            }
            if same {
                return Ok((size - s.offset) as i64);
            }
        }
        let all = std::fs::read(log())?;
        let from = resume_at(&all, s.offset, &s.mark);
        if from > 0 || s.mark.is_empty() {
            s.offset = from;
            save(&s);
        }
        Ok((all.len() - from) as i64)
    };
    let mut work = work;
    work().unwrap_or(0)
}

pub fn skip_to_end() {
    let _held = LOCK.lock();
    let mut s = state();
    s.worked = 0;
    s.mark.clear();
    s.offset = 0;
    if let Ok(mut f) = File::open(log()) {
        s.offset = f.metadata().map_or(0, |m| m.len() as usize);
        let from = s.offset.saturating_sub(MARK);
        if f.seek(SeekFrom::Start(from as u64)).is_ok() {
            let _ = f.take((s.offset - from) as u64).read_to_end(&mut s.mark);
        }
    }
    save(&s);
}

pub fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (time, date) = platform_time();
    let (mut out, mut central) = (Vec::new(), Vec::new());
    let p16 = |b: &mut Vec<u8>, v: u16| b.extend(v.to_le_bytes());
    let p32 = |b: &mut Vec<u8>, v: u32| b.extend(v.to_le_bytes());
    for (name, data) in files {
        let packed = deflate_raw(data);
        let mut crc = flate2::Crc::new();
        crc.update(data);
        let offset = out.len() as u32;
        let head = |b: &mut Vec<u8>| {
            p16(b, 20);
            p16(b, 0x0800);
            p16(b, 8);
            p16(b, time);
            p16(b, date);
            p32(b, crc.sum());
            p32(b, packed.len() as u32);
            p32(b, data.len() as u32);
            p16(b, name.len() as u16);
            p16(b, 0);
        };
        p32(&mut out, 0x0403_4b50);
        head(&mut out);
        out.extend(name.as_bytes());
        out.extend(&packed);
        p32(&mut central, 0x0201_4b50);
        p16(&mut central, 20);
        head(&mut central);
        for _ in 0..3 {
            p16(&mut central, 0);
        }
        p32(&mut central, 0);
        p32(&mut central, offset);
        central.extend(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend(&central);
    p32(&mut out, 0x0605_4b50);
    p32(&mut out, 0);
    p16(&mut out, files.len() as u16);
    p16(&mut out, files.len() as u16);
    p32(&mut out, central.len() as u32);
    p32(&mut out, start);
    p16(&mut out, 0);
    out
}

fn platform_time() -> (u16, u16) {
    let (y, mo, d, h, mi, s) = local_time(now_s());
    let time = (h << 11 | mi << 5 | s / 2) as u16;
    (time, ((y - 1980).max(0) << 9 | mo << 5 | d) as u16)
}

pub fn send(info: Value, proxy: Option<i64>) -> bool {
    let s = {
        let _held = LOCK.lock();
        state()
    };
    let all = match std::fs::read(log()) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(_) => return false,
    };
    let from = resume_at(&all, s.offset, &s.mark);
    let mut next = State { worked: 0, offset: all.len(), mark: all[all.len().saturating_sub(MARK)..].to_vec(), ..s.clone() };
    if all.len() > from {
        let bytes = &all[from.max(all.len().saturating_sub(MAX_BYTES))..];
        let info = serde_json::to_vec_pretty(&info).unwrap_or_default();
        let body = zip(&[("core.log", bytes), ("info.json", &info)]);
        let version = format!("desktop {} ({})", platform::VERSION, std::env::consts::OS);
        let headers = [("Content-Type", "application/zip"), ("X-Rynet-Install", &s.install), ("X-Rynet-Version", &version)];
        match net::through_vpn(proxy, |p| net::post(&format!("{API}/v1/reports"), &headers, &body, 60, p)) {
            Some(201) => {
                let now = now_ms();
                next.sent_at = now;
                next.sends.retain(|at| *at <= now && now - at < DAY_MS);
                next.sends.push(now);
            }
            Some(400 | 413 | 415) => {}
            _ => return false,
        }
    }
    let _held = LOCK.lock();
    save(&next);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resumes() {
        let log = b"aaaa bbbb cccc bbbb dddd";
        assert_eq!(resume_at(log, 9, b"bbbb"), 9);
        assert_eq!(resume_at(log, 3, b"bbbb"), 19);
        assert_eq!(resume_at(log, 100, b""), 0);
        assert_eq!(resume_at(log, 5, b"zzzz"), 0);
    }

    #[test]
    fn limits() {
        let now = 100 * DAY_MS;
        let mut s = State { sent_at: now - GAP_MS, ..Default::default() };
        assert!(s.allowed(now));
        assert!(!s.allowed(now - 1));
        s.sends = vec![now - 5; PER_DAY];
        assert!(!s.allowed(now));
    }

    #[test]
    fn archive() {
        let z = zip(&[("a.txt", b"hello hello hello"), ("b", b"")]);
        assert_eq!(&z[..4], b"PK\x03\x04");
        assert_eq!(&z[z.len() - 22..z.len() - 18], b"PK\x05\x06");
    }
}
