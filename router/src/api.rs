use std::{rc::Rc, sync::Arc, time::Duration};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Semaphore,
};
use tracing::{info, warn};

use crate::{
    control::Controller,
    plan::{DIRECT, Kind, REJECT},
};

const IDLE: Duration = Duration::from_secs(30);
const WAITING: usize = 12;
const PACK: usize = 8 << 10;
const WRONG: Duration = Duration::from_millis(400);

struct Client {
    sock: TcpStream,
    keep: bool,
    gzip: bool,
}

impl Client {
    async fn send(&mut self, head: &str, body: &[u8]) {
        let mut out = Vec::with_capacity(head.len() + body.len() + 32);
        out.extend_from_slice(head.as_bytes());
        out.extend_from_slice(if self.keep { b"Connection: keep-alive\r\n\r\n" } else { b"Connection: close\r\n\r\n" });
        out.extend_from_slice(body);
        if self.sock.write_all(&out).await.is_err() {
            self.keep = false;
        }
    }
}

struct Request {
    method: String,
    path: String,
    keep: bool,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn decode(s: &str, plus: bool) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                Ok(v) => {
                    out.push(v);
                    i += 3;
                    continue;
                }
                Err(_) => out.push(b'%'),
            },
            b'+' if plus => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

async fn read(s: &mut TcpStream, buf: &mut Vec<u8>, wait: Duration) -> Option<Request> {
    let mut tmp = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > 16 << 10 {
            return None;
        }
        let limit = if buf.is_empty() { wait } else { Duration::from_secs(10) };
        let n = tokio::time::timeout(limit, s.read(&mut tmp)).await.ok()?.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = std::str::from_utf8(&buf[..head_end]).ok()?.to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let target = first.next()?.to_string();
    let modern = first.next() == Some("HTTP/1.1");
    let headers: Vec<(String, String)> =
        lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
    let len: usize = headers.iter().find(|(k, _)| k == "content-length").and_then(|(_, v)| v.parse().ok()).unwrap_or(0);
    if len > 1 << 20 {
        return None;
    }
    let end = head_end + 4 + len;
    while buf.len() < end {
        let n = tokio::time::timeout(Duration::from_secs(10), s.read(&mut tmp)).await.ok()?.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let body = buf[head_end + 4..end].to_vec();
    buf.drain(..end);
    let keep = modern && !headers.iter().any(|(k, v)| k == "connection" && v.to_ascii_lowercase().contains("close"));
    let (path, q) = target.split_once('?').unwrap_or((&target, ""));
    let query = q
        .split('&')
        .filter(|x| !x.is_empty())
        .map(|kv| {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            (decode(k, true), decode(v, true))
        })
        .collect();
    Some(Request { method, path: path.to_string(), keep, query, headers, body })
}

fn header<'a>(r: &'a Request, k: &str) -> Option<&'a str> {
    r.headers.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
}

fn q<'a>(r: &'a Request, k: &str) -> Option<&'a str> {
    r.query.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
}

fn pack(body: &[u8]) -> Option<Vec<u8>> {
    use std::io::Write;
    let mut z = flate2::write::GzEncoder::new(Vec::with_capacity(body.len() / 4), flate2::Compression::fast());
    z.write_all(body).ok()?;
    z.finish().ok()
}

async fn reply(s: &mut Client, code: u16, body: &Value) {
    let text = if body.is_null() { String::new() } else { body.to_string() };
    let reason = match code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        408 => "Request Timeout",
        _ => "Error",
    };
    let packed = if s.gzip && text.len() >= PACK { pack(text.as_bytes()) } else { None };
    let bytes = packed.as_deref().unwrap_or(text.as_bytes());
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nCache-Control: no-store\r\n{}Content-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Authorization, Content-Type\r\nAccess-Control-Allow-Methods: GET, PUT, PATCH, DELETE, OPTIONS\r\n",
        if packed.is_some() { "Content-Encoding: gzip\r\n" } else { "" },
        bytes.len()
    );
    s.send(&head, bytes).await;
}

fn err(m: impl std::fmt::Display) -> Value {
    json!({ "message": m.to_string() })
}

fn history(c: &Controller, leaf: &str, url: &str) -> Value {
    let h = c.health_of(leaf, url).unwrap_or_default();
    Value::Array(h.history.iter().map(|(t, d)| json!({"time": t, "delay": d})).collect())
}

fn proxy_json(c: &Controller, name: &str) -> Option<Value> {
    let l = c.loaded();
    if name == DIRECT || name == REJECT {
        return Some(json!({"name": name, "type": if name == DIRECT { "Direct" } else { "Reject" }, "udp": true, "history": []}));
    }
    if let Some(g) = l.cfg.group(name) {
        return Some(json!({
            "name": name,
            "type": g.kind.name(),
            "now": c.now(name),
            "all": l.members.get(name).cloned().unwrap_or_default(),
            "testUrl": g.url,
            "fixed": if g.kind == Kind::Select { Value::Null } else { c.selected.borrow().get(name).map_or(Value::Null, |s| json!(s)) },
            "udp": true,
            "history": [],
        }));
    }
    let n = l.nodes.iter().find(|n| n.name == name)?;
    let url = l
        .cfg
        .groups
        .iter()
        .find(|g| l.members.get(&g.name).is_some_and(|m| m.iter().any(|x| x == name)))
        .map_or("https://www.gstatic.com/generate_204".to_string(), |g| g.url.clone());
    let kind = match n.kind.as_str() {
        "vless" => "Vless",
        "hysteria" | "hysteria2" => "Hysteria2",
        "trojan" => "Trojan",
        "vmess" => "Vmess",
        "shadowsocks" => "Shadowsocks",
        other => other,
    };
    Some(json!({"name": name, "type": kind, "udp": true, "provider": n.source, "history": history(c, name, &url)}))
}

fn proxies(c: &Controller) -> Value {
    let l = c.loaded();
    let mut m = serde_json::Map::new();
    for n in [DIRECT, REJECT]
        .into_iter()
        .map(str::to_owned)
        .chain(l.nodes.iter().map(|n| n.name.clone()))
        .chain(l.cfg.groups.iter().map(|g| g.name.clone()))
    {
        if let Some(v) = proxy_json(c, &n) {
            m.insert(n, v);
        }
    }
    json!({ "proxies": m })
}

fn segments(path: &str) -> Vec<String> {
    path.split('/').filter(|s| !s.is_empty()).map(|x| decode(x, false)).collect()
}

async fn delay(c: &Rc<Controller>, leaf: &str, url: &str, timeout: Duration) -> Option<Duration> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let l = c.loaded();
    c.spawn_probe(&l, leaf.to_string(), url.to_string(), timeout, Some(tx));
    rx.await.ok().flatten()
}

fn traffic(tun: &str) -> (u64, u64) {
    let rd = |k: &str| {
        std::fs::read_to_string(format!("/sys/class/net/{tun}/statistics/{k}")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
    };
    (rd("rx_bytes"), rd("tx_bytes"))
}

fn memory() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()))
        .map_or(0, |kb| kb * 1024)
}

async fn stream_traffic(s: &mut Client, tun: &str) {
    s.keep = false;
    let s = &mut s.sock;
    let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n";
    if s.write_all(head.as_bytes()).await.is_err() {
        return;
    }
    let (mut up, mut down) = traffic(tun);
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let (u, d) = traffic(tun);
        let line = format!("{}\n", json!({"up": u.saturating_sub(up), "down": d.saturating_sub(down)}));
        (up, down) = (u, d);
        if s.write_all(format!("{:x}\r\n{line}\r\n", line.len()).as_bytes()).await.is_err() {
            return;
        }
    }
}

async fn raw(s: &mut Client, r: &Request, f: &crate::ui::File) {
    let tag = format!("\"{}\"", crate::ui::BUILD.trim());
    let cache = if f.immutable { "public, max-age=31536000, immutable" } else { "no-cache" };
    if header(r, "if-none-match").is_some_and(|t| t.split(',').any(|t| t.trim().trim_start_matches("W/") == tag)) {
        return s.send(&format!("HTTP/1.1 304 Not Modified\r\nETag: {tag}\r\nCache-Control: {cache}\r\n"), &[]).await;
    }
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\n{}ETag: {tag}\r\nCache-Control: {cache}\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n",
        f.kind,
        f.body.len(),
        if f.gzip { "Content-Encoding: gzip\r\n" } else { "" },
    );
    s.send(&head, f.body).await;
}

async fn redirect(s: &mut Client, to: &str) {
    s.send(&format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\n"), &[]).await;
}

fn goes(cond: &Value, geo: &rv_rules::GeoData, host: &str) -> bool {
    let mut rule = json!({"type": "field", "outboundTag": "hit"});
    for (k, v) in cond.as_object().into_iter().flatten() {
        rule[k] = v.clone();
    }
    let ip = host.parse().ok();
    let ctx = rv_rules::RouteCtx::new(ip.is_none().then_some(host), ip, 443, rv_rules::Network::Tcp);
    rv_rules::Router::new(&json!({"rules": [rule]}), geo).is_ok_and(|r| r.route(&ctx) != rv_rules::Decision::Default)
}

fn in_list(geo: &rv_rules::GeoData, name: &str, host: &str) -> bool {
    let key = rv_rules::mihomo::rule_set_key(&format!("rynet-provider://{name}"));
    if host.parse::<std::net::IpAddr>().is_ok() {
        geo.geoip.contains_key(&key) && goes(&json!({"ip": [format!("geoip:{key}")]}), geo, host)
    } else {
        geo.has_site(&key) && goes(&json!({"domain": [format!("geosite:{key}")]}), geo, host)
    }
}

fn matched_rule(
    l: &crate::control::Loaded,
    host: &str,
    is_ip: bool,
    kind: &str,
    group: Option<&str>,
    last: Option<&str>,
) -> Option<String> {
    let same = |t: &str| match kind {
        "direct" => t == DIRECT,
        "block" => t == REJECT,
        _ => group == Some(t) || last == Some(t),
    };
    for rule in &l.cfg.rules {
        let p: Vec<&str> = rule.split(',').map(str::trim).collect();
        let (Some(t), Some(target)) = (p.first(), p.iter().rfind(|x| !x.eq_ignore_ascii_case("no-resolve"))) else { continue };
        let arg = p.get(1).copied().unwrap_or("").to_ascii_lowercase();
        let hit = match t.to_ascii_uppercase().as_str() {
            "DOMAIN" => !is_ip && host == arg,
            "DOMAIN-SUFFIX" => !is_ip && (host == arg || host.ends_with(&format!(".{arg}"))),
            "DOMAIN-KEYWORD" => !is_ip && host.contains(&arg),
            "MATCH" | "FINAL" => same(target),
            "RULE-SET" => {
                let list = l.cfg.providers.iter().find(|p| p.name.eq_ignore_ascii_case(&arg));
                same(target) && list.is_some_and(|p| in_list(&l.config.geo, &p.name, host))
            }
            "GEOSITE" => !is_ip && same(target),
            "IP-CIDR" | "IP-CIDR6" => is_ip && same(target) && goes(&json!({"ip": [arg]}), &l.config.geo, host),
            "GEOIP" => is_ip && same(target),
            _ => false,
        };
        if hit {
            return Some(rule.clone());
        }
    }
    None
}

fn through(
    c: &Controller,
    l: &crate::control::Loaded,
    kind: &'static str,
    group: Option<&str>,
    last: Option<String>,
) -> (&'static str, Option<String>) {
    let node = |t: &String| l.nodes.iter().any(|n| &n.name == t);
    let Some(g) = group else { return (kind, last.filter(node)) };
    if l.cfg.group(g).is_some_and(|g| g.sticky) {
        return (kind, None);
    }
    match c.leaf(g) {
        Some(t) if t == DIRECT => ("direct", None),
        Some(t) if t == REJECT => ("block", None),
        t => (kind, t.filter(node)),
    }
}

fn route(c: &Controller, raw: &str) -> Value {
    let l = c.loaded();
    let mut host = raw.trim();
    if let Some((_, rest)) = host.split_once("://") {
        host = rest;
    }
    let host = host.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    let host = if host.starts_with('[') {
        host.trim_start_matches('[').split(']').next().unwrap_or("")
    } else {
        host.rsplit_once(':').filter(|(_, p)| p.parse::<u16>().is_ok()).map_or(host, |(h, _)| h)
    };
    let host = host.trim_end_matches('.').to_lowercase();
    let ip: Option<std::net::IpAddr> = host.parse().ok();
    let ascii = if ip.is_some() { host.clone() } else { crate::idna::to_ascii(&host).unwrap_or_else(|| host.clone()) };
    let ctx = rv_rules::RouteCtx::new(ip.is_none().then_some(ascii.as_str()), ip, 443, rv_rules::Network::Tcp);
    let (kind, group, last) = l.engine.explain(&ctx);
    let rule = matched_rule(&l, &ascii, ip.is_some(), kind, group.as_deref(), last.as_deref());
    let (kind, server) = through(c, &l, kind, group.as_deref(), last);
    json!({"host": host, "kind": kind, "group": group, "server": server, "rule": rule})
}

fn status(c: &Controller) -> Value {
    let l = c.loaded();
    let (ok, why) = c.healthy();
    let (cpu, threads) = proc_stat();
    let (rx, tx) = traffic(&c.tun);
    let sel = c.selected.borrow();
    let groups: Vec<Value> = l
        .cfg
        .groups
        .iter()
        .map(|g| {
            json!({
                "name": g.name, "type": g.kind.name(), "now": c.now(&g.name),
                "fixed": if g.kind == Kind::Select { Value::Null } else { sel.get(&g.name).map_or(Value::Null, |s| json!(s)) },
                "all": l.members.get(&g.name).cloned().unwrap_or_default(),
            })
        })
        .collect();
    json!({
        "version": env!("CARGO_PKG_VERSION"), "ok": ok, "reason": why, "uptime": c.started.elapsed().as_secs(),
        "servers": l.nodes.len(), "rules": l.rule_count, "groups": groups,
        "connections": {"tcp": rv_stats::get(rv_stats::Slot::TcpActive), "udp": rv_stats::get(rv_stats::Slot::UdpActive)},
        "memory": memory(), "heap": crate::heap::live().0, "cpuSeconds": cpu, "threads": threads, "cores": std::thread::available_parallelism().map_or(1, |n| n.get()),
        "traffic": {"up": rx, "down": tx},
        "errors": c.errors().into_iter().map(|(k, e)| json!({"source": k, "error": e})).collect::<Vec<_>>(),
        "warnings": l.warnings,
        "api": l.cfg.api.as_ref().map(|a| a.listen.to_string()),
    })
}

fn flows(c: &Controller) -> Value {
    let l = c.loaded();
    let mut rows = rv_core::traffic::snapshot();
    for r in rows.as_array_mut().into_iter().flatten() {
        let host = r["host"].as_str().unwrap_or_default().to_string();
        let to = r["to"].as_str().unwrap_or_default().to_string();
        let ip = host.parse().ok();
        let (kind, group, last) =
            l.engine.explain(&rv_rules::RouteCtx::new(ip.is_none().then_some(host.as_str()), ip, 443, rv_rules::Network::Tcp));
        let (kind, server) = through(c, &l, kind, group.as_deref(), last);
        let known = to == kind && to == "proxy";
        *r = json!({"host": host, "to": to, "group": group.filter(|_| known), "server": server.filter(|_| known), "bytes": r["bytes"], "ago": r["ago"], "live": r["live"]});
    }
    json!({ "flows": rows })
}

fn state(c: &Controller, known: Option<&str>) -> Value {
    use std::hash::{Hash, Hasher};
    let l = c.loaded();
    let servers: Vec<Value> = l.nodes.iter().filter_map(|n| proxy_json(c, &n.name)).collect();
    let age = |dir: &str, name: &str| crate::fetch::age(&l.cfg.cache, dir, name).map(|a| a.as_secs());
    let subs: serde_json::Map<String, Value> =
        l.cfg.subscriptions.iter().map(|s| (s.name.clone(), json!({"updatedAgoSeconds": age("subs", &s.name)}))).collect();
    let lists: serde_json::Map<String, Value> = l
        .cfg
        .providers
        .iter()
        .map(|p| (p.name.clone(), json!({"behavior": p.behavior, "updatedAgoSeconds": age("rules", &p.name)})))
        .collect();
    let text = std::fs::read_to_string(&c.path).unwrap_or_default();
    let mut h = std::hash::DefaultHasher::new();
    text.hash(&mut h);
    let hash = format!("{:016x}", h.finish());
    let config = if known == Some(hash.as_str()) { Value::Null } else { Value::String(text) };
    json!({"status": status(c), "servers": servers, "subs": subs, "lists": lists, "hash": hash, "config": config})
}

async fn handle(c: Rc<Controller>, sock: TcpStream, local: bool, waiting: Arc<Semaphore>) {
    let _ = sock.set_nodelay(true);
    let mut s = Client { sock, keep: false, gzip: false };
    let (mut buf, mut wait, mut slot) = (Vec::with_capacity(1024), Duration::from_secs(10), None);
    while let Some(r) = read(&mut s.sock, &mut buf, wait).await {
        if r.keep && slot.is_none() && r.path != "/" && r.path != "/healthz" {
            slot = waiting.clone().try_acquire_owned().ok();
        }
        s.keep = r.keep && slot.is_some();
        s.gzip = header(&r, "accept-encoding").is_some_and(|v| v.contains("gzip"));
        answer(&c, &mut s, &r, local).await;
        if !s.keep {
            return;
        }
        wait = IDLE;
    }
}

async fn first_password(c: &Rc<Controller>, s: &mut Client, r: &Request) {
    if r.method != "POST" || r.path != "/setup" {
        return reply(s, 401, &json!({"message": "no password yet", "setup": true})).await;
    }
    if !crate::setup::trusted(header(r, "host"), header(r, "origin")) {
        return reply(s, 400, &err("open the panel by its IP address")).await;
    }
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    match c.first_password(body.get("password").and_then(Value::as_str).unwrap_or("")).await {
        Ok(()) => reply(s, 204, &Value::Null).await,
        Err(e) => reply(s, 400, &err(format!("{e:#}"))).await,
    }
}

async fn answer(c: &Rc<Controller>, s: &mut Client, r: &Request, local: bool) {
    if r.method == "OPTIONS" {
        return reply(s, 204, &Value::Null).await;
    }
    if r.method == "GET" {
        if r.path == "/ui" {
            return redirect(s, "/ui/").await;
        }
        if let Some(name) = r.path.strip_prefix("/ui/") {
            return match crate::ui::file(name) {
                Some(f) => raw(s, r, &f).await,
                None => reply(s, 404, &err("resource not found")).await,
            };
        }
        let browser = r.headers.iter().any(|(k, v)| k == "accept" && v.contains("text/html"));
        if r.path == "/" && browser {
            return redirect(s, "/ui/").await;
        }
    }
    if r.method == "GET" && (r.path == "/" || r.path == "/healthz") {
        let (ok, why) = c.healthy();
        return reply(s, if ok { 200 } else { 503 }, &json!({"hello": "rynet-router", "ok": ok, "reason": why})).await;
    }
    let secret = c.loaded().cfg.api.as_ref().map_or(String::new(), |a| a.secret.clone());
    if !secret.is_empty() {
        let bearer = header(r, "authorization").map(|v| v.strip_prefix("Bearer ").unwrap_or(v).to_string());
        let token = bearer.or_else(|| q(r, "token").map(str::to_owned));
        if !token.as_deref().is_some_and(|t| crate::setup::same(t, &secret)) {
            if token.is_some_and(|t| !t.is_empty()) {
                tokio::time::sleep(WRONG).await;
            }
            return reply(s, 401, &err("Unauthorized")).await;
        }
    } else if !local {
        return first_password(c, s, r).await;
    }
    let seg = segments(&r.path);
    let seg: Vec<&str> = seg.iter().map(String::as_str).collect();
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let timeout = Duration::from_millis(q(r, "timeout").and_then(|t| t.parse().ok()).unwrap_or(5000).clamp(100, 30000));
    match (r.method.as_str(), seg.as_slice()) {
        ("GET", ["version"]) => reply(s, 200, &json!({"version": concat!("rynet-router ", env!("CARGO_PKG_VERSION")), "meta": true})).await,
        ("GET", ["proxies"]) => reply(s, 200, &proxies(c)).await,
        ("GET", ["proxies", name]) => match proxy_json(c, name) {
            Some(v) => reply(s, 200, &v).await,
            None => reply(s, 404, &err("resource not found")).await,
        },
        ("PUT", ["proxies", group]) => {
            let Some(name) = body.get("name").and_then(Value::as_str) else { return reply(s, 400, &err("body must be {\"name\": ...}")).await };
            match c.select(group, Some(name)) {
                Ok(()) => reply(s, 204, &Value::Null).await,
                Err(e) => reply(s, 400, &err(e)).await,
            }
        }
        ("DELETE", ["proxies", group]) => match c.select(group, None) {
            Ok(()) => reply(s, 204, &Value::Null).await,
            Err(e) => reply(s, 400, &err(e)).await,
        },
        ("GET", ["proxies", name, "delay"]) | ("GET", ["group", name, "delay"]) => {
            let l = c.loaded();
            let group = seg[0] == "group" || l.cfg.group(name).is_some();
            let url = q(r, "url").map(str::to_owned).or_else(|| l.cfg.group(name).map(|g| g.url.clone())).unwrap_or_else(|| "https://www.gstatic.com/generate_204".into());
            if group {
                let mut leaves = Vec::new();
                crate::plan::leaves(name, &l.members, &mut Vec::new(), &mut leaves);
                if l.cfg.group(name).is_none() {
                    return reply(s, 404, &err("resource not found")).await;
                }
                let tests: Vec<_> = leaves.iter().filter(|x| *x != DIRECT && *x != REJECT).map(|leaf| {
                    let (c, leaf, url) = (c.clone(), leaf.clone(), url.clone());
                    async move { let d = delay(&c, &leaf, &url, timeout).await; (leaf, d) }
                }).collect();
                let mut out = serde_json::Map::new();
                for t in tests {
                    let (leaf, d) = t.await;
                    if let Some(d) = d {
                        out.insert(leaf, json!(d.as_millis() as u64));
                    }
                }
                c.recompute(true);
                reply(s, 200, &Value::Object(out)).await
            } else if l.nodes.iter().any(|n| n.name == *name) {
                match delay(c, name, &url, timeout).await {
                    Some(d) => {
                        c.recompute(true);
                        reply(s, 200, &json!({"delay": d.as_millis() as u64})).await
                    }
                    None => reply(s, 408, &err("Timeout")).await,
                }
            } else {
                reply(s, 404, &err("resource not found")).await
            }
        }
        ("GET", ["providers", "proxies"]) => {
            let l = c.loaded();
            let mut m = serde_json::Map::new();
            for sub in &l.cfg.subscriptions {
                let list: Vec<Value> = l.nodes.iter().filter(|n| n.source == sub.name).filter_map(|n| proxy_json(c, &n.name)).collect();
                let updated = crate::fetch::age(&l.cfg.cache, "subs", &sub.name).map(|a| a.as_secs());
                m.insert(sub.name.clone(), json!({"name": sub.name, "type": "Proxy", "vehicleType": "HTTP", "proxies": list, "updatedAgoSeconds": updated}));
            }
            reply(s, 200, &json!({"providers": m})).await
        }
        ("GET", ["providers", "rules"]) => {
            let l = c.loaded();
            let mut m = serde_json::Map::new();
            for p in &l.cfg.providers {
                let updated = crate::fetch::age(&l.cfg.cache, "rules", &p.name).map(|a| a.as_secs());
                m.insert(p.name.clone(), json!({"name": p.name, "type": "Rule", "vehicleType": "HTTP", "behavior": p.behavior, "format": p.format, "updatedAgoSeconds": updated}));
            }
            reply(s, 200, &json!({"providers": m})).await
        }
        ("PUT", ["providers", "proxies" | "rules", _]) | ("POST", ["update"]) => match c.update_now().await {
            Ok(changed) => reply(s, 200, &json!({"changed": changed, "errors": c.errors().into_iter().map(|(k, e)| json!({"source": k, "error": e})).collect::<Vec<_>>()})).await,
            Err(e) => reply(s, 400, &err(format!("{e:#}"))).await,
        },
        ("PUT", ["configs"]) | ("POST", ["reload"]) => match c.reload(true).await {
            Ok(()) => reply(s, 204, &Value::Null).await,
            Err(e) => reply(s, 400, &err(format!("{e:#}"))).await,
        },
        ("GET", ["configs"]) => reply(s, 200, &json!({"mode": "rule", "tun": {"enable": true, "device": c.tun}, "rynet": c.snapshot()})).await,
        ("GET", ["rules"]) => {
            let l = c.loaded();
            let rules: Vec<Value> = l.cfg.rules.iter().map(|r| {
                let p: Vec<&str> = r.split(',').collect();
                json!({"type": p.first(), "payload": if p.len() > 2 { p[1..p.len() - 1].join(",") } else { String::new() }, "proxy": p.last()})
            }).collect();
            reply(s, 200, &json!({"rules": rules})).await
        }
        ("GET", ["metrics"]) => {
            let body = metrics(c);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain; version=0.0.4\r\nContent-Length: {}\r\n", body.len());
            s.send(&head, body.as_bytes()).await;
        }
        ("GET", ["state"]) => reply(s, 200, &state(c, q(r, "config"))).await,
        ("GET", ["flows"]) => reply(s, 200, &flows(c)).await,
        ("GET", ["status"]) => reply(s, 200, &status(c)).await,
        ("GET", ["route"]) => reply(s, 200, &route(c, q(r, "host").unwrap_or(""))).await,
        ("GET", ["logs"]) => reply(s, 200, &crate::logbuf::since(q(r, "after").and_then(|a| a.parse().ok()).unwrap_or(0))).await,
        ("GET", ["config"]) => match std::fs::read_to_string(&c.path) {
            Ok(text) => reply(s, 200, &json!({"path": c.path, "text": text})).await,
            Err(e) => reply(s, 400, &err(e)).await,
        },
        ("PUT", ["config"]) => {
            let Some(text) = body.get("text").and_then(Value::as_str) else { return reply(s, 400, &err("body must be {\"text\": ...}")).await };
            match c.write_config(text).await {
                Ok(()) => reply(s, 200, &json!({"ok": true, "rynet": c.snapshot()})).await,
                Err(e) => reply(s, 400, &err(format!("{e:#}"))).await,
            }
        }
        ("GET", ["memory"]) => reply(s, 200, &json!({"inuse": memory(), "oslimit": 0})).await,
        ("GET", ["traffic"]) => stream_traffic(s, &c.tun).await,
        ("GET", ["connections"]) => {
            let (up, down) = traffic(&c.tun);
            reply(s, 200, &json!({"uploadTotal": up, "downloadTotal": down, "connections": [], "memory": memory()})).await
        }
        _ => reply(s, 404, &err("resource not found")).await,
    }
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ")
}

fn proc_stat() -> (f64, u64) {
    let s = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let rest = s.rsplit_once(')').map_or("", |(_, r)| r);
    let f: Vec<&str> = rest.split_whitespace().collect();
    let n = |i: usize| f.get(i).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    ((n(11) + n(12)) as f64 / 100.0, n(17))
}

fn metrics(c: &Controller) -> String {
    use rv_stats::Slot;
    use std::fmt::Write;
    let l = c.loaded();
    let mut o = String::new();
    let mut m = |name: &str, help: &str, kind: &str, rows: Vec<(String, f64)>| {
        let _ = writeln!(o, "# HELP {name} {help}\n# TYPE {name} {kind}");
        for (labels, v) in rows {
            let _ = writeln!(o, "{name}{labels} {v}");
        }
    };
    m("rynet_info", "build", "gauge", vec![(format!("{{version=\"{}\"}}", env!("CARGO_PKG_VERSION")), 1.0)]);
    m("rynet_uptime_seconds", "since start", "gauge", vec![(String::new(), c.started.elapsed().as_secs_f64())]);
    m("rynet_reloads_total", "config and list reloads", "counter", vec![(String::new(), c.reloads.get() as f64)]);
    m("rynet_servers", "servers from subscriptions", "gauge", vec![(String::new(), l.nodes.len() as f64)]);
    m("rynet_rules", "routing rules", "gauge", vec![(String::new(), l.rule_count as f64)]);
    let health = c.health.borrow();
    let mut up = Vec::new();
    let mut delay = Vec::new();
    let mut age = Vec::new();
    for ((leaf, url), h) in health.iter() {
        let lb = format!("{{server=\"{}\",url=\"{}\"}}", esc(leaf), esc(url));
        up.push((lb.clone(), if h.delay.is_some() { 1.0 } else { 0.0 }));
        if let Some(d) = h.delay {
            delay.push((lb.clone(), d.as_secs_f64()));
        }
        if let Some(t) = h.at {
            age.push((lb, t.elapsed().as_secs_f64()));
        }
    }
    drop(health);
    m("rynet_server_up", "last probe answered", "gauge", up);
    m("rynet_server_delay_seconds", "last probe round trip", "gauge", delay);
    m("rynet_server_probe_age_seconds", "since the last probe", "gauge", age);
    let dials = c.dial_counts.borrow();
    m(
        "rynet_server_dials_total",
        "dials through the server by result",
        "counter",
        dials
            .iter()
            .flat_map(|(s, (ok, fail))| {
                [
                    (format!("{{server=\"{}\",result=\"ok\"}}", esc(s)), *ok as f64),
                    (format!("{{server=\"{}\",result=\"fail\"}}", esc(s)), *fail as f64),
                ]
            })
            .collect(),
    );
    drop(dials);
    m(
        "rynet_group_selected",
        "server or group a group uses now",
        "gauge",
        l.cfg
            .groups
            .iter()
            .filter_map(|g| Some((format!("{{group=\"{}\",selected=\"{}\"}}", esc(&g.name), esc(&c.now(&g.name)?)), 1.0)))
            .collect(),
    );
    m(
        "rynet_group_members",
        "members of a group",
        "gauge",
        l.cfg
            .groups
            .iter()
            .map(|g| (format!("{{group=\"{}\"}}", esc(&g.name)), l.members.get(&g.name).map_or(0, |v| v.len()) as f64))
            .collect(),
    );
    let mut src_age = Vec::new();
    for s in &l.cfg.subscriptions {
        if let Some(a) = crate::fetch::age(&l.cfg.cache, "subs", &s.name) {
            src_age.push((format!("{{source=\"subs/{}\"}}", esc(&s.name)), a.as_secs_f64()));
        }
    }
    for p in &l.cfg.providers {
        if let Some(a) = crate::fetch::age(&l.cfg.cache, "rules", &p.name) {
            src_age.push((format!("{{source=\"rules/{}\"}}", esc(&p.name)), a.as_secs_f64()));
        }
    }
    m("rynet_source_age_seconds", "since a subscription or list was downloaded", "gauge", src_age);
    m(
        "rynet_source_failing",
        "a subscription or list whose last update failed",
        "gauge",
        c.errors().into_iter().map(|(k, _)| (format!("{{source=\"{}\"}}", esc(&k)), 1.0)).collect(),
    );
    let (rx, tx) = traffic(&c.tun);
    m(
        "rynet_tun_bytes_total",
        "bytes through the TUN: rx from clients, tx to clients",
        "counter",
        vec![("{direction=\"rx\"}".into(), rx as f64), ("{direction=\"tx\"}".into(), tx as f64)],
    );
    let st = |s: Slot| rv_stats::get(s) as f64;
    m(
        "rynet_connections_active",
        "open connections",
        "gauge",
        vec![("{proto=\"tcp\"}".into(), st(Slot::TcpActive)), ("{proto=\"udp\"}".into(), st(Slot::UdpActive))],
    );
    m("rynet_tcp_connections_total", "TCP connections handled", "counter", vec![(String::new(), st(Slot::TcpTotal))]);
    m("rynet_dns_queries_total", "DNS queries answered", "counter", vec![(String::new(), st(Slot::DnsQueries))]);
    m("rynet_handshakes_total", "new connections to servers", "counter", vec![(String::new(), st(Slot::Handshakes))]);
    m(
        "rynet_errors_total",
        "connection errors by kind",
        "counter",
        vec![
            ("{kind=\"timeout\"}".into(), st(Slot::ErrTimeout)),
            ("{kind=\"tls\"}".into(), st(Slot::ErrTls)),
            ("{kind=\"reset\"}".into(), st(Slot::ErrReset)),
            ("{kind=\"refused\"}".into(), st(Slot::ErrRefused)),
            ("{kind=\"other\"}".into(), st(Slot::ErrOther)),
        ],
    );
    m("rynet_tun_dropped_total", "packets dropped at the TUN", "counter", vec![(String::new(), st(Slot::TunDropped))]);
    m(
        "rynet_proxy_connections_total",
        "closed connections through proxies by outcome",
        "counter",
        vec![
            ("{result=\"answered\"}".into(), st(Slot::ProxyOk)),
            ("{result=\"failed\"}".into(), st(Slot::ProxyFail)),
            ("{result=\"all\"}".into(), st(Slot::ProxyConns)),
        ],
    );
    let (cpu, threads) = proc_stat();
    m("rynet_memory_bytes", "resident memory", "gauge", vec![(String::new(), memory() as f64)]);
    let (heap, blocks) = crate::heap::live();
    m("rynet_heap_bytes", "bytes the program holds on the heap", "gauge", vec![(String::new(), heap as f64)]);
    m("rynet_heap_blocks", "heap blocks the program holds", "gauge", vec![(String::new(), blocks as f64)]);
    m("rynet_cpu_seconds_total", "CPU time of the process", "counter", vec![(String::new(), cpu)]);
    m("rynet_threads", "threads", "gauge", vec![(String::new(), threads as f64)]);
    o
}

pub async fn serve(c: Rc<Controller>) {
    let Some(api) = c.loaded().cfg.api.clone() else { return };
    let local = api.listen.ip().is_loopback();
    if api.secret.is_empty() && !local {
        warn!(target: "rynet", "the panel has no password yet: open it and set one");
    }
    let listener = match TcpListener::bind(api.listen).await {
        Ok(l) => l,
        Err(e) => {
            warn!(target: "rynet", "api {}: {e}", api.listen);
            return;
        }
    };
    info!(target: "rynet", "api on {}", api.listen);
    let busy = Arc::new(Semaphore::new(32));
    let waiting = Arc::new(Semaphore::new(WAITING));
    loop {
        let Ok((sock, _)) = listener.accept().await else { continue };
        let Ok(permit) = busy.clone().try_acquire_owned() else { continue };
        let (c, waiting) = (c.clone(), waiting.clone());
        tokio::task::spawn_local(async move {
            handle(c, sock, local, waiting).await;
            drop(permit);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn requests(raw: &[u8], split: usize) -> Vec<(String, bool, Vec<u8>)> {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut out = TcpStream::connect(l.local_addr().unwrap()).await.unwrap();
        let (mut sock, _) = l.accept().await.unwrap();
        let raw = raw.to_vec();
        let send = async move {
            for part in raw.chunks(split) {
                out.write_all(part).await.unwrap();
                tokio::task::yield_now().await;
            }
            out.shutdown().await.unwrap();
            out
        };
        let take = async move {
            let (mut buf, mut got) = (Vec::new(), Vec::new());
            while let Some(r) = read(&mut sock, &mut buf, Duration::from_secs(1)).await {
                got.push((r.path, r.keep, r.body));
            }
            got
        };
        let (_out, got) = tokio::join!(send, take);
        got
    }

    #[tokio::test]
    async fn one_connection_carries_many_requests() {
        let raw = b"GET /state?config= HTTP/1.1\r\nHost: r\r\n\r\nPUT /config HTTP/1.1\r\nContent-Length: 5\r\n\r\nhelloGET /status HTTP/1.1\r\nConnection: close\r\n\r\nGET /old HTTP/1.0\r\n\r\n";
        for split in [1, 7, 64, 4096] {
            let got = requests(raw, split).await;
            let want = [("/state", true, &b""[..]), ("/config", true, b"hello"), ("/status", false, b""), ("/old", false, b"")];
            assert_eq!(got.len(), want.len(), "split {split}");
            for (g, w) in got.iter().zip(want) {
                assert_eq!((g.0.as_str(), g.1, g.2.as_slice()), w, "split {split}");
            }
        }
    }

    #[tokio::test]
    async fn a_body_cut_short_is_no_request() {
        assert!(requests(b"PUT /config HTTP/1.1\r\nContent-Length: 50\r\n\r\nhello", 4096).await.is_empty());
    }

    #[test]
    fn packed_answers_unpack_to_the_same() {
        use std::io::Read;
        let text = "маршрут ".repeat(4000);
        let z = pack(text.as_bytes()).unwrap();
        assert!(z.len() < text.len() / 20);
        let mut back = String::new();
        flate2::read::GzDecoder::new(&z[..]).read_to_string(&mut back).unwrap();
        assert_eq!(back, text);
    }

    #[test]
    fn a_list_is_named_only_for_what_it_holds() {
        let mut geo = rv_rules::GeoData::default();
        let key = |n: &str| rv_rules::mihomo::rule_set_key(&format!("rynet-provider://{n}"));
        for (name, site, net) in [("chat", "domain:chat.example", "192.0.2.0"), ("video", "domain:video.example", "198.51.100.0")] {
            let mut b = rv_rules::SiteBuilder::new(&key(name));
            b.push(site, &geo);
            geo.add_site(&key(name), b).unwrap();
            geo.geoip.insert(key(name), vec![(net.parse().unwrap(), 24)]);
        }
        for (host, chat, video) in [
            ("a.chat.example", true, false),
            ("video.example", false, true),
            ("192.0.2.7", true, false),
            ("198.51.100.7", false, true),
            ("203.0.113.7", false, false),
            ("other.example", false, false),
        ] {
            assert_eq!((in_list(&geo, "chat", host), in_list(&geo, "video", host)), (chat, video), "{host}");
        }
        assert!(!in_list(&geo, "missing", "192.0.2.7") && !in_list(&geo, "missing", "video.example"));
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(decode("%F0%9F%87%AB%F0%9F%87%AE%20Finland", false), "🇫🇮 Finland");
        assert_eq!(decode("a+b%2", true), "a b%2");
        assert_eq!(decode("a+b", false), "a+b");
        assert_eq!(decode("%zz", false), "%zz");
    }
}
