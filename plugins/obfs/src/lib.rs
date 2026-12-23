use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rynet_plugin_sdk::{self as sdk, Config, Conn, Plugin, b64};

sdk::manifest!("../manifest.json");

const CHUNK: usize = 1 << 14;

pub fn http_request(host: &str, port: u16, uri: &str, body: &[u8], key: &[u8; 16], ua: (u32, u32)) -> Vec<u8> {
    let host = if port == 80 { host.to_string() } else { format!("{host}:{port}") };
    let mut o = format!(
        "GET {uri} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: curl/7.{}.{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nContent-Length: {}\r\n\r\n",
        ua.0,
        ua.1,
        b64::encode(key).replace('+', "-").replace('/', "_"),
        body.len()
    )
    .into_bytes();
    o.extend_from_slice(body);
    o
}

pub fn client_hello(data: &[u8], server: &str, unix: u32, random: &[u8; 28], sid: &[u8; 32]) -> Vec<u8> {
    let (d, s) = (data.len(), server.len());
    let mut b = Vec::with_capacity(217 + d + s);
    b.extend_from_slice(&[22, 3, 1]);
    b.extend_from_slice(&((212 + d + s) as u16).to_be_bytes());
    b.extend_from_slice(&[1, 0]);
    b.extend_from_slice(&((208 + d + s) as u16).to_be_bytes());
    b.extend_from_slice(&[3, 3]);
    b.extend_from_slice(&unix.to_be_bytes());
    b.extend_from_slice(random);
    b.push(32);
    b.extend_from_slice(sid);
    b.extend_from_slice(&[0x00, 0x38]);
    b.extend_from_slice(&[
        0xc0, 0x2c, 0xc0, 0x30, 0x00, 0x9f, 0xcc, 0xa9, 0xcc, 0xa8, 0xcc, 0xaa, 0xc0, 0x2b, 0xc0, 0x2f, 0x00, 0x9e, 0xc0, 0x24, 0xc0, 0x28,
        0x00, 0x6b, 0xc0, 0x23, 0xc0, 0x27, 0x00, 0x67, 0xc0, 0x0a, 0xc0, 0x14, 0x00, 0x39, 0xc0, 0x09, 0xc0, 0x13, 0x00, 0x33, 0x00, 0x9d,
        0x00, 0x9c, 0x00, 0x3d, 0x00, 0x3c, 0x00, 0x35, 0x00, 0x2f, 0x00, 0xff,
    ]);
    b.extend_from_slice(&[1, 0]);
    b.extend_from_slice(&((79 + d + s) as u16).to_be_bytes());
    b.extend_from_slice(&[0x00, 0x23]);
    b.extend_from_slice(&(d as u16).to_be_bytes());
    b.extend_from_slice(data);
    b.extend_from_slice(&[0x00, 0x00]);
    b.extend_from_slice(&((s + 5) as u16).to_be_bytes());
    b.extend_from_slice(&((s + 3) as u16).to_be_bytes());
    b.push(0);
    b.extend_from_slice(&(s as u16).to_be_bytes());
    b.extend_from_slice(server.as_bytes());
    b.extend_from_slice(&[0x00, 0x0b, 0x00, 0x04, 0x03, 0x01, 0x00, 0x02]);
    b.extend_from_slice(&[0x00, 0x0a, 0x00, 0x0a, 0x00, 0x08, 0x00, 0x1d, 0x00, 0x17, 0x00, 0x19, 0x00, 0x18]);
    b.extend_from_slice(&[
        0x00, 0x0d, 0x00, 0x20, 0x00, 0x1e, 0x06, 0x01, 0x06, 0x02, 0x06, 0x03, 0x05, 0x01, 0x05, 0x02, 0x05, 0x03, 0x04, 0x01, 0x04, 0x02,
        0x04, 0x03, 0x03, 0x01, 0x03, 0x02, 0x03, 0x03, 0x02, 0x01, 0x02, 0x02, 0x02, 0x03,
    ]);
    b.extend_from_slice(&[0x00, 0x16, 0x00, 0x00, 0x00, 0x17, 0x00, 0x00]);
    b
}

pub struct TlsDown {
    st: Down,
}

enum Down {
    Skip(usize),
    Len(Vec<u8>),
    Data(usize),
}

impl Default for TlsDown {
    fn default() -> Self {
        Self { st: Down::Skip(105) }
    }
}

impl TlsDown {
    pub fn feed(&mut self, mut input: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(input.len());
        while !input.is_empty() {
            match &mut self.st {
                Down::Skip(n) => {
                    let k = (*n).min(input.len());
                    *n -= k;
                    input = &input[k..];
                    if *n == 0 {
                        self.st = Down::Len(Vec::with_capacity(2));
                    }
                }
                Down::Len(h) => {
                    h.push(input[0]);
                    input = &input[1..];
                    if h.len() == 2 {
                        let len = usize::from(u16::from_be_bytes([h[0], h[1]]));
                        self.st = if len == 0 { Down::Skip(3) } else { Down::Data(len) };
                    }
                }
                Down::Data(left) => {
                    let k = (*left).min(input.len());
                    out.extend_from_slice(&input[..k]);
                    *left -= k;
                    input = &input[k..];
                    if *left == 0 {
                        self.st = Down::Skip(3);
                    }
                }
            }
        }
        out
    }
}

pub fn tls_records(data: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(data.len() + data.len() / CHUNK * 5 + 5);
    for c in data.chunks(CHUNK) {
        o.extend_from_slice(&[0x17, 3, 3]);
        o.extend_from_slice(&(c.len() as u16).to_be_bytes());
        o.extend_from_slice(c);
    }
    o
}

struct Obfs {
    tls: bool,
    host: Option<String>,
    uri: String,
}

impl Plugin for Obfs {
    fn init(cfg: Config) -> sdk::Result<Self> {
        let tls = match cfg.text("obfs").as_deref() {
            None | Some("http") => false,
            Some("tls") => true,
            Some(m) => return Err(sdk::Error::invalid(&format!("unknown obfs mode {m}"))),
        };
        let uri = cfg.text("obfs-uri").unwrap_or_else(|| "/".into());
        Ok(Self { tls, host: cfg.text("obfs-host"), uri: if uri.starts_with('/') { uri } else { format!("/{uri}") } })
    }

    async fn stream_transport(self: Rc<Self>, conn: Conn) {
        let t = conn.target();
        let host = self.host.clone().unwrap_or_else(|| t.host.clone());
        let s = match sdk::transport().await {
            Ok(s) => s,
            Err(e) => return conn.reject(&e.to_string()),
        };
        conn.accept();
        if self.tls {
            let first = Cell::new(true);
            let down = RefCell::new(TlsDown::default());
            let r = sdk::pump(
                &conn,
                &s,
                |d| {
                    if first.replace(false) {
                        let (head, rest) = d.split_at(d.len().min(CHUNK));
                        let random = sdk::random_bytes();
                        let sid = sdk::random_bytes();
                        let mut o = client_hello(head, &host, (sdk::unix_ms() / 1000) as u32, &random, &sid);
                        o.extend(tls_records(rest));
                        *d = o;
                    } else {
                        *d = tls_records(d);
                    }
                },
                |d| *d = down.borrow_mut().feed(d),
            )
            .await;
            if let Err(e) = r {
                sdk::debug!("tls relay: {e}");
            }
            return;
        }
        let sent = Cell::new(false);
        let head = RefCell::new(Some(Vec::<u8>::new()));
        let key = sdk::random_bytes();
        let ua = (sdk::random_u32() % 54, sdk::random_u32() % 2);
        let r = sdk::pump_then_splice(
            conn,
            s,
            |d| {
                if !sent.replace(true) {
                    *d = http_request(&host, t.port, &self.uri, d, &key, ua);
                }
            },
            |d| {
                let mut h = head.borrow_mut();
                if let Some(buf) = h.as_mut() {
                    buf.extend_from_slice(d);
                    match buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        Some(i) => {
                            *d = buf.split_off(i + 4);
                            *h = None;
                        }
                        None if buf.len() > 16 * 1024 => {
                            *d = std::mem::take(buf);
                            *h = None;
                        }
                        None => d.clear(),
                    }
                }
            },
            || sent.get() && head.borrow().is_none(),
        )
        .await;
        if let Err(e) = r {
            sdk::debug!("http relay: {e}");
        }
    }
}

sdk::export!(Obfs);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_request_looks_like_sing_box() {
        let r = String::from_utf8(http_request("bing.com", 8388, "/", b"DATA", &[0; 16], (7, 1))).unwrap();
        assert!(r.starts_with("GET / HTTP/1.1\r\nHost: bing.com:8388\r\nUser-Agent: curl/7.7.1\r\nUpgrade: websocket\r\n"));
        assert!(r.ends_with("Sec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==\r\nContent-Length: 4\r\n\r\nDATA"));
        assert!(String::from_utf8(http_request("h", 80, "/x", b"", &[0; 16], (0, 0))).unwrap().contains("Host: h\r\n"));
        assert!(
            String::from_utf8(http_request("h", 80, "/", b"", &[0xfb; 16], (0, 0))).unwrap().contains("Key: -_v7-_v7-_v7-_v7-_v7-w==\r\n")
        );
    }

    #[test]
    fn client_hello_lengths_add_up() {
        let h = client_hello(b"payload", "example.com", 1, &[0; 28], &[0; 32]);
        assert_eq!(usize::from(u16::from_be_bytes([h[3], h[4]])), h.len() - 5);
        assert_eq!(usize::from(u16::from_be_bytes([h[7], h[8]])), h.len() - 9);
        let ext = 9 + 2 + 32 + 1 + 32 + 2 + 56 + 2;
        assert_eq!(usize::from(u16::from_be_bytes([h[ext], h[ext + 1]])), h.len() - ext - 2);
        assert_eq!(&h[ext + 6..ext + 13], b"payload");
    }

    #[test]
    fn tls_records_round_trip_in_any_slices() {
        let mut server = vec![0x16; 105];
        let data: Vec<u8> = (0..40_000u32).map(|i| i as u8).collect();
        let recs = tls_records(&data);
        server.extend_from_slice(&recs[3..]);
        for step in [1, 7, 4096, 100_000] {
            let mut d = TlsDown::default();
            let mut got = Vec::new();
            for c in server.chunks(step) {
                got.extend(d.feed(c));
            }
            assert_eq!(got.len(), data.len(), "step {step}");
            assert!(got == data);
        }
    }
}
