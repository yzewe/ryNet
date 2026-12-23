use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::rc::Rc;

use rynet_plugin_sdk::{self as sdk, Config, Conn, Plugin, Target, UdpSession, Value, json};

sdk::manifest!("../manifest.json");

const VER: u8 = 5;
const CMD_AUTH: u8 = 0;
const CMD_CONNECT: u8 = 1;
const CMD_PACKET: u8 = 2;
const CMD_DISSOCIATE: u8 = 3;
const CMD_HEARTBEAT: u8 = 4;

const FRAG: usize = 1100;

pub fn parse_uuid(s: &str) -> Option<[u8; 16]> {
    if s.len() != 36 && s.len() != 32 {
        return None;
    }
    sdk::unhex(&s.replace('-', ""))?.try_into().ok()
}

pub fn put_addr(o: &mut Vec<u8>, host: &str, ip: Option<IpAddr>, port: u16) {
    match ip {
        Some(IpAddr::V4(a)) => {
            o.push(1);
            o.extend_from_slice(&a.octets());
        }
        Some(IpAddr::V6(a)) => {
            o.push(2);
            o.extend_from_slice(&a.octets());
        }
        None => {
            let h = &host.as_bytes()[..host.len().min(255)];
            o.push(0);
            o.push(h.len() as u8);
            o.extend_from_slice(h);
        }
    }
    o.extend_from_slice(&port.to_be_bytes());
}

pub fn take_addr(b: &[u8]) -> Option<(Option<SocketAddr>, usize)> {
    match *b.first()? {
        0xff => Some((None, 1)),
        0 => {
            let n = *b.get(1)? as usize;
            b.get(2 + n + 1)?;
            Some((None, 2 + n + 2))
        }
        1 => {
            let a: [u8; 4] = b.get(1..5)?.try_into().ok()?;
            Some((Some(SocketAddr::new(a.into(), u16::from_be_bytes([*b.get(5)?, *b.get(6)?]))), 7))
        }
        2 => {
            let a: [u8; 16] = b.get(1..17)?.try_into().ok()?;
            Some((Some(SocketAddr::new(a.into(), u16::from_be_bytes([*b.get(17)?, *b.get(18)?]))), 19))
        }
        _ => None,
    }
}

pub fn packets(assoc: u16, pkt: u16, dst: SocketAddr, data: &[u8], frag: usize) -> Vec<Vec<u8>> {
    let chunks: Vec<&[u8]> = if data.is_empty() { vec![data] } else { data.chunks(frag).collect() };
    let total = chunks.len().min(255) as u8;
    chunks
        .iter()
        .take(255)
        .enumerate()
        .map(|(i, c)| {
            let mut o = Vec::with_capacity(12 + 19 + c.len());
            o.extend_from_slice(&[VER, CMD_PACKET]);
            o.extend_from_slice(&assoc.to_be_bytes());
            o.extend_from_slice(&pkt.to_be_bytes());
            o.push(total);
            o.push(i as u8);
            o.extend_from_slice(&(c.len() as u16).to_be_bytes());
            if i == 0 {
                put_addr(&mut o, "", Some(dst.ip().to_canonical()), dst.port());
            } else {
                o.push(0xff);
            }
            o.extend_from_slice(c);
            o
        })
        .collect()
}

#[derive(Debug, PartialEq)]
pub struct Packet<'a> {
    pub assoc: u16,
    pub pkt: u16,
    pub total: u8,
    pub id: u8,
    pub addr: Option<SocketAddr>,
    pub data: &'a [u8],
}

pub fn parse_packet(b: &[u8]) -> Option<Packet<'_>> {
    if b.len() < 10 || b[0] != VER || b[1] != CMD_PACKET {
        return None;
    }
    let assoc = u16::from_be_bytes([b[2], b[3]]);
    let pkt = u16::from_be_bytes([b[4], b[5]]);
    let (total, id) = (b[6], b[7]);
    let size = u16::from_be_bytes([b[8], b[9]]) as usize;
    let (addr, n) = take_addr(&b[10..])?;
    let data = b.get(10 + n..10 + n + size)?;
    Some(Packet { assoc, pkt, total, id, addr, data })
}

#[derive(Default)]
pub struct Reassembly {
    parts: HashMap<(u16, u16), (Option<SocketAddr>, Vec<Option<Vec<u8>>>, u64)>,
}

impl Reassembly {
    pub fn push(&mut self, p: &Packet<'_>, now: u64) -> Option<(SocketAddr, Vec<u8>)> {
        if p.total <= 1 {
            return Some((p.addr?, p.data.to_vec()));
        }
        if p.id >= p.total {
            return None;
        }
        self.parts.retain(|_, v| now.saturating_sub(v.2) < 10_000);
        if self.parts.len() >= 64 && !self.parts.contains_key(&(p.assoc, p.pkt)) {
            return None;
        }
        let e = self.parts.entry((p.assoc, p.pkt)).or_insert_with(|| (None, vec![None; p.total as usize], now));
        if e.1.len() != p.total as usize {
            return None;
        }
        if p.id == 0 {
            e.0 = p.addr;
        }
        e.1[p.id as usize] = Some(p.data.to_vec());
        if e.1.iter().all(Option::is_some) {
            let (addr, parts, _) = self.parts.remove(&(p.assoc, p.pkt))?;
            return Some((addr?, parts.into_iter().flatten().flatten().collect()));
        }
        None
    }
}

struct Opts {
    host: String,
    port: u16,
    uuid: [u8; 16],
    password: String,
    sni: String,
    alpn: Vec<String>,
    cc: String,
    insecure: bool,
    pins: Vec<String>,
    native_udp: bool,
    heartbeat_ms: u32,
}

impl Opts {
    fn from(cfg: &Config) -> sdk::Result<Self> {
        let s = &cfg.settings;
        let text = |k: &str| s.get(k).and_then(Value::as_str).filter(|v| !v.is_empty()).map(String::from);
        let (host, port) = cfg.server()?;
        let uuid_s = text("uuid").ok_or_else(|| sdk::Error::invalid("uuid is required"))?;
        let uuid = parse_uuid(&uuid_s).ok_or_else(|| sdk::Error::invalid(format!("bad uuid `{uuid_s}`")))?;
        let mut alpn = cfg.list("alpn");
        if alpn.is_empty() {
            alpn = sdk::strings(s["tls"].get("alpn"));
        }
        if alpn.is_empty() {
            alpn = vec!["h3".into()];
        }
        let cc = text("congestion_control").or_else(|| text("congestion-control")).unwrap_or_else(|| "bbr".into());
        let heartbeat_ms = match s.get("heartbeat_ms").and_then(Value::as_i64) {
            Some(v) => v as u32,
            None => s.get("heartbeat").and_then(Value::as_str).and_then(parse_duration_ms).unwrap_or(10_000),
        };
        Ok(Self {
            sni: cfg.sni(&host),
            host,
            port,
            uuid,
            password: text("password").unwrap_or_default(),
            alpn,
            cc: if cc == "new_reno" || cc == "reno" { "reno".into() } else { "bbr".into() },
            insecure: cfg.insecure() || s.get("verify").and_then(Value::as_bool) == Some(false),
            pins: cfg.list("pins"),
            native_udp: text("udp_relay_mode").as_deref() != Some("quic"),
            heartbeat_ms,
        })
    }
}

pub fn parse_duration_ms(s: &str) -> Option<u32> {
    let s = s.trim();
    let (n, mul) = if let Some(v) = s.strip_suffix("ms") {
        (v, 1)
    } else if let Some(v) = s.strip_suffix('s') {
        (v, 1000)
    } else if let Some(v) = s.strip_suffix('m') {
        (v, 60_000)
    } else {
        (s, 1000)
    };
    n.trim().parse::<u32>().ok().map(|v| v.saturating_mul(mul))
}

struct Link {
    quic: sdk::Quic,
}

struct Tuic {
    o: Opts,
    link: RefCell<Option<Rc<Link>>>,
    dialing: sdk::sync::Mutex,
    sessions: RefCell<HashMap<u16, Rc<UdpSession>>>,
    next_assoc: Cell<u16>,
    next_pkt: Cell<u16>,
    frags: RefCell<Reassembly>,
}

impl Tuic {
    async fn link(self: &Rc<Self>) -> sdk::Result<Rc<Link>> {
        if let Some(l) = self.link.borrow().as_ref().filter(|l| l.quic.alive()) {
            return Ok(l.clone());
        }
        let _g = self.dialing.lock().await;
        if let Some(l) = self.link.borrow().as_ref().filter(|l| l.quic.alive()) {
            return Ok(l.clone());
        }
        let o = &self.o;
        let quic = sdk::quic(&sdk::QuicOpts {
            host: o.host.clone(),
            port: o.port,
            sni: o.sni.clone(),
            alpn: o.alpn.clone(),
            insecure: o.insecure,
            pins: o.pins.clone(),
            cc: o.cc.clone(),
            datagrams: true,
            idle_ms: 30_000,
            keepalive_ms: 0,
            incoming_bi: 0,
        })
        .await?;
        let mut token = [0u8; 32];
        quic.export_keying(&o.uuid, o.password.as_bytes(), &mut token)?;
        let auth = quic.open_uni().await?;
        let mut m = vec![VER, CMD_AUTH];
        m.extend_from_slice(&o.uuid);
        m.extend_from_slice(&token);
        auth.write_all(&m).await?;
        drop(auth);
        let link = Rc::new(Link { quic });
        *self.link.borrow_mut() = Some(link.clone());
        sdk::info!("connected to {}:{}", o.host, o.port);
        self.clone().start_readers(&link);
        Ok(link)
    }

    fn start_readers(self: Rc<Self>, link: &Rc<Link>) {
        let weak = Rc::downgrade(link);
        let me = self.clone();
        sdk::spawn(async move {
            let mut buf = vec![0u8; 65536];
            loop {
                let Some(l) = weak.upgrade() else { return };
                let n = match l.quic.recv_datagram(&mut buf).await {
                    Ok(n) => n,
                    Err(_) => return,
                };
                drop(l);
                me.deliver(&buf[..n]);
            }
        });
        let weak = Rc::downgrade(link);
        let me = self.clone();
        sdk::spawn(async move {
            loop {
                let Some(l) = weak.upgrade() else { return };
                let s = match l.quic.accept_uni().await {
                    Ok(s) => s,
                    Err(_) => return,
                };
                drop(l);
                let me = me.clone();
                sdk::spawn(async move {
                    let mut all = Vec::new();
                    let mut b = vec![0u8; 16384];
                    while let Ok(n) = s.read(&mut b).await {
                        if n == 0 || all.len() > 70_000 {
                            break;
                        }
                        all.extend_from_slice(&b[..n]);
                    }
                    me.deliver(&all);
                });
            }
        });
        if self.o.heartbeat_ms > 0 {
            let weak = Rc::downgrade(link);
            let every = self.o.heartbeat_ms.max(1000);
            sdk::spawn(async move {
                loop {
                    sdk::sleep(every).await;
                    let Some(l) = weak.upgrade() else { return };
                    if !l.quic.alive() || l.quic.send_datagram(&[VER, CMD_HEARTBEAT]).is_err() {
                        return;
                    }
                }
            });
        }
    }

    fn deliver(&self, d: &[u8]) {
        let Some(p) = parse_packet(d) else { return };
        let done = self.frags.borrow_mut().push(&p, sdk::now_ms());
        let Some((from, data)) = done else { return };
        let s = self.sessions.borrow().get(&p.assoc).cloned();
        if let Some(s) = s {
            let _ = s.send(from, &data);
        }
    }

    async fn send_packet(&self, link: &Link, assoc: u16, dst: SocketAddr, data: &[u8]) -> sdk::Result<()> {
        let pkt = self.next_pkt.get();
        self.next_pkt.set(pkt.wrapping_add(1));
        if self.o.native_udp {
            let whole = packets(assoc, pkt, dst, data, usize::MAX);
            match link.quic.send_datagram(&whole[0]) {
                Ok(()) => return Ok(()),
                Err(e) if e.code == sdk::abi::err::TOO_SMALL => {}
                Err(e) => return Err(e),
            }
            for p in packets(assoc, pkt, dst, data, FRAG) {
                link.quic.send_datagram(&p)?;
            }
            Ok(())
        } else {
            let s = link.quic.open_uni().await?;
            for p in packets(assoc, pkt, dst, data, usize::MAX) {
                s.write_all(&p).await?;
            }
            Ok(())
        }
    }
}

impl Plugin for Tuic {
    fn init(cfg: Config) -> sdk::Result<Self> {
        Ok(Self {
            o: Opts::from(&cfg)?,
            link: RefCell::new(None),
            dialing: sdk::sync::Mutex::new(),
            sessions: RefCell::new(HashMap::new()),
            next_assoc: Cell::new(sdk::random_u32() as u16),
            next_pkt: Cell::new(0),
            frags: RefCell::new(Reassembly::default()),
        })
    }

    async fn tcp(self: Rc<Self>, conn: Conn) {
        let t: Target = conn.target();
        let link = match self.link().await {
            Ok(l) => l,
            Err(e) => return conn.reject(&format!("tuic: {e}")),
        };
        let s = match link.quic.open_bi().await {
            Ok(s) => s,
            Err(e) => return conn.reject(&format!("tuic: {e}")),
        };
        let mut head = vec![VER, CMD_CONNECT];
        put_addr(&mut head, &t.host, t.ip, t.port);
        if let Err(e) = s.write_all(&head).await {
            return conn.reject(&format!("tuic: {e}"));
        }
        if let Err(e) = conn.splice(s) {
            sdk::error!("splice: {e}");
        }
    }

    async fn udp(self: Rc<Self>, session: UdpSession) {
        let link = match self.link().await {
            Ok(l) => l,
            Err(e) => return session.reject(&format!("tuic: {e}")),
        };
        let mut assoc = self.next_assoc.get();
        while self.sessions.borrow().contains_key(&assoc) {
            assoc = assoc.wrapping_add(1);
        }
        self.next_assoc.set(assoc.wrapping_add(1));
        let session = Rc::new(session);
        self.sessions.borrow_mut().insert(assoc, session.clone());
        let mut buf = Vec::new();
        while let Ok(dst) = session.recv(&mut buf).await {
            if let Err(e) = self.send_packet(&link, assoc, dst, &buf).await {
                sdk::warn!("udp: {e}");
                if !link.quic.alive() {
                    break;
                }
            }
        }
        self.sessions.borrow_mut().remove(&assoc);
        if link.quic.alive()
            && let Ok(s) = link.quic.open_uni().await
        {
            let mut m = vec![VER, CMD_DISSOCIATE];
            m.extend_from_slice(&assoc.to_be_bytes());
            let _ = s.write_all(&m).await;
        }
    }
}

sdk::export!(Tuic);

pub fn parse_link(link: &str) -> sdk::Result<Value> {
    let l = sdk::link::Link::parse(link).ok_or_else(|| sdk::Error::invalid("not a link"))?;
    let port = l.port.ok_or_else(|| sdk::Error::invalid("no port"))?;
    parse_uuid(&l.user).ok_or_else(|| sdk::Error::invalid("bad uuid"))?;
    let mut settings = json!({ "address": l.host, "port": port, "uuid": l.user, "password": l.password.clone().unwrap_or_default() });
    if let Some(v) = l.any(&["sni", "peer"]) {
        settings["sni"] = json!(v);
    }
    if let Some(v) = l.get("alpn") {
        settings["alpn"] = json!(v.split(',').map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>());
    }
    if let Some(v) = l.any(&["congestion_control", "congestion-control"]) {
        settings["congestion_control"] = json!(if matches!(v, "new_reno" | "cubic" | "bbr") { v } else { "bbr" });
    }
    if let Some(v) = l.any(&["udp_relay_mode", "udp-relay-mode"]) {
        settings["udp_relay_mode"] = json!(if v == "quic" { "quic" } else { "native" });
    }
    if l.flag(&["allow_insecure", "insecure", "allowInsecure"]) {
        settings["verify"] = json!(false);
    }
    Ok(json!({ "name": l.name, "outbound": { "protocol": "tuic", "settings": settings } }))
}

sdk::export_link_parser!(parse_link);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids_and_addresses() {
        assert_eq!(parse_uuid("8b775467-5bc8-4344-a79e-90d795f324de").unwrap()[0], 0x8b);
        assert!(parse_uuid("8b775467").is_none());
        let mut o = Vec::new();
        put_addr(&mut o, "a.example", None, 443);
        assert_eq!(o, [0, 9, b'a', b'.', b'e', b'x', b'a', b'm', b'p', b'l', b'e', 1, 187]);
        assert_eq!(take_addr(&o), Some((None, o.len())));
        let mut o = Vec::new();
        put_addr(&mut o, "", Some("1.2.3.4".parse().unwrap()), 53);
        assert_eq!(take_addr(&o).unwrap().0.unwrap().to_string(), "1.2.3.4:53");
    }

    #[test]
    fn packets_fragment_and_reassemble() {
        let dst: SocketAddr = "[2001:db8::1]:443".parse().unwrap();
        let data: Vec<u8> = (0..3000u32).map(|i| i as u8).collect();
        let ps = packets(7, 9, dst, &data, 1100);
        assert_eq!(ps.len(), 3);
        let parsed: Vec<Packet> = ps.iter().map(|p| parse_packet(p).unwrap()).collect();
        assert_eq!(parsed[0].addr, Some(dst));
        assert_eq!(parsed[1].addr, None);
        let mut r = Reassembly::default();
        assert!(r.push(&parsed[2], 0).is_none());
        assert!(r.push(&parsed[0], 0).is_none());
        assert_eq!(r.push(&parsed[1], 0), Some((dst, data.clone())));
        let one = packets(1, 1, dst, b"hi", 1100);
        assert_eq!(r.push(&parse_packet(&one[0]).unwrap(), 0), Some((dst, b"hi".to_vec())));
        assert_eq!(parse_packet(&one[0][..12]), None, "truncated");
    }

    #[test]
    fn links() {
        let v = parse_link("tuic://8b775467-5bc8-4344-a79e-90d795f324de:p%40ss@t.example:8443?sni=s.example&alpn=h3,h2&congestion_control=cubic&udp_relay_mode=quic&allow_insecure=1#My%20TUIC").unwrap();
        let s = &v["outbound"]["settings"];
        assert_eq!(v["name"], "My TUIC");
        assert_eq!(s["password"], "p@ss");
        assert_eq!((s["address"].as_str(), s["port"].as_u64()), (Some("t.example"), Some(8443)));
        assert_eq!(s["alpn"], json!(["h3", "h2"]));
        assert_eq!((s["udp_relay_mode"].as_str(), s["verify"].as_bool()), (Some("quic"), Some(false)));
        assert!(parse_link("tuic://bad@t.example:1").is_err());
        assert_eq!(parse_duration_ms("10s"), Some(10_000));
        assert_eq!(parse_duration_ms("250ms"), Some(250));
    }
}
