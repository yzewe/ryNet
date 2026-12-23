use serde_json::{Value, json};

use crate::re;
use crate::rules::{self, Part, Piece, piece};
use crate::util::*;

pub const MAX: usize = 12;
pub const MAX_NAME: usize = 24;
const ZONES: [&str; 7] = ["co", "com", "org", "net", "gov", "edu", "ac"];

pub struct Ready {
    pub key: &'static str,
    pub title: &'static str,
    pub host: &'static str,
    pub special: bool,
}

const fn ready(key: &'static str, title: &'static str, host: &'static str) -> Ready {
    Ready { key, title, host, special: false }
}

pub const READY: [Ready; 18] = [
    Ready { key: "chatgpt", title: "ChatGPT", host: "chatgpt.com", special: true },
    Ready { key: "claude", title: "Claude", host: "claude.ai", special: true },
    Ready { key: "gemini", title: "Gemini", host: "gemini.google.com", special: true },
    ready("perplexity", "Perplexity", "www.perplexity.ai"),
    ready("youtube", "YouTube", "www.youtube.com"),
    ready("netflix", "Netflix", "www.netflix.com"),
    ready("spotify", "Spotify", "open.spotify.com"),
    ready("tiktok", "TikTok", "www.tiktok.com"),
    ready("twitch", "Twitch", "www.twitch.tv"),
    ready("kinopoisk", "Кинопоиск", "www.kinopoisk.ru"),
    ready("telegram", "Telegram", "web.telegram.org"),
    ready("whatsapp", "WhatsApp", "web.whatsapp.com"),
    ready("instagram", "Instagram", "www.instagram.com"),
    ready("discord", "Discord", "discord.com"),
    ready("x", "X", "x.com"),
    ready("github", "GitHub", "github.com"),
    ready("steam", "Steam", "store.steampowered.com"),
    ready("notion", "Notion", "www.notion.com"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Service {
    pub key: String,
    pub name: String,
    pub url: String,
    pub icon: i64,
    pub deny: String,
}

pub fn of(key: &str) -> Option<&'static Ready> {
    READY.iter().find(|r| r.key == key)
}

pub fn with(p: &Piece) -> Option<&'static Ready> {
    READY.iter().find(|r| match p.part {
        Part::Category => p.value == r.category(),
        Part::Net => p.value == "geoip:telegram" && r.key == "telegram",
        _ => false,
    })
}

pub fn at(host: &str) -> Option<&'static Ready> {
    READY.iter().find(|r| {
        let own = if r.host.starts_with("gemini.") { r.host } else { site_of(r.host) };
        host.strip_suffix(own).is_some_and(|p| p.is_empty() || p.ends_with('.'))
    })
}

impl Ready {
    pub fn category(&self) -> &'static str {
        match self.key {
            "chatgpt" => "openai",
            "claude" => "anthropic",
            "gemini" => "google-gemini",
            "x" => "twitter",
            key => key,
        }
    }

    pub fn pieces(&self) -> Vec<Piece> {
        let mut out = vec![piece(Part::Category, self.category())];
        if self.key == "telegram" {
            out.push(piece(Part::Net, "geoip:telegram"));
        }
        out
    }
}

impl Service {
    pub fn known(key: &str) -> Service {
        Service { key: key.into(), ..Default::default() }
    }

    pub fn ready(&self) -> Option<&'static Ready> {
        of(&self.key)
    }

    pub fn host(&self) -> String {
        let h = self.ready().map_or_else(|| host_of(&self.url), |r| r.host.to_string());
        h.strip_prefix("www.").map(str::to_string).unwrap_or(h)
    }

    pub fn title(&self) -> String {
        match self.ready() {
            Some(r) => r.title.into(),
            None if self.name.trim().is_empty() => self.host(),
            None => self.name.clone(),
        }
    }

    pub fn query(&self) -> Value {
        let url = match self.ready() {
            Some(r) if r.special => String::new(),
            Some(r) => format!("https://{}/", r.host),
            None => self.url.clone(),
        };
        json!({"key": self.key, "url": url, "deny": self.deny})
    }
}

pub fn defaults() -> Vec<Service> {
    READY[..3].iter().map(|r| Service::known(r.key)).collect()
}

pub fn address(text: &str) -> Option<String> {
    let raw = text.trim();
    let raw = if raw.contains("://") { raw.to_string() } else { format!("https://{raw}") };
    let c = re!(r"(?i)^(https?)://([^/?#\s]+)([/?]\S*)?$").captures(&raw)?;
    let host = c[2].to_lowercase();
    if !re!(r"^(([\w-]+\.)+[^\W\d_][\w-]+|\d{1,3}(\.\d{1,3}){3})(:\d{1,5})?$").is_match(&host) && host.is_ascii() {
        return None;
    }
    let path = c.get(3).map_or("/", |m| m.as_str());
    let path = if path.starts_with('?') { format!("/{path}") } else { path.to_string() };
    Some(format!("{}://{}{path}", c[1].to_lowercase(), puny(&host)?))
}

pub fn puny(host: &str) -> Option<String> {
    if host.is_ascii() {
        return Some(host.into());
    }
    let labels: Option<Vec<String>> = host.split('.').map(|l| if l.is_ascii() { Some(l.into()) } else { encode(l) }).collect();
    let all = labels?;
    (all.len() > 1 && all.iter().all(|l: &String| !l.is_empty() && l.len() < 64)).then(|| all.join("."))
}

fn adapt(mut delta: u32, points: u32, first: bool) -> u32 {
    delta /= if first { 700 } else { 2 };
    delta += delta / points;
    let mut k = 0;
    while delta > 455 {
        delta /= 35;
        k += 36;
    }
    k + 36 * delta / (delta + 38)
}

fn threshold(k: u32, bias: u32) -> u32 {
    if k <= bias { 1 } else { (k - bias).min(26) }
}

fn encode(label: &str) -> Option<String> {
    if label.chars().any(|c| !c.is_alphanumeric() && c != '-') {
        return None;
    }
    let input: Vec<u32> = label.chars().map(|c| c as u32).collect();
    let mut out: String = label.chars().filter(char::is_ascii).collect();
    let basic = out.len() as u32;
    if basic > 0 {
        out.push('-');
    }
    let (mut n, mut delta, mut bias, mut done) = (128u32, 0u32, 72u32, basic);
    while (done as usize) < input.len() {
        let m = *input.iter().filter(|c| **c >= n).min()?;
        delta = delta.checked_add((m - n).checked_mul(done + 1)?)?;
        n = m;
        for c in &input {
            if *c < n {
                delta += 1;
            }
            if *c == n {
                let (mut q, mut k) = (delta, 36);
                loop {
                    let t = threshold(k, bias);
                    if q < t {
                        break;
                    }
                    out.push(digit(t + (q - t) % (36 - t)));
                    q = (q - t) / (36 - t);
                    k += 36;
                }
                out.push(digit(q));
                bias = adapt(delta, done + 1, done == basic);
                delta = 0;
                done += 1;
            }
        }
        delta += 1;
        n += 1;
    }
    Some(format!("xn--{out}"))
}

fn digit(d: u32) -> char {
    (if d < 26 { b'a' + d as u8 } else { b'0' + (d - 26) as u8 }) as char
}

fn decode(label: &str) -> Option<String> {
    let s = label.strip_prefix("xn--")?;
    let (basic, rest) = s.rsplit_once('-').unwrap_or(("", s));
    let mut out: Vec<char> = basic.chars().collect();
    let (mut n, mut i, mut bias) = (128u32, 0u32, 72u32);
    let mut rest = rest.bytes().peekable();
    while rest.peek().is_some() {
        let (was, mut w, mut k) = (i, 1u32, 36);
        loop {
            let c = rest.next()? as char;
            let d = (0..36).find(|d| digit(*d) == c)?;
            i = i.checked_add(d.checked_mul(w)?)?;
            let t = threshold(k, bias);
            if d < t {
                break;
            }
            w = w.checked_mul(36 - t)?;
            k += 36;
        }
        let len = out.len() as u32 + 1;
        bias = adapt(i - was, len, was == 0);
        n = n.checked_add(i / len)?;
        i %= len;
        out.insert(i as usize, char::from_u32(n)?);
        i += 1;
    }
    Some(out.into_iter().collect())
}

pub fn unicode(host: &str) -> String {
    host.split('.').map(|l| decode(l).unwrap_or_else(|| l.into())).collect::<Vec<_>>().join(".")
}

pub fn site_of(host: &str) -> &str {
    let labels: Vec<&str> = host.split('.').collect();
    let n = labels.len();
    if n < 3 || host.ends_with(|c: char| c.is_ascii_digit()) || host.contains(':') {
        return host;
    }
    let keep = if ZONES.contains(&labels[n - 2]) && labels[n - 1].len() == 2 { 3 } else { 2 };
    let skip: usize = labels[..n - keep].iter().map(|l| l.len() + 1).sum();
    &host[skip..]
}

pub fn name_of(url: &str) -> String {
    let host = host_of(url);
    let host = before(&host, ":");
    let host = host.strip_prefix("www.").unwrap_or(host);
    let mut labels: Vec<&str> = host.split('.').collect();
    labels.pop();
    if labels.is_empty() || host.ends_with(|c: char| c.is_ascii_digit()) {
        return host.into();
    }
    let mut label = labels[labels.len() - 1];
    if ZONES.contains(&label) && labels.len() > 1 {
        label = labels[labels.len() - 2];
    }
    let mut c = label.chars();
    left(&c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()), MAX_NAME)
}

pub fn to_json(list: &[Service]) -> Value {
    list.iter()
        .map(|s| match s.ready() {
            Some(_) => json!({"key": s.key}),
            None => json!({"key": s.key, "name": s.name, "url": s.url, "icon": s.icon, "deny": s.deny}),
        })
        .collect()
}

pub fn from_json(v: Option<&Value>) -> Vec<Service> {
    let Some(a) = v.and_then(Value::as_array) else { return defaults() };
    let mut out: Vec<Service> = Vec::new();
    for o in a.iter().filter_map(Value::as_object) {
        let key = str_of(o, "key");
        let s = if of(&key).is_some() {
            Service::known(&key)
        } else {
            let Some(url) = address(&str_of(o, "url")) else { continue };
            Service {
                key: if key.is_empty() { rules::new_id() } else { key },
                name: left(&str_of(o, "name"), MAX_NAME),
                url,
                icon: int_of(o, "icon", 0),
                deny: str_of(o, "deny"),
            }
        };
        if out.len() < MAX && !out.iter().any(|x| x.key == s.key) {
            out.push(s);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(address("Example.com").unwrap(), "https://example.com/");
        assert_eq!(address("http://a.b.ru/x?y=1").unwrap(), "http://a.b.ru/x?y=1");
        assert_eq!(address("пример.рф").unwrap(), "https://xn--e1afmkfd.xn--p1ai/");
        assert!(address("просто слово").is_none());
        assert!(address("localhost").is_none());
        assert!(address("ftp://a.com").is_none());
    }

    #[test]
    fn names() {
        assert_eq!(name_of("https://www.example.com/"), "Example");
        assert_eq!(name_of("https://shop.co.uk/"), "Shop");
        assert_eq!(name_of("https://1.2.3.4/"), "1.2.3.4");
    }

    #[test]
    fn hosts() {
        assert_eq!((unicode("xn--p1ai").as_str(), unicode("www.xn--e1afmkfd.xn--p1ai").as_str()), ("рф", "www.пример.рф"));
        assert_eq!((unicode("ts.net").as_str(), unicode("xn--b1a-").as_str()), ("ts.net", "b1a"));
        assert_eq!(
            (site_of("a.b.ozon.ru"), site_of("x.shop.co.uk"), site_of("10.0.0.1"), site_of("ya.ru")),
            ("ozon.ru", "shop.co.uk", "10.0.0.1", "ya.ru")
        );
        let key = |h: &str| at(h).map(|r| r.key);
        assert_eq!(
            (key("cdn.chatgpt.com"), key("gemini.google.com"), key("google.com"), key("netx.com")),
            (Some("chatgpt"), Some("gemini"), None, None)
        );
    }

    #[test]
    fn round_trip() {
        let list = vec![
            Service::known("steam"),
            Service { key: "k1".into(), name: "Мой".into(), url: "https://a.com/".into(), icon: 3, deny: "нет".into() },
        ];
        assert_eq!(from_json(Some(&to_json(&list))), list);
        assert_eq!(from_json(None).len(), 3);
        assert!(from_json(Some(&json!([]))).is_empty());
    }
}
