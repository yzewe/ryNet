pub mod rt;
pub mod sys;

pub use rt::spawn;
pub use rv_plugin_abi as abi;
pub use serde_json::{self, Value, json};

use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::rc::Rc;

use abi::{err, open as kind};

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub code: i32,
    pub msg: String,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(msg: impl Into<String>) -> Self {
        Self { code: err::FAILED, msg: msg.into() }
    }

    pub fn invalid(msg: impl Into<String>) -> Self {
        Self { code: err::INVALID, msg: msg.into() }
    }

    fn host(code: i32) -> Self {
        Self { code, msg: String::from_utf8_lossy(&fetch(|p, c| unsafe { sys::last_error(p, c) })).into_owned() }
    }

    #[doc(hidden)]
    pub fn give(&self) -> i32 {
        let m = if self.msg.is_empty() { abi::err_name(self.code) } else { &self.msg };
        unsafe { sys::set_error(m.as_ptr(), m.len()) };
        if self.code < 0 { self.code } else { err::FAILED }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.msg.is_empty() { f.write_str(abi::err_name(self.code)) } else { f.write_str(&self.msg) }
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::invalid(e.to_string())
    }
}

fn fetch(mut f: impl FnMut(*mut u8, usize) -> i32) -> Vec<u8> {
    let mut buf = vec![0u8; 512];
    loop {
        let n = f(buf.as_mut_ptr(), buf.len());
        if n < 0 {
            return Vec::new();
        }
        let n = n as usize;
        if n <= buf.len() {
            buf.truncate(n);
            return buf;
        }
        buf.resize(n, 0);
    }
}

fn check(r: i32) -> Result<usize> {
    if r >= 0 { Ok(r as usize) } else { Err(Error::host(r)) }
}

fn done(r: i32) -> Result<()> {
    check(r).map(|_| ())
}

fn close(h: u32) {
    unsafe { sys::close(h) };
    rt::forget(h);
}

async fn retry(h: u32, mut f: impl FnMut() -> i32) -> Result<usize> {
    loop {
        let r = f();
        if r != err::AGAIN {
            return check(r);
        }
        rt::wait(&[h]).await;
    }
}

pub fn arg() -> Vec<u8> {
    fetch(|p, c| unsafe { sys::arg(p, c) })
}

pub fn log(level: u32, msg: &str) {
    unsafe { sys::log(level, msg.as_ptr(), msg.len()) }
}

pub fn set_routes(cidrs: &[&str]) -> Result<()> {
    let body = serde_json::to_vec(cidrs)?;
    done(unsafe { sys::routes(body.as_ptr(), body.len()) })
}

#[macro_export]
macro_rules! info { ($($t:tt)*) => { $crate::log($crate::abi::log::INFO, &format!($($t)*)) } }
#[macro_export]
macro_rules! warn { ($($t:tt)*) => { $crate::log($crate::abi::log::WARN, &format!($($t)*)) } }
#[macro_export]
macro_rules! error { ($($t:tt)*) => { $crate::log($crate::abi::log::ERROR, &format!($($t)*)) } }
#[macro_export]
macro_rules! debug { ($($t:tt)*) => { $crate::log($crate::abi::log::DEBUG, &format!($($t)*)) } }

pub fn now_ms() -> u64 {
    unsafe { sys::now_ms() as u64 }
}

pub fn unix_ms() -> u64 {
    unsafe { sys::unix_ms() as u64 }
}

pub fn random(buf: &mut [u8]) {
    for c in buf.chunks_mut(65536) {
        unsafe { sys::random(c.as_mut_ptr(), c.len()) };
    }
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    random(&mut b);
    b
}

pub fn random_u32() -> u32 {
    u32::from_le_bytes(random_bytes())
}

pub fn random_range(lo: u32, hi: u32) -> u32 {
    if hi <= lo { lo } else { lo + random_u32() % (hi - lo + 1) }
}

pub struct Sleep {
    h: u32,
    done: bool,
}

pub fn sleep(ms: u32) -> Sleep {
    let h = unsafe { sys::timer(ms) };
    Sleep { h: h.max(0) as u32, done: h < 0 }
}

impl Future for Sleep {
    type Output = ();
    fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<()> {
        if self.done {
            return std::task::Poll::Ready(());
        }
        let h = [self.h];
        let r = std::pin::Pin::new(&mut rt::wait(&h)).poll(cx);
        if r.is_ready() {
            self.done = true;
        }
        r
    }
}

impl Drop for Sleep {
    fn drop(&mut self) {
        if !self.done && self.h > 0 {
            close(self.h);
        }
    }
}

pub async fn race<A: Future, B: Future>(a: A, b: B) -> std::result::Result<A::Output, B::Output> {
    let mut a = std::pin::pin!(a);
    let mut b = std::pin::pin!(b);
    std::future::poll_fn(|cx| {
        if let std::task::Poll::Ready(x) = a.as_mut().poll(cx) {
            return std::task::Poll::Ready(Ok(x));
        }
        if let std::task::Poll::Ready(y) = b.as_mut().poll(cx) {
            return std::task::Poll::Ready(Err(y));
        }
        std::task::Poll::Pending
    })
    .await
}

pub async fn timeout<T>(ms: u32, f: impl Future<Output = Result<T>>) -> Result<T> {
    match race(f, sleep(ms)).await {
        Ok(r) => r,
        Err(()) => Err(Error { code: err::TIMEOUT, msg: "timeout".into() }),
    }
}

thread_local! {
    static ENGLISH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn english() -> bool {
    ENGLISH.get()
}

pub fn t(ru: &str, en: &str) -> String {
    if english() { en.to_string() } else { ru.to_string() }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub protocol: String,
    pub tag: String,
    pub settings: Value,
    pub global: Value,
    pub server: Option<(String, u16)>,
    pub transport: bool,
}

impl Config {
    fn load() -> Result<Self> {
        let raw = fetch(|p, c| unsafe { sys::settings(p, c) });
        let v: Value = serde_json::from_slice(&raw)?;
        ENGLISH.set(v["lang"].as_str() == Some("en"));
        Ok(Self {
            protocol: v["protocol"].as_str().unwrap_or_default().into(),
            tag: v["tag"].as_str().unwrap_or_default().into(),
            settings: v.get("settings").cloned().unwrap_or(Value::Null),
            global: v.get("global").cloned().unwrap_or(Value::Null),
            server: v.get("server").and_then(|s| Some((s["address"].as_str()?.to_string(), s["port"].as_u64()? as u16))),
            transport: v["transport"].as_bool().unwrap_or(false),
        })
    }

    pub fn str(&self, k: &str) -> &str {
        self.settings.get(k).and_then(Value::as_str).unwrap_or_default()
    }

    pub fn int(&self, k: &str) -> Option<i64> {
        self.settings.get(k).and_then(Value::as_i64)
    }

    pub fn bool(&self, k: &str) -> bool {
        self.settings.get(k).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn list(&self, k: &str) -> Vec<String> {
        strings(self.settings.get(k))
    }

    pub fn text(&self, k: &str) -> Option<String> {
        Some(self.str(k).trim()).filter(|v| !v.is_empty()).map(String::from)
    }

    pub fn sni(&self, host: &str) -> String {
        let nested = self.settings["tls"]["server_name"].as_str();
        Some(self.str("sni")).filter(|v| !v.is_empty()).or(nested).unwrap_or(host).into()
    }

    pub fn insecure(&self) -> bool {
        self.bool("insecure") || self.settings["tls"]["insecure"].as_bool().unwrap_or(false)
    }

    pub fn server(&self) -> Result<(String, u16)> {
        self.server.clone().ok_or_else(|| Error::invalid("no server address"))
    }
}

pub fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

pub trait Plugin: Sized + 'static {
    fn init(cfg: Config) -> Result<Self>;

    fn start(self: Rc<Self>) -> impl Future<Output = ()> + 'static {
        async {}
    }

    fn tcp(self: Rc<Self>, conn: Conn) -> impl Future<Output = ()> + 'static {
        async move { conn.reject("TCP is not supported by this plugin") }
    }

    fn udp(self: Rc<Self>, session: UdpSession) -> impl Future<Output = ()> + 'static {
        async move { session.reject("UDP is not supported by this plugin") }
    }

    fn stream_transport(self: Rc<Self>, conn: Conn) -> impl Future<Output = ()> + 'static {
        async move { conn.reject("not a stream transport") }
    }

    fn datagram_transport(self: Rc<Self>, session: UdpSession) -> impl Future<Output = ()> + 'static {
        async move { session.reject("not a datagram transport") }
    }

    fn stop(&self) {}
}

#[macro_export]
macro_rules! export {
    ($t:ty) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn rn_init() -> i32 {
            $crate::rt::init::<$t>()
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn rn_event(kind: u32, a: u32, b: u32) -> i32 {
            $crate::rt::event(kind, a, b)
        }
    };
}

#[macro_export]
macro_rules! export_link_parser {
    ($f:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn rn_parse_link() -> i32 {
            $crate::rt::parse_link($f)
        }
    };
}

#[macro_export]
macro_rules! export_servers {
    ($f:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn rn_servers() -> i32 {
            $crate::rt::servers($f)
        }
    };
}

#[derive(Debug, Clone, Default)]
pub struct ServerList {
    pub links: Vec<String>,
    pub title: Option<String>,
    pub expire: Option<u64>,
    pub info: Option<String>,
}

#[macro_export]
macro_rules! manifest {
    ($path:literal) => {
        #[used]
        #[unsafe(link_section = "rynet.manifest")]
        static __RYNET_MANIFEST: [u8; include_bytes!($path).len()] = *include_bytes!($path);
    };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub ip: Option<IpAddr>,
    pub raw: Vec<u8>,
}

impl Target {
    pub fn parse(b: &[u8]) -> Option<Self> {
        let (host, ip, at) = match *b.first()? {
            1 => {
                let a: [u8; 4] = b.get(1..5)?.try_into().ok()?;
                let ip = IpAddr::from(a);
                (ip.to_string(), Some(ip), 5)
            }
            3 => {
                let n = *b.get(1)? as usize;
                (String::from_utf8(b.get(2..2 + n)?.to_vec()).ok()?, None, 2 + n)
            }
            4 => {
                let a: [u8; 16] = b.get(1..17)?.try_into().ok()?;
                let ip = IpAddr::from(a);
                (ip.to_string(), Some(ip), 17)
            }
            _ => return None,
        };
        let port = u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]);
        Some(Self { host, port, ip, raw: b[..at + 2].to_vec() })
    }
}

pub fn take_socket_addr(d: &[u8]) -> Option<(SocketAddr, usize)> {
    let t = Target::parse(d)?;
    Some((SocketAddr::new(t.ip?, t.port), t.raw.len()))
}

pub fn put_socket_addr(o: &mut Vec<u8>, a: SocketAddr) {
    match a.ip().to_canonical() {
        IpAddr::V4(v) => {
            o.push(1);
            o.extend_from_slice(&v.octets());
        }
        IpAddr::V6(v) => {
            o.push(4);
            o.extend_from_slice(&v.octets());
        }
    }
    o.extend_from_slice(&a.port().to_be_bytes());
}

pub struct Stream {
    h: u32,
}

async fn connected(h: u32) -> Result<()> {
    loop {
        let s = unsafe { sys::status(h) };
        match s {
            0 => return Ok(()),
            err::PENDING => rt::wait(&[h]).await,
            e => return Err(Error::host(e)),
        }
    }
}

async fn read_h(h: u32, buf: &mut [u8]) -> Result<usize> {
    rt::coop().await;
    retry(h, || unsafe { sys::read(h, buf.as_mut_ptr(), buf.len()) }).await
}

async fn recv_h(h: u32, buf: &mut [u8]) -> Result<usize> {
    rt::coop().await;
    retry(h, || unsafe { sys::recv(h, buf.as_mut_ptr(), buf.len()) }).await
}

async fn write_h(h: u32, data: &[u8]) -> Result<usize> {
    retry(h, || unsafe { sys::write(h, data.as_ptr(), data.len()) }).await
}

async fn write_all_h(h: u32, mut data: &[u8]) -> Result<()> {
    while !data.is_empty() {
        let n = write_h(h, data).await?;
        data = &data[n..];
    }
    Ok(())
}

fn open_raw(k: u32, spec: &Value) -> Result<u32> {
    let s = spec.to_string();
    check(unsafe { sys::open(k, s.as_ptr(), s.len()) }).map(|h| h as u32)
}

async fn opened<T>(k: u32, spec: Value, wrap: impl FnOnce(u32) -> T) -> Result<T> {
    let h = open_raw(k, &spec)?;
    let t = wrap(h);
    connected(h).await?;
    Ok(t)
}

fn pairs<'a>(headers: &[(&'a str, &'a str)]) -> Vec<[&'a str; 2]> {
    headers.iter().map(|(k, v)| [*k, *v]).collect()
}

fn status_and_headers(v: &Value) -> (u16, Vec<(String, String)>) {
    let headers = v["headers"]
        .as_array()
        .map(|a| a.iter().filter_map(|p| Some((p[0].as_str()?.to_string(), p[1].as_str()?.to_string()))).collect())
        .unwrap_or_default();
    (v["status"].as_u64().unwrap_or(0) as u16, headers)
}

impl Stream {
    async fn open(k: u32, spec: Value) -> Result<Self> {
        opened(k, spec, |h| Stream { h }).await
    }

    pub fn handle(&self) -> u32 {
        self.h
    }

    fn into_raw(self) -> u32 {
        let h = self.h;
        std::mem::forget(self);
        h
    }

    pub async fn read(&self, buf: &mut [u8]) -> Result<usize> {
        read_h(self.h, buf).await
    }

    pub async fn read_exact(&self, mut buf: &mut [u8]) -> Result<()> {
        while !buf.is_empty() {
            let n = self.read(buf).await?;
            if n == 0 {
                return Err(Error { code: err::CLOSED, msg: "unexpected end of stream".into() });
            }
            buf = &mut buf[n..];
        }
        Ok(())
    }

    pub async fn write(&self, data: &[u8]) -> Result<usize> {
        write_h(self.h, data).await
    }

    pub async fn write_all(&self, data: &[u8]) -> Result<()> {
        write_all_h(self.h, data).await
    }

    pub fn shutdown(&self) {
        unsafe { sys::shutdown(self.h) };
    }

    pub fn info(&self) -> Option<Value> {
        let b = fetch(|p, c| unsafe { sys::info(self.h, p, c) });
        serde_json::from_slice(&b).ok()
    }

    pub async fn response(&self) -> Result<(u16, Vec<(String, String)>)> {
        loop {
            if let Some(v) = self.info() {
                return Ok(status_and_headers(&v));
            }
            let s = unsafe { sys::status(self.h) };
            if s < 0 && s != err::PENDING {
                return Err(Error::host(s));
            }
            let mut probe = [0u8; 0];
            let r = unsafe { sys::read(self.h, probe.as_mut_ptr(), 0) };
            if r < 0 && r != err::AGAIN {
                if let Some(v) = self.info() {
                    let _ = v;
                    continue;
                }
                return Err(Error::host(r));
            }
            rt::wait(&[self.h]).await;
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        close(self.h);
    }
}

pub async fn tcp(host: &str, port: u16) -> Result<Stream> {
    Stream::open(kind::TCP, json!({ "host": host, "port": port })).await
}

#[derive(Debug, Clone, Default)]
pub struct Tls {
    pub host: String,
    pub port: u16,
    pub sni: String,
    pub alpn: Vec<String>,
    pub fingerprint: String,
    pub insecure: bool,
    pub pins: Vec<String>,
}

impl Tls {
    fn spec(&self, over: Option<u32>) -> Value {
        let mut v = json!({ "host": self.host, "port": self.port, "sni": self.sni, "alpn": self.alpn, "fingerprint": self.fingerprint, "insecure": self.insecure, "pins": self.pins });
        if let Some(h) = over {
            v["over"] = json!(h);
        }
        v
    }
}

pub async fn tls(t: &Tls) -> Result<Stream> {
    Stream::open(kind::TLS, t.spec(None)).await
}

pub async fn tls_over(s: Stream, t: &Tls) -> Result<Stream> {
    Stream::open(kind::TLS, t.spec(Some(s.into_raw()))).await
}

pub async fn transport() -> Result<Stream> {
    Stream::open(kind::TRANSPORT, json!({})).await
}

pub async fn http(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> Result<(u16, Vec<(String, String)>, Vec<u8>)> {
    let s = Stream::open(kind::HTTP, json!({ "method": method, "url": url, "headers": pairs(headers), "body": body })).await?;
    let info = s.info().unwrap_or(Value::Null);
    let mut body = Vec::new();
    let mut buf = vec![0u8; 16384];
    loop {
        let n = s.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&buf[..n]);
    }
    let (status, headers) = status_and_headers(&info);
    Ok((status, headers, body))
}

pub async fn resolve(host: &str) -> Result<Vec<IpAddr>> {
    let h = open_raw(kind::RESOLVE, &json!({ "host": host }))?;
    let r = connected(h).await;
    let info = fetch(|p, c| unsafe { sys::info(h, p, c) });
    unsafe { sys::close(h) };
    r?;
    let v: Value = serde_json::from_slice(&info)?;
    Ok(v["addresses"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()?.parse().ok()).collect()).unwrap_or_default())
}

pub struct Datagram {
    h: u32,
    owned: bool,
}

impl Datagram {
    pub async fn recv(&self, buf: &mut [u8]) -> Result<usize> {
        recv_h(self.h, buf).await
    }

    pub async fn send(&self, data: &[u8]) -> Result<()> {
        retry(self.h, || unsafe { sys::send(self.h, data.as_ptr(), data.len()) }).await.map(|_| ())
    }

    pub fn try_send(&self, data: &[u8]) -> Result<()> {
        done(unsafe { sys::send(self.h, data.as_ptr(), data.len()) })
    }

    pub fn handle(&self) -> u32 {
        self.h
    }
}

impl Drop for Datagram {
    fn drop(&mut self) {
        if self.owned {
            close(self.h);
        }
    }
}

pub async fn udp(host: &str, port: u16) -> Result<Datagram> {
    opened(kind::UDP, json!({ "host": host, "port": port }), |h| Datagram { h, owned: true }).await
}

pub struct Tun {
    h: u32,
}

#[derive(Debug, Clone, Default)]
pub struct TunOpts {
    pub address: Vec<String>,
    pub mtu: u32,
    pub dns: Vec<String>,
}

pub fn tun(o: &TunOpts) -> Result<Tun> {
    let mtu = if o.mtu == 0 { 1420 } else { o.mtu };
    let h = open_raw(kind::TUN, &json!({ "address": o.address, "mtu": mtu, "dns": o.dns }))?;
    Ok(Tun { h })
}

impl Tun {
    pub async fn recv(&self, buf: &mut [u8]) -> Result<usize> {
        recv_h(self.h, buf).await
    }

    pub fn try_recv(&self, buf: &mut [u8]) -> Result<Option<usize>> {
        match unsafe { sys::recv(self.h, buf.as_mut_ptr(), buf.len()) } {
            err::AGAIN => Ok(None),
            r => check(r).map(Some),
        }
    }

    pub fn send(&self, packet: &[u8]) -> Result<()> {
        done(unsafe { sys::send(self.h, packet.as_ptr(), packet.len()) })
    }

    pub fn handle(&self) -> u32 {
        self.h
    }
}

impl Drop for Tun {
    fn drop(&mut self) {
        close(self.h);
    }
}

#[derive(Debug, Clone, Default)]
pub struct QuicOpts {
    pub host: String,
    pub port: u16,
    pub sni: String,
    pub alpn: Vec<String>,
    pub insecure: bool,
    pub pins: Vec<String>,
    pub cc: String,
    pub datagrams: bool,
    pub idle_ms: u32,
    pub keepalive_ms: u32,
    pub incoming_bi: u32,
}

pub struct Quic {
    dg: Datagram,
}

pub async fn quic(o: &QuicOpts) -> Result<Quic> {
    let spec = json!({
        "host": o.host, "port": o.port, "sni": o.sni, "alpn": o.alpn, "insecure": o.insecure, "pins": o.pins,
        "cc": o.cc, "datagrams": o.datagrams, "idle_ms": if o.idle_ms == 0 { 30000 } else { o.idle_ms },
        "keepalive_ms": o.keepalive_ms, "incoming_bi": o.incoming_bi,
    });
    opened(kind::QUIC, spec, |h| Quic { dg: Datagram { h, owned: true } }).await
}

impl Quic {
    pub fn handle(&self) -> u32 {
        self.dg.h
    }

    pub async fn open_bi(&self) -> Result<Stream> {
        Stream::open(kind::QUIC_BI, json!({ "conn": self.dg.h })).await
    }

    pub async fn open_uni(&self) -> Result<Stream> {
        Stream::open(kind::QUIC_UNI, json!({ "conn": self.dg.h })).await
    }

    pub async fn accept_uni(&self) -> Result<Stream> {
        Stream::open(kind::QUIC_ACCEPT_UNI, json!({ "conn": self.dg.h })).await
    }

    pub async fn accept_bi(&self) -> Result<Stream> {
        Stream::open(kind::QUIC_ACCEPT_BI, json!({ "conn": self.dg.h })).await
    }

    pub fn send_datagram(&self, d: &[u8]) -> Result<()> {
        self.dg.try_send(d)
    }

    pub async fn recv_datagram(&self, buf: &mut [u8]) -> Result<usize> {
        self.dg.recv(buf).await
    }

    pub fn export_keying(&self, label: &[u8], context: &[u8], out: &mut [u8]) -> Result<()> {
        done(unsafe {
            sys::export_keying(self.dg.h, label.as_ptr(), label.len(), context.as_ptr(), context.len(), out.as_mut_ptr(), out.len())
        })
    }

    pub fn alive(&self) -> bool {
        unsafe { sys::status(self.dg.h) == 0 }
    }
}

pub struct H2 {
    h: u32,
}

pub async fn h2(over: Stream) -> Result<H2> {
    opened(kind::H2, json!({ "over": over.into_raw() }), |h| H2 { h }).await
}

impl H2 {
    pub async fn request(&self, method: &str, authority: &str, path: &str, headers: &[(&str, &str)], end: bool) -> Result<Stream> {
        Stream::open(
            kind::H2_REQUEST,
            json!({ "conn": self.h, "method": method, "authority": authority, "path": path, "headers": pairs(headers), "end": end }),
        )
        .await
    }

    pub fn alive(&self) -> bool {
        unsafe { sys::status(self.h) == 0 }
    }
}

impl Drop for H2 {
    fn drop(&mut self) {
        close(self.h);
    }
}

pub struct Conn {
    h: u32,
}

impl Conn {
    #[doc(hidden)]
    pub fn from_raw(h: u32) -> Self {
        Self { h }
    }

    pub fn handle(&self) -> u32 {
        self.h
    }

    pub fn target(&self) -> Target {
        let b = fetch(|p, c| unsafe { sys::target(self.h, p, c) });
        Target::parse(&b).unwrap_or(Target { host: String::new(), port: 0, ip: None, raw: b })
    }

    pub fn accept(&self) {
        unsafe { sys::accept(self.h) };
    }

    pub fn reject(self, why: &str) {
        unsafe { sys::reject(self.h, why.as_ptr(), why.len()) };
        rt::forget(self.h);
        std::mem::forget(self);
    }

    pub fn splice(self, s: Stream) -> Result<()> {
        let r = done(unsafe { sys::splice(self.h, s.h) });
        if r.is_ok() {
            rt::forget(self.h);
            rt::forget(s.h);
            std::mem::forget(s);
            std::mem::forget(self);
        }
        r
    }

    pub async fn read(&self, buf: &mut [u8]) -> Result<usize> {
        read_h(self.h, buf).await
    }

    pub async fn write_all(&self, data: &[u8]) -> Result<()> {
        write_all_h(self.h, data).await
    }

    pub fn shutdown(&self) {
        unsafe { sys::shutdown(self.h) };
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        close(self.h);
    }
}

pub struct UdpSession {
    dg: Datagram,
}

impl UdpSession {
    #[doc(hidden)]
    pub fn from_raw(h: u32) -> Self {
        Self { dg: Datagram { h, owned: true } }
    }

    pub fn handle(&self) -> u32 {
        self.dg.h
    }

    pub fn target(&self) -> Option<Target> {
        let b = fetch(|p, c| unsafe { sys::target(self.dg.h, p, c) });
        Target::parse(&b)
    }

    pub async fn recv(&self, buf: &mut Vec<u8>) -> Result<SocketAddr> {
        thread_local! { static SCRATCH: std::cell::RefCell<Vec<u8>> = std::cell::RefCell::new(vec![0u8; 65536 + 19]); }
        let mut s = SCRATCH.with(|s| std::mem::take(&mut *s.borrow_mut()));
        if s.len() < 65536 + 19 {
            s = vec![0u8; 65536 + 19];
        }
        let r = self.dg.recv(&mut s).await;
        let out = r.and_then(|n| {
            let (a, at) = take_socket_addr(&s[..n]).ok_or_else(|| Error::invalid("bad datagram address"))?;
            buf.clear();
            buf.extend_from_slice(&s[at..n]);
            Ok(a)
        });
        SCRATCH.with(|x| *x.borrow_mut() = s);
        out
    }

    pub fn send(&self, from: SocketAddr, data: &[u8]) -> Result<()> {
        let mut d = Vec::with_capacity(19 + data.len());
        put_socket_addr(&mut d, from);
        d.extend_from_slice(data);
        self.dg.try_send(&d)
    }

    pub fn reject(self, why: &str) {
        unsafe { sys::reject(self.dg.h, why.as_ptr(), why.len()) };
        rt::forget(self.dg.h);
        let mut me = std::mem::ManuallyDrop::new(self);
        me.dg.owned = false;
    }
}

pub async fn pump(conn: &Conn, s: &Stream, up: impl FnMut(&mut Vec<u8>), down: impl FnMut(&mut Vec<u8>)) -> Result<()> {
    pump_until(conn, s, up, down, || false).await.map(|_| ())
}

pub async fn pump_then_splice(
    conn: Conn,
    s: Stream,
    up: impl FnMut(&mut Vec<u8>),
    down: impl FnMut(&mut Vec<u8>),
    stop: impl Fn() -> bool,
) -> Result<()> {
    if pump_until(&conn, &s, up, down, stop).await?
        && let Err(e) = conn.splice(s)
    {
        warn!("splice: {e}");
    }
    Ok(())
}

pub async fn pump_until(
    conn: &Conn,
    s: &Stream,
    mut up: impl FnMut(&mut Vec<u8>),
    mut down: impl FnMut(&mut Vec<u8>),
    stop: impl Fn() -> bool,
) -> Result<bool> {
    let hs = [conn.h, s.h];
    let (mut ub, mut db) = (Vec::new(), Vec::new());
    let (mut uat, mut dat) = (0usize, 0usize);
    let (mut up_done, mut down_done) = (false, false);
    let mut buf = vec![0u8; 32 * 1024];
    while !(up_done && down_done && ub.is_empty() && db.is_empty()) {
        if ub.is_empty() && db.is_empty() && !up_done && !down_done && stop() {
            return Ok(true);
        }
        let mut progress = false;
        for dir in 0..2 {
            let (src, dst, pending, at, done) =
                if dir == 0 { (conn.h, s.h, &mut ub, &mut uat, &mut up_done) } else { (s.h, conn.h, &mut db, &mut dat, &mut down_done) };
            if pending.is_empty() && !*done {
                let r = unsafe { sys::read(src, buf.as_mut_ptr(), buf.len()) };
                match r {
                    0 => {
                        *done = true;
                        unsafe { sys::shutdown(dst) };
                        progress = true;
                    }
                    n if n > 0 => {
                        pending.extend_from_slice(&buf[..n as usize]);
                        if dir == 0 {
                            up(pending)
                        } else {
                            down(pending)
                        }
                        *at = 0;
                        progress = true;
                    }
                    err::AGAIN => {}
                    e => return Err(Error::host(e)),
                }
            }
            if *at < pending.len() {
                let r = unsafe { sys::write(dst, pending[*at..].as_ptr(), pending.len() - *at) };
                match r {
                    n if n > 0 => {
                        *at += n as usize;
                        if *at == pending.len() {
                            pending.clear();
                            *at = 0;
                        }
                        progress = true;
                    }
                    err::AGAIN | 0 => {}
                    e => return Err(Error::host(e)),
                }
            }
        }
        if !progress {
            rt::wait(&hs).await;
        }
    }
    Ok(false)
}

pub mod link {

    pub fn percent_encode(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }

    pub fn percent_decode(s: &str) -> String {
        let b = s.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' && i + 2 < b.len() {
                let hex = |c: u8| (c as char).to_digit(16);
                if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                    continue;
                }
            }
            out.push(if b[i] == b'+' { b' ' } else { b[i] });
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct Link {
        pub scheme: String,
        pub user: String,
        pub password: Option<String>,
        pub host: String,
        pub port: Option<u16>,
        pub path: String,
        pub query: Vec<(String, String)>,
        pub name: String,
    }

    impl Link {
        pub fn parse(s: &str) -> Option<Self> {
            let (scheme, rest) = s.trim().split_once("://")?;
            let (rest, name) = rest.split_once('#').unwrap_or((rest, ""));
            let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
            let (auth, path) = match rest.find('/') {
                Some(i) => (&rest[..i], &rest[i..]),
                None => (rest, ""),
            };
            let (user, hostport) = match auth.rsplit_once('@') {
                Some((u, h)) => (u, h),
                None => ("", auth),
            };
            let (user, password) = match user.split_once(':') {
                Some((u, p)) => (u, Some(percent_decode(p))),
                None => (user, None),
            };
            let (host, port) = if let Some(h) = hostport.strip_prefix('[') {
                let (h, rest) = h.split_once(']')?;
                (h, rest.strip_prefix(':'))
            } else {
                match hostport.rsplit_once(':') {
                    Some((h, p)) => (h, Some(p)),
                    None => (hostport, None),
                }
            };
            let port = match port {
                Some(p) => Some(p.parse().ok()?),
                None => None,
            };
            Some(Self {
                scheme: scheme.to_ascii_lowercase(),
                user: percent_decode(user),
                password,
                host: host.to_string(),
                port,
                path: path.to_string(),
                query: query
                    .split('&')
                    .filter(|kv| !kv.is_empty())
                    .map(|kv| match kv.split_once('=') {
                        Some((k, v)) => (percent_decode(k), percent_decode(v)),
                        None => (percent_decode(kv), String::new()),
                    })
                    .collect(),
                name: percent_decode(name),
            })
        }

        pub fn parse_as(s: &str, schemes: &[&str], other: &str) -> crate::Result<Self> {
            let l = Self::parse(s).ok_or_else(|| crate::Error::invalid("not a link"))?;
            if schemes.contains(&l.scheme.as_str()) { Ok(l) } else { Err(crate::Error::invalid(other)) }
        }

        pub fn get(&self, k: &str) -> Option<&str> {
            self.query.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
        }

        pub fn any(&self, ks: &[&str]) -> Option<&str> {
            ks.iter().find_map(|k| self.get(k))
        }

        pub fn flag(&self, ks: &[&str]) -> bool {
            matches!(self.any(ks), Some("1" | "true" | "yes"))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn links_split() {
            let l = Link::parse("tuic://u%3Ax:p%40ss@[2001:db8::1]:8443/p?a=1&b=x%20y&c#My%20name").unwrap();
            assert_eq!((l.user.as_str(), l.password.as_deref()), ("u:x", Some("p@ss")));
            assert_eq!((l.host.as_str(), l.port), ("2001:db8::1", Some(8443)));
            assert_eq!((l.get("b"), l.get("c"), l.name.as_str(), l.path.as_str()), (Some("x y"), Some(""), "My name", "/p"));
            assert!(Link::parse("x://h:notaport").is_none());
            assert_eq!(percent_decode("%zz%4"), "%zz%4");
            assert_eq!(percent_decode("я%20"), "я ");
            assert_eq!(percent_encode("a b/ц"), "a%20b%2F%D1%86");
        }
    }
}

pub mod sync {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::task::{Poll, Waker};

    #[derive(Default)]
    pub struct Mutex {
        locked: Cell<bool>,
        waiters: RefCell<VecDeque<Waker>>,
    }

    pub struct Guard<'a>(&'a Mutex);

    impl Mutex {
        pub fn new() -> Self {
            Self::default()
        }

        pub async fn lock(&self) -> Guard<'_> {
            std::future::poll_fn(|cx| {
                if !self.locked.get() {
                    self.locked.set(true);
                    return Poll::Ready(Guard(self));
                }
                self.waiters.borrow_mut().push_back(cx.waker().clone());
                Poll::Pending
            })
            .await
        }
    }

    impl Drop for Guard<'_> {
        fn drop(&mut self) {
            self.0.locked.set(false);
            let ws: Vec<Waker> = self.0.waiters.borrow_mut().drain(..).collect();
            for w in ws {
                w.wake();
            }
        }
    }
}

pub mod crypto {
    use super::{Result, check, done, sys};
    pub use crate::abi::{aead, cipher, hash, mac, sig};

    pub fn hash(alg: u32, data: &[u8]) -> Vec<u8> {
        let mut out = [0u8; 64];
        let n = unsafe { sys::hash(alg, data.as_ptr(), data.len(), out.as_mut_ptr(), out.len()) };
        out[..n.max(0) as usize].to_vec()
    }

    pub fn mac(alg: u32, key: &[u8], data: &[u8]) -> Vec<u8> {
        let mut out = [0u8; 64];
        let n = unsafe { sys::mac(alg, key.as_ptr(), key.len(), data.as_ptr(), data.len(), out.as_mut_ptr(), out.len()) };
        out[..n.max(0) as usize].to_vec()
    }

    pub fn hkdf(alg: u32, salt: &[u8], ikm: &[u8], info: &[u8], out: &mut [u8]) -> Result<()> {
        done(unsafe {
            sys::hkdf(alg, salt.as_ptr(), salt.len(), ikm.as_ptr(), ikm.len(), info.as_ptr(), info.len(), out.as_mut_ptr(), out.len())
        })
    }

    pub fn seal(alg: u32, key: &[u8], nonce: &[u8], aad: &[u8], buf: &mut Vec<u8>) -> Result<()> {
        let len = buf.len();
        buf.resize(len + 16, 0);
        done(unsafe {
            sys::seal(alg, key.as_ptr(), key.len(), nonce.as_ptr(), nonce.len(), aad.as_ptr(), aad.len(), buf.as_mut_ptr(), len, buf.len())
        })
    }

    pub fn open(alg: u32, key: &[u8], nonce: &[u8], aad: &[u8], buf: &mut [u8]) -> Result<usize> {
        check(unsafe {
            sys::unseal(alg, key.as_ptr(), key.len(), nonce.as_ptr(), nonce.len(), aad.as_ptr(), aad.len(), buf.as_mut_ptr(), buf.len())
        })
    }

    pub fn apply(alg: u32, key: &[u8], iv: &[u8], buf: &mut [u8]) -> Result<()> {
        done(unsafe { sys::cipher(alg, key.as_ptr(), key.len(), iv.as_ptr(), iv.len(), buf.as_mut_ptr(), buf.len()) })
    }

    pub fn x25519_public(secret: &[u8; 32]) -> [u8; 32] {
        let mut out = [0u8; 32];
        unsafe { sys::x25519(secret.as_ptr(), std::ptr::null(), 0, out.as_mut_ptr()) };
        out
    }

    pub fn x25519(secret: &[u8; 32], public: &[u8; 32]) -> Result<[u8; 32]> {
        let mut out = [0u8; 32];
        check(unsafe { sys::x25519(secret.as_ptr(), public.as_ptr(), 32, out.as_mut_ptr()) })?;
        Ok(out)
    }

    pub fn verify(alg: u32, key: &[u8], msg: &[u8], signature: &[u8]) -> bool {
        unsafe { sys::verify(alg, key.as_ptr(), key.len(), msg.as_ptr(), msg.len(), signature.as_ptr(), signature.len()) == 0 }
    }

    pub fn random_key() -> [u8; 32] {
        super::random_bytes()
    }
}

pub mod kv {
    use super::{Result, done, fetch, sys};

    pub fn get(key: &str) -> Option<Vec<u8>> {
        let mut missing = false;
        let v = fetch(|p, c| {
            let r = unsafe { sys::kv_get(key.as_ptr(), key.len(), p, c) };
            missing = r < 0;
            r
        });
        (!missing).then_some(v)
    }

    pub fn set(key: &str, value: &[u8]) -> Result<()> {
        done(unsafe { sys::kv_set(key.as_ptr(), key.len(), value.as_ptr(), value.len()) })
    }

    pub fn remove(key: &str) -> Result<()> {
        done(unsafe { sys::kv_set(key.as_ptr(), key.len(), std::ptr::null(), usize::MAX) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_parse() {
        let t = Target::parse(&[3, 9, b'a', b'.', b'e', b'x', b'a', b'm', b'p', b'l', b'e', 1, 187]).unwrap();
        assert_eq!((t.host.as_str(), t.port, t.ip), ("a.example", 443, None));
        let t = Target::parse(&[1, 1, 2, 3, 4, 0, 53]).unwrap();
        assert_eq!((t.host.as_str(), t.port), ("1.2.3.4", 53));
        assert!(Target::parse(&[3, 5, b'a']).is_none());
        let mut o = Vec::new();
        put_socket_addr(&mut o, "[2001:db8::1]:443".parse().unwrap());
        o.push(7);
        let (a, n) = take_socket_addr(&o).unwrap();
        assert_eq!((a.to_string().as_str(), &o[n..]), ("[2001:db8::1]:443", &[7u8][..]));
    }
}

pub mod b64 {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn encode(data: &[u8]) -> String {
        let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
        for chunk in data.chunks(3) {
            let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }

    pub fn decode(s: &str) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut acc = 0u32;
        let mut bits = 0;
        for c in s.trim().bytes() {
            let v = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' | b'-' => 62,
                b'/' | b'_' => 63,
                b'=' => break,
                _ => return None,
            };
            acc = (acc << 6) | u32::from(v);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
            }
        }
        Some(out)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn round_trip() {
            for s in [&b""[..], b"f", b"fo", b"foo", b"foob", &[0xff, 0x00, 0x7f, 0x80]] {
                assert_eq!(super::decode(&super::encode(s)).unwrap(), s);
            }
            assert_eq!(super::encode(b"foobar"), "Zm9vYmFy");
            assert_eq!(super::encode(b"fo"), "Zm8=");
        }
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

pub fn rfc3339(unix_ms: u64) -> String {
    let secs = unix_ms / 1000;
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

pub fn parse_rfc3339(s: &str) -> Option<u64> {
    let s = s.trim();
    let num = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hh, mm, ss) = (num(11, 13).unwrap_or(0), num(14, 16).unwrap_or(0), num(17, 19).unwrap_or(0));
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86400 + hh * 3600 + mm * 60 + ss).ok()
}

#[cfg(test)]
mod time_tests {
    #[test]
    fn dates_round_trip() {
        assert_eq!(super::rfc3339(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(super::rfc3339(1_796_169_600_000), "2026-12-02T00:00:00.000Z");
        assert_eq!(super::parse_rfc3339("2026-12-02T00:00:00+00:00"), Some(1_796_169_600));
        assert_eq!(super::parse_rfc3339("2000-03-01T12:30:05Z"), Some(951_913_805));
    }
}

pub fn json_from_slice(b: &[u8]) -> Option<Value> {
    serde_json::from_slice(b).ok()
}
