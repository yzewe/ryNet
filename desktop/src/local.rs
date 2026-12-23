use serde_json::{Value, json};

use crate::model::Sub;
use crate::util::*;

pub const ID: &str = "local";
pub const URL: &str = "rynet:local";

const SCHEMES: [&str; 18] = [
    "vless",
    "vmess",
    "trojan",
    "ss",
    "hysteria2",
    "hy2",
    "hysteria",
    "tuic",
    "wireguard",
    "wg",
    "socks",
    "socks4",
    "socks4a",
    "socks5",
    "socks5h",
    "http-proxy",
    "https-proxy",
    "anytls",
];

fn scheme(line: &str) -> String {
    line.trim().split_once("://").map_or(String::new(), |(s, _)| s.to_lowercase())
}

fn known(line: &str) -> bool {
    SCHEMES.contains(&scheme(line).as_str())
}

fn links(text: &str) -> Vec<String> {
    let t = text.trim();
    let plain =
        if t.contains("://") { t.to_string() } else { unb64_any(t).map(|d| String::from_utf8_lossy(&d).into_owned()).unwrap_or_default() };
    lines(&plain).map(str::trim).filter(|l| known(l)).map(str::to_string).collect()
}

fn structured(t: &str) -> bool {
    t.starts_with(['[', '{'])
}

fn parse(text: &str) -> Result<Vec<Value>, String> {
    let s = text.trim();
    if !structured(s) {
        return Ok(links(s).into_iter().map(Value::String).collect());
    }
    match serde_json::from_str(s) {
        Ok(Value::Array(a)) => Ok(a.into_iter().filter(|v| v.is_string() || v.is_object()).collect()),
        Ok(v) => Ok(vec![v]),
        Err(e) => Err(format!("{}: {e}", t("Конфиг не читается", "Can't read the config"))),
    }
}

fn key(v: &Value) -> String {
    match v {
        Value::Object(o) => {
            let mut o = o.clone();
            o.remove("remarks");
            Value::Object(o).to_string()
        }
        v => before(v.as_str().unwrap_or_default(), "#").to_string(),
    }
}

pub fn title() -> String {
    t("Свои серверы", "My servers")
}

pub fn sub() -> Sub {
    Sub { id: ID.into(), url: URL.into(), title: Some(title()), updated: now_s(), ..Default::default() }
}

pub fn server_input(text: &str) -> String {
    if structured(text.trim()) {
        return text.to_string();
    }
    let fix = |line: &str| {
        let t = line.trim();
        let p = scheme(t);
        if p == "http" || p == "https" { format!("{p}-proxy{}", &t[p.len()..]) } else { line.to_string() }
    };
    text.split('\n').map(fix).collect::<Vec<_>>().join("\n")
}

pub fn is_servers(text: &str) -> bool {
    let t = text.trim();
    if structured(t) {
        return true;
    }
    match lines(t).map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')) {
        Some(first) if first.contains("://") => known(first),
        Some(_) => !links(t).is_empty(),
        None => false,
    }
}

fn entries(body: &str) -> Vec<Value> {
    serde_json::from_str(body).unwrap_or_default()
}

pub fn merge(body: &str, text: &str) -> Result<String, String> {
    let found = parse(text)?;
    if found.is_empty() {
        return Err(t("Не похоже на ссылку на сервер или конфиг", "This doesn't look like a server link or config"));
    }
    let mut all = entries(body);
    for e in found {
        let k = key(&e);
        match all.iter_mut().find(|x| key(x) == k) {
            Some(x) => *x = e,
            None => all.push(e),
        }
    }
    Ok(Value::Array(all).to_string())
}

pub fn preview(text: &str) -> Vec<String> {
    let label = |e: Value| {
        let n = name(&e).unwrap_or_default().trim().to_string();
        let n = if n.is_empty() { host(e.as_str().unwrap_or_default()) } else { n };
        if n.is_empty() { t("сервер без названия", "unnamed server") } else { n }
    };
    parse(text).unwrap_or_default().into_iter().map(label).collect()
}

fn host(link: &str) -> String {
    let h = host_of(before(link, "#"));
    let h = h.rsplit_once('@').map_or(h.as_str(), |(_, r)| r);
    match h.strip_prefix('[') {
        Some(v6) => before(v6, "]").to_string(),
        None => before(h, ":").to_string(),
    }
}

fn vmess(link: &str) -> Option<Obj> {
    if !starts_ci(link, "vmess://") || link.contains('@') {
        return None;
    }
    let raw = unb64_any(link[8..].trim()).unwrap_or_default();
    Some(parse_object(&String::from_utf8_lossy(&raw)).unwrap_or_default())
}

pub fn name(entry: &Value) -> Option<String> {
    if let Value::Object(o) = entry {
        return Some(str_of(o, "remarks")).filter(|r| !r.is_empty());
    }
    let link = entry.as_str()?;
    if let Some(o) = vmess(link) {
        return (!o.is_empty()).then(|| str_of(&o, "ps"));
    }
    let (_, frag) = link.split_once('#')?;
    let frag = before(frag, "?serverDescription=");
    (!frag.is_empty()).then(|| percent_decode(frag))
}

fn find(all: &[Value], remarks: &str) -> Option<usize> {
    all.iter().position(|e| name(e).is_some_and(|n| n.trim() == remarks.trim()))
}

pub fn without(body: &str, remarks: &str) -> Option<String> {
    let mut all = entries(body);
    let Some(at) = find(&all, remarks) else { return Some(body.to_string()) };
    all.remove(at);
    (!all.is_empty()).then(|| Value::Array(all).to_string())
}

pub fn renamed(body: &str, remarks: &str, name: &str) -> String {
    let mut all = entries(body);
    if let Some(at) = find(&all, remarks) {
        match &mut all[at] {
            Value::Object(o) => {
                o.insert("remarks".into(), json!(name));
            }
            v => {
                let link = v.as_str().unwrap_or_default();
                *v = json!(match vmess(link) {
                    Some(mut o) => {
                        o.insert("ps".into(), json!(name));
                        format!("vmess://{}", b64(Value::Object(o).to_string().as_bytes()))
                    }
                    None => {
                        let (base, frag) = link.split_once('#').unwrap_or((link, ""));
                        let desc = frag.find("?serverDescription=").map_or("", |i| &frag[i..]);
                        format!("{base}#{}{desc}", percent_encode(name))
                    }
                });
            }
        }
    }
    Value::Array(all).to_string()
}

pub enum Incoming {
    Servers(String),
    Sub { url: String, name: String },
}

pub fn deep_link(link: &str) -> Option<Incoming> {
    let raw = link.trim();
    if !starts_ci(raw, "rynet://") {
        return None;
    }
    let rest = &raw[8..];
    let host = before(before(rest, "/"), "?");
    if !["add", "import", "install-config", "install-sub", "sub", "subscription"].contains(&host.to_lowercase().as_str()) {
        return None;
    }
    let after = &rest[host.len()..];
    let after = after.strip_prefix('/').unwrap_or(after);
    let mut params = std::collections::HashMap::new();
    if let Some(q) = after.strip_prefix('?') {
        for (k, v) in q.split('&').filter_map(|kv| kv.split_once('=')).filter(|(k, _)| !k.is_empty()) {
            params.insert(k.to_lowercase(), percent_decode(v));
        }
    }
    let param = |keys: &[&str]| keys.iter().find_map(|k| params.get(*k)).cloned().unwrap_or_default();
    let name = param(&["name", "title"]).trim().to_string();
    let mut payload = param(&["url", "link", "config"]);
    if payload.is_empty() && !after.trim().is_empty() && !after.starts_with('?') {
        payload = if after.contains("://") { after.to_string() } else { percent_decode(after) };
    }
    let mut value = payload.trim().to_string();
    if value.is_empty() {
        return None;
    }
    if !value.contains("://")
        && let Some(d) = unb64_any(&value)
    {
        let d = String::from_utf8_lossy(&d).into_owned();
        if d.contains("://") {
            value = d;
        }
    }
    if is_servers(&value) {
        return Some(Incoming::Servers(value));
    }
    if !starts_ci(&value, "http://") && !starts_ci(&value, "https://") {
        return None;
    }
    let (url, frag) = value.split_once('#').unwrap_or((&value, ""));
    Some(Incoming::Sub { url: url.to_string(), name: if name.is_empty() { percent_decode(frag) } else { name } })
}
