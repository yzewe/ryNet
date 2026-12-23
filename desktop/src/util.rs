use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use serde_json::{Map, Value};

pub type Obj = Map<String, Value>;

static RU: AtomicBool = AtomicBool::new(true);

pub fn ru() -> bool {
    RU.load(Ordering::Relaxed)
}

pub fn set_ru(on: bool) {
    RU.store(on, Ordering::Relaxed);
}

pub fn t(ru: &str, en: &str) -> String {
    if self::ru() { ru } else { en }.to_string()
}

pub fn plural(n: i64, one: &str, few: &str, many: &str, en: &str) -> String {
    plural_en(n, one, few, many, en, &format!("{en}s"))
}

pub fn plural_en(n: i64, one: &str, few: &str, many: &str, en: &str, en_many: &str) -> String {
    if !ru() {
        return format!("{n} {}", if n == 1 { en } else { en_many });
    }
    let (m10, m100) = (n % 10, n % 100);
    let w = if m10 == 1 && m100 != 11 {
        one
    } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
        few
    } else {
        many
    };
    format!("{n} {w}")
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub fn now_s() -> i64 {
    now_ms() / 1000
}

pub fn int_strict(s: &str) -> Option<i64> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    ((1..=9).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

pub fn lines(s: &str) -> impl Iterator<Item = &str> {
    s.split('\n').flat_map(|l| l.strip_suffix('\r').unwrap_or(l).split('\r'))
}

pub fn str_of(o: &Obj, k: &str) -> String {
    o.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

pub fn text_of(o: &Obj, k: &str) -> Option<String> {
    o.get(k).and_then(Value::as_str).filter(|v| !v.trim().is_empty()).map(str::to_string)
}

pub fn num(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))
}

pub fn int_of(o: &Obj, k: &str, d: i64) -> i64 {
    match o.get(k) {
        Some(Value::String(s)) => int_strict(s.trim()).unwrap_or(d),
        Some(v) => num(v).unwrap_or(d),
        None => d,
    }
}

pub fn long_of(o: &Obj, k: &str) -> i64 {
    match o.get(k) {
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        Some(v) => num(v).unwrap_or(0),
        None => 0,
    }
}

pub fn bool_of(o: &Obj, k: &str, d: bool) -> bool {
    match o.get(k) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) if s.eq_ignore_ascii_case("true") => true,
        Some(Value::String(s)) if s.eq_ignore_ascii_case("false") => false,
        _ => d,
    }
}

pub fn key_of(o: &Obj, k: &str, allowed: &[&str], d: &str) -> String {
    let v = o.get(k).and_then(Value::as_str).unwrap_or_default();
    if allowed.contains(&v) { v } else { d }.to_string()
}

pub fn strings(v: Option<&Value>) -> Vec<String> {
    array(v).iter().filter_map(|x| x.as_str().filter(|s| !s.is_empty()).map(str::to_string)).collect()
}

pub fn array(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

pub fn object(v: Value) -> Obj {
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}

pub fn parse_object(s: &str) -> Option<Obj> {
    match serde_json::from_str(s) {
        Ok(Value::Object(o)) => Some(o),
        _ => None,
    }
}

pub fn uniq(l: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    l.into_iter().filter(|s| seen.insert(s.clone())).collect()
}

pub fn after<'a>(s: &'a str, d: &str) -> &'a str {
    s.split_once(d).map_or(s, |(_, r)| r)
}

pub fn before<'a>(s: &'a str, d: &str) -> &'a str {
    s.split_once(d).map_or(s, |(l, _)| l)
}

pub fn left(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn starts_ci(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| std::str::from_utf8(h).ok());
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out += &format!("%{b:02X}");
        }
    }
    out
}

const LAX: GeneralPurposeConfig =
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent).with_decode_allow_trailing_bits(true);
const STD: GeneralPurpose = GeneralPurpose::new(&base64::alphabet::STANDARD, LAX);
const URL: GeneralPurpose = GeneralPurpose::new(&base64::alphabet::URL_SAFE, LAX);

pub fn b64(data: &[u8]) -> String {
    STD.encode(data)
}

pub fn b64_url(data: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(data)
}

pub fn unb64(s: &str) -> Option<Vec<u8>> {
    STD.decode(s).ok()
}

pub fn unb64_url(s: &str) -> Option<Vec<u8>> {
    URL.decode(s).ok()
}

pub fn unb64_any(s: &str) -> Option<Vec<u8>> {
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    unb64(&compact).or_else(|| unb64_url(&compact))
}

pub fn gzip(data: &[u8]) -> Vec<u8> {
    let mut w = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = w.write_all(data);
    w.finish().unwrap_or_default()
}

fn limited(r: impl Read, limit: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    r.take(limit as u64 + 1).read_to_end(&mut out).ok()?;
    (out.len() <= limit).then_some(out)
}

pub fn gunzip(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    if data.starts_with(&[0x1f, 0x8b]) {
        limited(flate2::read::GzDecoder::new(data), limit)
    } else {
        limited(flate2::read::ZlibDecoder::new(data), limit)
    }
}

pub fn deflate_raw(data: &[u8]) -> Vec<u8> {
    let mut w = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    let _ = w.write_all(data);
    w.finish().unwrap_or_default()
}

pub fn inflate_raw(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    limited(flate2::read::DeflateDecoder::new(data), limit)
}

pub fn random_id(n: usize) -> String {
    let mut raw = [0u8; 16];
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut raw);
    let s: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    s[..n.min(32)].to_string()
}

pub fn host_of(url: &str) -> String {
    before(before(after(url, "://"), "/"), "?").to_string()
}

#[macro_export]
macro_rules! re {
    ($s:expr) => {{
        static RE: std::sync::OnceLock<regex_lite::Regex> = std::sync::OnceLock::new();
        RE.get_or_init(|| regex_lite::Regex::new($s).expect("regex"))
    }};
}

#[cfg(unix)]
pub fn local_time(s: i64) -> (i64, i64, i64, i64, i64, i64) {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&(s as libc::time_t), &mut tm) };
    (tm.tm_year as i64 + 1900, tm.tm_mon as i64 + 1, tm.tm_mday as i64, tm.tm_hour as i64, tm.tm_min as i64, tm.tm_sec as i64)
}

#[cfg(windows)]
pub fn local_time(s: i64) -> (i64, i64, i64, i64, i64, i64) {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let n = ((s + 11_644_473_600) * 10_000_000) as u64;
    let f = FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 };
    let mut l = unsafe { std::mem::zeroed() };
    let mut u = unsafe { std::mem::zeroed() };
    unsafe {
        FileTimeToSystemTime(&f, &mut u);
        SystemTimeToTzSpecificLocalTime(std::ptr::null(), &u, &mut l);
    }
    (l.wYear as i64, l.wMonth as i64, l.wDay as i64, l.wHour as i64, l.wMinute as i64, l.wSecond as i64)
}
