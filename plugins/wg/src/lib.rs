use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::task::{Poll, Waker};

use rynet_plugin_sdk::{self as sdk, Config, Plugin, Value, b64, crypto, json};

pub mod obf;
pub mod pipe;
use obf::{DATA_HEAD, INIT_LEN, Msg, Obf, Range};
use pipe::{Pipe, Route};


const CONSTRUCTION: &[u8] = b"Noise_IKpsk2_25519_ChaChaPoly_BLAKE2s";
const IDENTIFIER: &[u8] = b"WireGuard v1 zx2c4 Jason@zx2c4.com";
const LABEL_MAC1: &[u8] = b"mac1----";
const LABEL_COOKIE: &[u8] = b"cookie--";

const REKEY_AFTER: u64 = 120_000;
const REJECT_AFTER: u64 = 180_000;
const REKEY_TIMEOUT: u32 = 5_000;
const REKEY_ATTEMPT: u64 = 90_000;
const KEEPALIVE: u32 = 10_000;
const UNANSWERED: u64 = 15_000;
const COOKIE_TTL: u64 = 120_000;
const REKEY_AFTER_MESSAGES: u64 = 1 << 60;
const REJECT_AFTER_MESSAGES: u64 = u64::MAX - (1 << 13);
const QUEUE: usize = 256;
const ROUTE_KEY: &str = "wg.route";

fn blake2s(parts: &[&[u8]]) -> [u8; 32] {
    let v = crypto::hash(crypto::hash::BLAKE2S256, &parts.concat());
    let mut o = [0u8; 32];
    o.copy_from_slice(&v[..32]);
    o
}

fn mac16(key: &[u8], data: &[u8]) -> [u8; 16] {
    let v = crypto::mac(crypto::mac::BLAKE2S_KEYED_128, key, data);
    let mut o = [0u8; 16];
    o.copy_from_slice(&v[..16]);
    o
}

fn kdf<const N: usize>(ck: &[u8; 32], input: &[u8]) -> [[u8; 32]; N] {
    let mut out = vec![0u8; 32 * N];
    let _ = crypto::hkdf(crypto::hash::BLAKE2S256, ck, input, b"", &mut out);
    let mut r = [[0u8; 32]; N];
    for (i, k) in r.iter_mut().enumerate() {
        k.copy_from_slice(&out[i * 32..i * 32 + 32]);
    }
    r
}

fn nonce(counter: u64) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&counter.to_le_bytes());
    n
}

fn seal(key: &[u8; 32], counter: u64, aad: &[u8], plain: &[u8]) -> Vec<u8> {
    let mut b = plain.to_vec();
    let _ = crypto::seal(crypto::aead::CHACHA20_POLY1305, key, &nonce(counter), aad, &mut b);
    b
}

fn tai64n(unix_ms: u64) -> [u8; 12] {
    let mut t = [0u8; 12];
    t[..8].copy_from_slice(&(0x4000_0000_0000_000a + unix_ms / 1000).to_be_bytes());
    let nanos = ((unix_ms % 1000) * 1_000_000) as u32 & !0x00ff_ffff;
    t[8..].copy_from_slice(&nanos.to_be_bytes());
    t
}

pub fn ip_len(p: &[u8]) -> Option<usize> {
    let n = match p.first()? >> 4 {
        4 if p.len() >= 20 => usize::from(u16::from_be_bytes([p[2], p[3]])),
        6 if p.len() >= 40 => 40 + usize::from(u16::from_be_bytes([p[4], p[5]])),
        _ => return None,
    };
    (n <= p.len()).then_some(n)
}

#[derive(Default)]
struct Replay {
    top: u64,
    bits: [u64; 16],
    any: bool,
}

impl Replay {
    fn accept(&mut self, c: u64) -> bool {
        const W: u64 = 1024;
        if !self.any {
            self.any = true;
            self.top = c;
            self.bits = [0; 16];
            self.bits[0] = 1;
            return true;
        }
        if c > self.top {
            let shift = c - self.top;
            if shift >= W {
                self.bits = [0; 16];
            } else {
                for _ in 0..shift {
                    let mut carry = 0;
                    for w in self.bits.iter_mut() {
                        let next = *w >> 63;
                        *w = (*w << 1) | carry;
                        carry = next;
                    }
                }
            }
            self.top = c;
            self.bits[0] |= 1;
            return true;
        }
        let back = self.top - c;
        if back >= W {
            return false;
        }
        let (w, b) = ((back / 64) as usize, back % 64);
        if self.bits[w] >> b & 1 == 1 {
            return false;
        }
        self.bits[w] |= 1 << b;
        true
    }
}

struct Session {
    send: [u8; 32],
    recv: [u8; 32],
    local: u32,
    remote: u32,
    sent: u64,
    born: u64,
    replay: Replay,
}

struct Handshake {
    e: [u8; 32],
    h: [u8; 32],
    ck: [u8; 32],
    local: u32,
}

#[derive(Default)]
struct State {
    hs: Option<Handshake>,
    cur: Option<Session>,
    prev: Option<Session>,
    queue: VecDeque<Vec<u8>>,
    last_mac1: Option<[u8; 16]>,
    cookie: Option<([u8; 16], u64)>,
    last_sent: u64,
    last_seen: u64,
    last_data: u64,
    unanswered: Option<u64>,
    last_ts: u64,
}

#[derive(Debug)]
pub struct Settings {
    pub host: String,
    pub port: u16,
    pub private: [u8; 32],
    pub peer: [u8; 32],
    pub psk: [u8; 32],
    pub address: Vec<String>,
    pub dns: Vec<String>,
    pub mtu: u32,
    pub keepalive: u32,
    pub obf: Obf,
    pub routes: Vec<Route>,
}

pub struct Wg {
    s: Settings,
    public: [u8; 32],
    ss: [u8; 32],
    ck0: [u8; 32],
    h0: [u8; 32],
    mac1_peer: [u8; 32],
    mac1_self: [u8; 32],
    cookie_key: [u8; 32],
    st: RefCell<State>,
    sock: RefCell<Option<Rc<Pipe>>>,
    moved: Cell<Option<Waker>>,
    route: Cell<usize>,
    tun: RefCell<Option<Rc<sdk::Tun>>>,
    handshaking: Cell<bool>,
    keepalive_armed: Cell<bool>,
    answer_armed: Cell<bool>,
}

pub fn key32(s: &str) -> Option<[u8; 32]> {
    let s = s.trim();
    let v = if s.len() == 64 { sdk::unhex(s)? } else { b64::decode(s)? };
    v.try_into().ok()
}

pub fn settings(v: &Value, server: (String, u16)) -> Result<Settings, String> {
    let peer0 = v.pointer("/peers/0").cloned().unwrap_or(Value::Null);
    let get = |keys: &[&str]| -> Option<Value> {
        for k in keys {
            for src in [v, &peer0] {
                if let Some(o) = src.as_object() {
                    for (kk, vv) in o {
                        if kk.eq_ignore_ascii_case(k) && !vv.is_null() && vv.as_str() != Some("") {
                            return Some(vv.clone());
                        }
                    }
                }
            }
        }
        None
    };
    let text = |keys: &[&str]| get(keys).map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string()));
    let num = |keys: &[&str]| -> Result<Option<u64>, String> {
        match get(keys) {
            None => Ok(None),
            Some(Value::Number(n)) => n.as_u64().map(Some).ok_or_else(|| format!("{} is not a number", keys[0])),
            Some(Value::String(s)) => s.trim().parse().map(Some).map_err(|_| format!("{} is not a number", keys[0])),
            Some(_) => Err(format!("{} is not a number", keys[0])),
        }
    };
    let list_in = |keys: &[&str], top_only: bool| -> Vec<String> {
        let got = if top_only { keys.iter().find_map(|k| v.get(*k).filter(|x| !x.is_null()).cloned()) } else { get(keys) };
        match got {
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            Some(Value::String(s)) => s.split([',', '\n']).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            _ => Vec::new(),
        }
    };
    let list = |keys: &[&str]| list_in(keys, false);
    let private = key32(&text(&["private_key", "secretKey", "secret_key", "PrivateKey"]).ok_or("no private key")?)
        .ok_or("the private key is not 32 bytes of base64")?;
    let peer = key32(&text(&["peer_public_key", "public_key", "publicKey", "PublicKey"]).ok_or("no server public key")?)
        .ok_or("the server public key is not 32 bytes of base64")?;
    let psk = match text(&["pre_shared_key", "preSharedKey", "preshared_key", "PresharedKey"]) {
        Some(k) => key32(&k).ok_or("the pre-shared key is not 32 bytes of base64")?,
        None => [0; 32],
    };
    let mut address = list_in(&["local_address", "address", "Address"], true);
    address.retain(|a| a.split('/').next().is_some_and(|ip| ip.parse::<std::net::IpAddr>().is_ok()));
    if address.is_empty() {
        return Err("no tunnel address (local_address)".into());
    }
    let reserved = match get(&["reserved"]) {
        None => None,
        Some(Value::Array(a)) if a.len() == 3 => Some([0, 1, 2].map(|i| a[i].as_u64().unwrap_or(0) as u8)),
        Some(Value::String(s)) => {
            let parts: Vec<u8> = s.split(',').filter_map(|p| p.trim().parse().ok()).collect();
            match parts.len() {
                3 => Some([parts[0], parts[1], parts[2]]),
                _ => b64::decode(&s).filter(|b| b.len() == 3).map(|b| [b[0], b[1], b[2]]),
            }
        }
        Some(_) => return Err("reserved must be three numbers".into()),
    }
    .filter(|r| r != &[0, 0, 0]);
    let mut o = Obf { reserved, ..Obf::default() };
    o.jc = num(&["jc"])?.unwrap_or(0).min(128) as u32;
    o.jmin = num(&["jmin"])?.unwrap_or(0).min(1280) as u32;
    o.jmax = num(&["jmax"])?.unwrap_or(0).min(1280) as u32;
    for (i, k) in ["s1", "s2", "s3", "s4"].iter().enumerate() {
        o.pad[i] = num(&[k])?.unwrap_or(0).min(1280) as usize;
    }
    for (i, k) in ["h1", "h2", "h3", "h4"].iter().enumerate() {
        if let Some(t) = text(&[k]) {
            o.head[i] = Range::parse(&t).ok_or_else(|| format!("{} is not a number or a range", k.to_uppercase()))?;
        }
    }
    for k in ["i1", "i2", "i3", "i4", "i5"] {
        if let Some(t) = text(&[k]) {
            o.ipackets.push(obf::parse_tags(&t).map_err(|e| format!("{}: {e}", k.to_uppercase()))?);
        }
    }
    if let Some(k) = text(&["header_protection_key", "HeaderProtectionKey"]) {
        o.hp = Some(key32(&k).ok_or("the header protection key is not 32 bytes")?);
    }
    o.trailers = matches!(get(&["random_trailers"]), Some(Value::Bool(true))) || text(&["random_trailers"]).as_deref() == Some("1");
    o.check()?;
    let mtu = num(&["mtu", "MTU"])?.unwrap_or(1420).clamp(576, 9000) as u32;
    let keepalive =
        num(&["persistent_keepalive", "persistent_keepalive_interval", "keepAlive", "PersistentKeepalive"])?.unwrap_or(0).min(3600) as u32;
    let mut routes = pipe::routes(v.get("obfuscation"), &server.0, server.1)?;
    if routes.len() > 1
        && let Some(last) = sdk::kv::get(ROUTE_KEY).and_then(|b| String::from_utf8(b).ok())
        && let Some(i) = routes.iter().position(|r| r.mode.name() == last)
    {
        routes[..=i].rotate_right(1);
    }
    Ok(Settings { host: server.0, port: server.1, private, peer, psk, address, dns: list(&["dns", "DNS"]), mtu, keepalive, obf: o, routes })
}

impl Wg {
    fn set_sock(&self, p: Option<Rc<Pipe>>) {
        *self.sock.borrow_mut() = p;
        if let Some(w) = self.moved.take() {
            w.wake();
        }
    }

    async fn other_sock(&self, old: Option<&Rc<Pipe>>) -> Rc<Pipe> {
        std::future::poll_fn(|cx| match self.sock.borrow().as_ref() {
            Some(s) if old.is_none_or(|o| !Rc::ptr_eq(o, s)) => Poll::Ready(s.clone()),
            _ => {
                self.moved.set(Some(cx.waker().clone()));
                Poll::Pending
            }
        })
        .await
    }

    async fn keep_alive(self: Rc<Self>) {
        let every = u64::from(self.s.keepalive) * 1000;
        loop {
            let quiet = {
                let st = self.st.borrow();
                sdk::now_ms().saturating_sub(st.last_sent.max(st.last_seen))
            };
            if quiet >= every {
                self.outgoing(&[]);
                sdk::sleep(every as u32).await;
            } else {
                sdk::sleep((every - quiet) as u32).await;
            }
        }
    }

    fn send_udp(&self, p: &[u8]) {
        let s = self.sock.borrow().clone();
        if let Some(s) = s {
            s.try_send(p);
        }
    }

    async fn send_udp_wait(&self, p: &[u8]) {
        let s = self.sock.borrow().clone();
        if let Some(s) = s {
            let _ = s.send(p).await;
        }
    }

    fn make_init(&self, st: &mut State) -> Option<Vec<u8>> {
        let e = crypto::random_key();
        let e_pub = crypto::x25519_public(&e);
        let mut h = blake2s(&[&self.h0, &e_pub]);
        let [ck] = kdf::<1>(&self.ck0, &e_pub);
        let es = crypto::x25519(&e, &self.s.peer).ok()?;
        let [ck, k] = kdf::<2>(&ck, &es);
        let stat = seal(&k, 0, &h, &self.public);
        h = blake2s(&[&h, &stat]);
        let [ck, k] = kdf::<2>(&ck, &self.ss);
        let now = sdk::unix_ms().max(st.last_ts + 20);
        st.last_ts = now;
        let ts = seal(&k, 0, &h, &tai64n(now));
        h = blake2s(&[&h, &ts]);
        let local = sdk::random_u32();
        let mut msg = vec![0u8; INIT_LEN];
        self.s.obf.stamp(Msg::Init, &mut msg);
        msg[4..8].copy_from_slice(&local.to_le_bytes());
        msg[8..40].copy_from_slice(&e_pub);
        msg[40..88].copy_from_slice(&stat);
        msg[88..116].copy_from_slice(&ts);
        let mac1 = mac16(&self.mac1_peer, &msg[..116]);
        msg[116..132].copy_from_slice(&mac1);
        st.last_mac1 = Some(mac1);
        if let Some((cookie, at)) = st.cookie
            && sdk::now_ms() - at < COOKIE_TTL
        {
            let mac2 = mac16(&cookie, &msg[..132]);
            msg[132..148].copy_from_slice(&mac2);
        }
        st.hs = Some(Handshake { e, h, ck, local });
        Some(self.s.obf.wrap_handshake(Msg::Init, &msg))
    }

    fn on_response(&self, msg: &[u8]) -> bool {
        let mut st = self.st.borrow_mut();
        let Some(hs) = st.hs.as_ref() else { return false };
        let sender = u32::from_le_bytes(msg[4..8].try_into().unwrap());
        let receiver = u32::from_le_bytes(msg[8..12].try_into().unwrap());
        if receiver != hs.local || mac16(&self.mac1_self, &msg[..60]) != msg[60..76] {
            return false;
        }
        let e_r: [u8; 32] = msg[12..44].try_into().unwrap();
        let h = blake2s(&[&hs.h, &e_r]);
        let [ck] = kdf::<1>(&hs.ck, &e_r);
        let (Ok(ee), Ok(se)) = (crypto::x25519(&hs.e, &e_r), crypto::x25519(&self.s.private, &e_r)) else { return false };
        let [ck] = kdf::<1>(&ck, &ee);
        let [ck] = kdf::<1>(&ck, &se);
        let [ck, tau, k] = kdf::<3>(&ck, &self.s.psk);
        let h = blake2s(&[&h, &tau]);
        let mut empty = msg[44..60].to_vec();
        if crypto::open(crypto::aead::CHACHA20_POLY1305, &k, &nonce(0), &h, &mut empty).is_err() {
            sdk::warn!("handshake response did not authenticate (wrong keys or PSK?)");
            return false;
        }
        let [send, recv] = kdf::<2>(&ck, b"");
        let local = hs.local;
        st.hs = None;
        st.unanswered = None;
        st.prev = st.cur.take();
        st.cur = Some(Session { send, recv, local, remote: sender, sent: 0, born: sdk::now_ms(), replay: Replay::default() });
        if self.s.routes.len() > 1 {
            let mode = self.sock.borrow().as_ref().map(|p| p.route.clone());
            if let Some(r) = mode {
                sdk::debug!("handshake done via {}", r.label());
                let _ = sdk::kv::set(ROUTE_KEY, r.mode.name().as_bytes());
            }
        } else {
            sdk::debug!("handshake done");
        }
        true
    }

    fn on_cookie(&self, msg: &[u8]) {
        let mut st = self.st.borrow_mut();
        let (Some(hs), Some(mac1)) = (st.hs.as_ref(), st.last_mac1) else { return };
        if u32::from_le_bytes(msg[4..8].try_into().unwrap()) != hs.local {
            return;
        }
        let mut c = msg[32..64].to_vec();
        let mut nonce24 = [0u8; 24];
        nonce24.copy_from_slice(&msg[8..32]);
        if let Ok(16) = crypto::open(crypto::aead::XCHACHA20_POLY1305, &self.cookie_key, &nonce24, &mac1, &mut c) {
            let mut cookie = [0u8; 16];
            cookie.copy_from_slice(&c[..16]);
            st.cookie = Some((cookie, sdk::now_ms()));
            sdk::debug!("server is under load: got a cookie");
        }
    }

    fn seal_packet(&self, st: &mut State, pkt: &[u8]) -> Option<Vec<u8>> {
        let now = sdk::now_ms();
        let s = st.cur.as_mut().filter(|s| now - s.born < REJECT_AFTER && s.sent < REJECT_AFTER_MESSAGES)?;
        let counter = s.sent;
        s.sent += 1;
        let mtu = self.s.mtu as usize;
        let len = pkt.len();
        let padded = if len >= mtu { len } else { len.div_ceil(16).saturating_mul(16).min(mtu) };
        let mut plain = Vec::with_capacity(padded + 16);
        plain.extend_from_slice(pkt);
        plain.resize(padded, 0);
        let _ = crypto::seal(crypto::aead::CHACHA20_POLY1305, &s.send, &nonce(counter), b"", &mut plain);
        let mut out = self.s.obf.data_head(s.remote, counter);
        out.extend_from_slice(&plain);
        self.s.obf.protect_data(&mut out);
        st.last_sent = now;
        Some(out)
    }

    fn prepare(self: &Rc<Self>, pkt: &[u8]) -> Option<Vec<u8>> {
        let now = sdk::now_ms();
        let mut st = self.st.borrow_mut();
        let stale = st.cur.as_ref().is_none_or(|s| now - s.born >= REKEY_AFTER || s.sent >= REKEY_AFTER_MESSAGES);
        let out = self.seal_packet(&mut st, pkt);
        if out.is_none() && !pkt.is_empty() {
            if st.queue.len() >= QUEUE {
                st.queue.pop_front();
            }
            st.queue.push_back(pkt.to_vec());
        }
        let waits = out.is_some() && !pkt.is_empty();
        if waits {
            st.unanswered.get_or_insert(now);
        }
        drop(st);
        if stale {
            self.kick();
        }
        if waits {
            self.await_answer();
        }
        out
    }

    fn await_answer(self: &Rc<Self>) {
        if self.answer_armed.replace(true) {
            return;
        }
        let me = self.clone();
        sdk::spawn(async move {
            loop {
                let Some(since) = me.st.borrow().unanswered else { break };
                let waited = sdk::now_ms() - since;
                if waited >= UNANSWERED {
                    sdk::debug!("no answer for 15 s, a new handshake");
                    me.st.borrow_mut().unanswered = None;
                    me.kick();
                    break;
                }
                sdk::sleep((UNANSWERED - waited) as u32).await;
            }
            me.answer_armed.set(false);
        });
    }

    fn outgoing(self: &Rc<Self>, pkt: &[u8]) {
        if let Some(out) = self.prepare(pkt) {
            self.send_udp(&out);
        }
    }

    fn flush(self: &Rc<Self>) {
        let queued: Vec<Vec<u8>> = self.st.borrow_mut().queue.drain(..).collect();
        if queued.is_empty() {
            self.outgoing(&[]);
        }
        for p in queued {
            self.outgoing(&p);
        }
    }

    fn kick(self: &Rc<Self>) {
        if self.handshaking.replace(true) {
            return;
        }
        let me = self.clone();
        sdk::spawn(async move {
            let start = sdk::now_ms();
            let mut tries = 0;
            loop {
                if me.st.borrow().cur.as_ref().is_some_and(|s| s.born >= start) {
                    break;
                }
                if tries > 0 && me.s.routes.len() > 1 {
                    me.next_route().await;
                }
                tries += 1;
                if sdk::now_ms() - start > REKEY_ATTEMPT {
                    sdk::warn!("no handshake with {}:{} for 90 s", me.s.host, me.s.port);
                    me.st.borrow_mut().queue.clear();
                    break;
                }
                for p in me.s.obf.preamble() {
                    me.send_udp_wait(&p).await;
                }
                let init = me.make_init(&mut me.st.borrow_mut());
                match init {
                    Some(p) => me.send_udp_wait(&p).await,
                    None => sdk::error!("the server public key is invalid"),
                }
                sdk::sleep(REKEY_TIMEOUT + sdk::random_range(0, 333)).await;
            }
            me.handshaking.set(false);
        });
    }

    fn incoming(self: &Rc<Self>, p: &mut [u8]) {
        let Some((kind, msg)) = self.s.obf.classify(p) else { return };
        match kind {
            Msg::Resp => {
                if self.on_response(msg) {
                    self.flush();
                }
            }
            Msg::Cookie => self.on_cookie(msg),
            Msg::Init => {}
            Msg::Data => self.on_data(msg),
        }
    }

    fn on_data(self: &Rc<Self>, msg: &mut [u8]) {
        let receiver = u32::from_le_bytes(msg[4..8].try_into().unwrap());
        let counter = u64::from_le_bytes(msg[8..16].try_into().unwrap());
        let now = sdk::now_ms();
        let n = {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            let Some(s) = [st.cur.as_mut(), st.prev.as_mut()].into_iter().flatten().find(|s| s.local == receiver) else { return };
            if now - s.born >= REJECT_AFTER {
                return;
            }
            let body = &mut msg[DATA_HEAD..];
            let Ok(n) = crypto::open(crypto::aead::CHACHA20_POLY1305, &s.recv, &nonce(counter), b"", body) else { return };
            if !s.replay.accept(counter) {
                return;
            }
            st.unanswered = None;
            st.last_seen = now;
            n
        };
        if n == 0 {
            return;
        }
        let pkt = &msg[DATA_HEAD..DATA_HEAD + n];
        let Some(len) = ip_len(pkt) else { return };
        if let Some(t) = self.tun.borrow().as_ref() {
            let _ = t.send(&pkt[..len]);
        }
        let rekey = {
            let mut st = self.st.borrow_mut();
            st.last_data = now;
            st.cur.as_ref().is_some_and(|s| now - s.born >= REJECT_AFTER - REKEY_AFTER / 4 - u64::from(REKEY_TIMEOUT))
        };
        if rekey {
            self.kick();
        }
        if !self.keepalive_armed.replace(true) {
            let me = self.clone();
            sdk::spawn(async move {
                sdk::sleep(KEEPALIVE).await;
                me.keepalive_armed.set(false);
                let quiet = {
                    let st = me.st.borrow();
                    st.last_sent < st.last_data
                };
                if quiet {
                    me.outgoing(&[]);
                }
            });
        }
    }

    async fn connect_udp(&self) {
        let mut refused = 0;
        let mut pause = 2000;
        loop {
            let r = &self.s.routes[self.route.get() % self.s.routes.len()];
            match Pipe::open(r, &self.public, &self.s.peer).await {
                Ok(p) => {
                    if self.s.routes.len() > 1 {
                        sdk::debug!("trying {}", r.label());
                    }
                    self.set_sock(Some(Rc::new(p)));
                    return;
                }
                Err(e) => {
                    let unsupported = e.code == sdk::abi::err::UNSUPPORTED;
                    if unsupported {
                        refused += 1;
                    }
                    if self.s.routes.len() > 1 {
                        self.route.set(self.route.get() + 1);
                        if unsupported && refused < self.s.routes.len() {
                            sdk::debug!("{}: {e}", r.label());
                            continue;
                        }
                    }
                    if unsupported {
                        refused = 0;
                        sdk::error!("{e}");
                        sdk::sleep(30_000).await;
                        continue;
                    }
                    sdk::warn!("{}: {e}", r.label());
                    sdk::sleep(pause).await;
                    pause = (pause * 2).min(16_000);
                }
            }
        }
    }

    async fn next_route(&self) {
        self.route.set(self.route.get() + 1);
        self.set_sock(None);
        self.connect_udp().await;
    }
}

impl Plugin for Wg {
    fn init(cfg: Config) -> sdk::Result<Self> {
        let s = settings(&cfg.settings, cfg.server()?).map_err(|e| sdk::Error::invalid(&e))?;
        let public = crypto::x25519_public(&s.private);
        let ss = crypto::x25519(&s.private, &s.peer).map_err(|_| sdk::Error::invalid("the server public key is invalid"))?;
        let ck0 = blake2s(&[CONSTRUCTION]);
        let h0 = blake2s(&[&blake2s(&[&ck0, IDENTIFIER]), &s.peer]);
        Ok(Self {
            public,
            ss,
            ck0,
            h0,
            mac1_peer: blake2s(&[LABEL_MAC1, &s.peer]),
            mac1_self: blake2s(&[LABEL_MAC1, &public]),
            cookie_key: blake2s(&[LABEL_COOKIE, &s.peer]),
            s,
            st: RefCell::new(State::default()),
            sock: RefCell::new(None),
            moved: Cell::new(None),
            route: Cell::new(0),
            tun: RefCell::new(None),
            handshaking: Cell::new(false),
            keepalive_armed: Cell::new(false),
            answer_armed: Cell::new(false),
        })
    }

    async fn start(self: Rc<Self>) {
        let tun = match sdk::tun(&sdk::TunOpts { address: self.s.address.clone(), mtu: self.s.mtu, dns: self.s.dns.clone() }) {
            Ok(t) => Rc::new(t),
            Err(e) => return sdk::error!("tun: {e}"),
        };
        *self.tun.borrow_mut() = Some(tun.clone());
        self.connect_udp().await;
        self.kick();
        let me = self.clone();
        sdk::spawn(async move {
            let mut buf = vec![0u8; 65536];
            let mut sock = me.other_sock(None).await;
            loop {
                match sdk::race(sock.recv(&mut buf), me.other_sock(Some(&sock))).await {
                    Ok(Ok(n)) => me.incoming(&mut buf[..n]),
                    Ok(Err(e)) => {
                        if me.sock.borrow().as_ref().is_some_and(|s| Rc::ptr_eq(s, &sock)) {
                            sdk::warn!("{}: {e}", sock.route.label());
                            me.set_sock(None);
                            sdk::sleep(1000).await;
                            me.connect_udp().await;
                        }
                        sock = me.other_sock(Some(&sock)).await;
                    }
                    Err(next) => sock = next,
                }
            }
        });
        if self.s.keepalive > 0 {
            sdk::spawn(self.clone().keep_alive());
        }
        let mut buf = vec![0u8; 65536];
        loop {
            match tun.recv(&mut buf).await {
                Ok(n) => {
                    if let Some(out) = self.prepare(&buf[..n]) {
                        self.send_udp_wait(&out).await;
                    }
                }
                Err(e) => return sdk::debug!("tun: {e}"),
            }
        }
    }
}


pub fn parse_link(link: &str) -> sdk::Result<Value> {
    let l = sdk::link::Link::parse_as(link, &["wireguard", "wg", "awg"], "not a wireguard link")?;
    let private = l.any(&["privatekey", "private_key", "secretkey"]).map(String::from).unwrap_or_else(|| l.user.clone());
    let mut s = json!({
        "server": l.host,
        "server_port": l.port.unwrap_or(51820),
        "private_key": private,
        "peer_public_key": l.any(&["publickey", "public_key", "peer_public_key", "pk"]).unwrap_or_default(),
        "local_address": l.any(&["address", "ip", "local_address"]).unwrap_or_default(),
    });
    let map = [
        (&["presharedkey", "pre_shared_key", "psk"][..], "pre_shared_key"),
        (&["reserved"], "reserved"),
        (&["mtu"], "mtu"),
        (&["keepalive", "persistent_keepalive"], "persistent_keepalive"),
        (&["dns"], "dns"),
        (&["jc"], "jc"),
        (&["jmin"], "jmin"),
        (&["jmax"], "jmax"),
        (&["s1"], "s1"),
        (&["s2"], "s2"),
        (&["s3"], "s3"),
        (&["s4"], "s4"),
        (&["h1"], "h1"),
        (&["h2"], "h2"),
        (&["h3"], "h3"),
        (&["h4"], "h4"),
        (&["i1"], "i1"),
        (&["i2"], "i2"),
        (&["i3"], "i3"),
        (&["i4"], "i4"),
        (&["i5"], "i5"),
        (&["header_protection_key", "hpk"], "header_protection_key"),
    ];
    for (from, to) in map {
        if let Some(v) = l.any(from) {
            s[to] = json!(v);
        }
    }
    let proto = if l.scheme == "awg" || s.get("jc").is_some() || s.get("h1").is_some() { "amneziawg" } else { "wireguard" };
    settings(&s, (l.host.clone(), l.port.unwrap_or(51820))).map_err(|e| sdk::Error::invalid(&e))?;
    Ok(json!({ "name": l.name, "outbound": { "protocol": proto, "settings": s } }))
}


#[cfg(test)]
mod tests {
    use super::*;

    const K1: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
    const K2: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

    #[test]
    fn link_with_encoded_key_and_query_values() {
        let link = "wireguard://OyZR2NmKi7fNSjMzkg%2Bk4QGt4IZ%2BQAveXFK1%2BBhccug%3D@192.0.2.10:20820?publickey=xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg%3D&address=10.8.0.2%2F32&mtu=1420&dns=1.1.1.1#WG";
        let v = parse_link(link).unwrap();
        assert_eq!(v["outbound"]["protocol"], "wireguard");
        assert_eq!(v["outbound"]["settings"]["private_key"], "OyZR2NmKi7fNSjMzkg+k4QGt4IZ+QAveXFK1+Bhccug=");
        assert_eq!(v["name"], "WG");
    }

    #[test]
    fn keys_and_ip_lengths() {
        assert_eq!(key32(K1).unwrap()[0], 0xc8);
        assert_eq!(key32(&"ab".repeat(32)).unwrap(), [0xab; 32]);
        assert!(key32("short").is_none());
        let mut v4 = vec![0x45, 0, 0, 28];
        v4.resize(48, 0);
        assert_eq!(ip_len(&v4), Some(28));
        let mut v6 = vec![0x60, 0, 0, 0, 0, 8];
        v6.resize(64, 0);
        assert_eq!(ip_len(&v6), Some(48));
        assert_eq!(ip_len(&[0x45, 0, 0, 200]), None);
        assert_eq!(&tai64n(1_700_000_000_123)[..8], &(0x4000_0000_0000_000a_u64 + 1_700_000_000).to_be_bytes());
    }

    #[test]
    fn replay_window() {
        let mut r = Replay::default();
        assert!(r.accept(5));
        assert!(!r.accept(5));
        assert!(r.accept(3) && r.accept(4) && !r.accept(3));
        assert!(r.accept(2000));
        assert!(!r.accept(5), "fell out of the window");
        assert!(r.accept(1999) && !r.accept(1999));
        assert!(r.accept(1100) && !r.accept(976));
    }

    #[test]
    fn all_three_config_shapes() {
        let ours = json!({ "private_key": K1, "peer_public_key": K2, "local_address": ["10.0.0.2/32"], "jc": 4, "jmin": 40, "jmax": 70, "s1": 15, "s2": 18, "h1": "100-200", "i1": "<b 0x01><r 4>" });
        let s = settings(&ours, ("h".into(), 1)).unwrap();
        assert_eq!((s.obf.jc, s.obf.pad[1], s.obf.head[0], s.obf.ipackets.len()), (4, 18, Range(100, 200), 1));
        let xray = json!({ "secretKey": K1, "address": ["10.0.0.2/32", "fd00::2/128"], "peers": [{ "publicKey": K2, "endpoint": "h:1", "keepAlive": 25 }], "reserved": [1, 2, 3], "mtu": 1280 });
        let s = settings(&xray, ("h".into(), 1)).unwrap();
        assert_eq!((s.address.len(), s.keepalive, s.mtu, s.obf.reserved), (2, 25, 1280, Some([1, 2, 3])));
        let sb = json!({ "private_key": K1, "address": ["172.16.0.2/32"], "peers": [{ "address": "engage.cloudflareclient.com", "port": 2408, "public_key": K2, "reserved": "AQID" }] });
        let s = settings(&sb, ("h".into(), 1)).unwrap();
        assert_eq!((s.address, s.obf.reserved), (vec!["172.16.0.2/32".to_string()], Some([1, 2, 3])));
        assert!(settings(&json!({ "private_key": K1, "peer_public_key": K2 }), ("h".into(), 1)).unwrap_err().contains("address"));
        assert!(
            settings(
                &json!({ "private_key": K1, "peer_public_key": K2, "local_address": "10.0.0.2", "h1": "1-5", "h2": "4" }),
                ("h".into(), 1)
            )
            .unwrap_err()
            .contains("overlap")
        );
    }

    #[test]
    fn links() {
        let v = parse_link(&format!(
            "wireguard://{}@1.2.3.4:51820?publickey={}&address=10.0.0.2%2F32&reserved=1,2,3&mtu=1280#WARP",
            K1.replace('+', "%2B").replace('/', "%2F").replace('=', "%3D"),
            K2.replace('+', "%2B").replace('/', "%2F").replace('=', "%3D")
        ))
        .unwrap();
        assert_eq!(v["outbound"]["protocol"], "wireguard");
        assert_eq!(v["outbound"]["settings"]["private_key"], K1);
        assert_eq!(v["outbound"]["settings"]["reserved"], "1,2,3");
        assert_eq!(v["name"], "WARP");
        let a = parse_link(&format!(
            "awg://{}@h:1?publickey={}&address=10.0.0.2&jc=3&s1=20",
            K1.replace('+', "%2B").replace('/', "%2F").replace('=', "%3D"),
            K2.replace('+', "%2B").replace('/', "%2F").replace('=', "%3D")
        ))
        .unwrap();
        assert_eq!(a["outbound"]["protocol"], "amneziawg");
        assert!(parse_link("wireguard://x@h:1?publickey=y").is_err());
    }
}
