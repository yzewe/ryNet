use rynet_plugin_sdk::{self as sdk, crypto};

pub const INIT_LEN: usize = 148;
pub const RESP_LEN: usize = 92;
pub const COOKIE_LEN: usize = 64;
pub const DATA_HEAD: usize = 16;
pub const DATA_MIN: usize = DATA_HEAD + 16;
const TRAILER_WINDOW: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Msg {
    Init = 0,
    Resp = 1,
    Cookie = 2,
    Data = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range(pub u32, pub u32);

impl Range {
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let (a, b) = match s.split_once('-') {
            Some((a, b)) => (a.trim().parse().ok()?, b.trim().parse().ok()?),
            None => {
                let v = s.parse().ok()?;
                (v, v)
            }
        };
        (a <= b).then_some(Self(a, b))
    }

    pub fn contains(&self, v: u32) -> bool {
        self.0 <= v && v <= self.1
    }

    pub fn overlaps(&self, o: &Range) -> bool {
        self.0 <= o.1 && o.0 <= self.1
    }

    pub fn pick(&self) -> u32 {
        sdk::random_range(self.0, self.1)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tag {
    Bytes(Vec<u8>),
    Rand(usize),
    Chars(usize),
    Digits(usize),
    Time,
}

pub fn parse_tags(s: &str) -> Result<Vec<Tag>, String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        let end = rest[start..].find('>').ok_or("missing >")? + start;
        let mut parts = rest[start + 1..end].split_whitespace();
        let key = parts.next().ok_or("empty tag")?;
        let val = parts.next().unwrap_or("");
        let n = || {
            val.parse::<usize>()
                .map_err(|_| format!("<{key}> needs a size"))
                .and_then(|n| if n <= 1500 { Ok(n) } else { Err(format!("<{key} {n}> is too big")) })
        };
        out.push(match key {
            "b" => {
                let h = val.strip_prefix("0x").unwrap_or(val);
                if h.is_empty() || h.len() % 2 != 0 {
                    return Err("<b> needs an even hex string".into());
                }
                Tag::Bytes(sdk::unhex(h).ok_or("<b> is not hex")?)
            }
            "r" => Tag::Rand(n()?),
            "rc" => Tag::Chars(n()?),
            "rd" => Tag::Digits(n()?),
            "t" => Tag::Time,
            "d" | "ds" | "dz" => Tag::Bytes(Vec::new()),
            k => return Err(format!("unknown tag <{k}>")),
        });
        rest = &rest[end + 1..];
    }
    Ok(out)
}

fn build(tags: &[Tag]) -> Vec<u8> {
    let mut o = Vec::new();
    for t in tags {
        match t {
            Tag::Bytes(b) => o.extend_from_slice(b),
            Tag::Rand(n) => {
                let at = o.len();
                o.resize(at + n, 0);
                sdk::random(&mut o[at..]);
            }
            Tag::Chars(n) => {
                const A: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
                o.extend((0..*n).map(|_| A[sdk::random_u32() as usize % A.len()]));
            }
            Tag::Digits(n) => o.extend((0..*n).map(|_| b'0' + (sdk::random_u32() % 10) as u8)),
            Tag::Time => o.extend_from_slice(&((sdk::unix_ms() / 1000) as u32).to_be_bytes()),
        }
    }
    o
}

#[derive(Debug, Clone)]
pub struct Obf {
    pub jc: u32,
    pub jmin: u32,
    pub jmax: u32,
    pub pad: [usize; 4],
    pub head: [Range; 4],
    pub ipackets: Vec<Vec<Tag>>,
    pub hp: Option<[u8; 32]>,
    pub trailers: bool,
    pub reserved: Option<[u8; 3]>,
}

impl Default for Obf {
    fn default() -> Self {
        Self {
            jc: 0,
            jmin: 0,
            jmax: 0,
            pad: [0; 4],
            head: [Range(1, 1), Range(2, 2), Range(3, 3), Range(4, 4)],
            ipackets: Vec::new(),
            hp: None,
            trailers: false,
            reserved: None,
        }
    }
}

impl Obf {
    pub fn check(&self) -> Result<(), String> {
        if self.jmin > self.jmax {
            return Err("Jmin is over Jmax".into());
        }
        for i in 0..4 {
            for j in i + 1..4 {
                if self.head[i].overlaps(&self.head[j]) {
                    return Err(format!("H{} and H{} overlap", i + 1, j + 1));
                }
            }
        }
        if self.pad[0] + INIT_LEN == self.pad[1] + RESP_LEN {
            return Err("S1 + 56 must not equal S2".into());
        }
        if self.hp.is_some() && self.pad.iter().any(|&s| s < 12) {
            return Err("header protection needs S1..S4 of at least 12".into());
        }
        Ok(())
    }

    fn type_bytes(&self, m: Msg) -> [u8; 4] {
        let mut b = self.head[m as usize].pick().to_le_bytes();
        if let Some(r) = self.reserved {
            b[1..].copy_from_slice(&r);
        }
        b
    }

    fn type_of(&self, raw: [u8; 4]) -> u32 {
        if self.reserved.is_some() { u32::from(raw[0]) } else { u32::from_le_bytes(raw) }
    }

    fn keystream(&self, salt: &[u8], buf: &mut [u8]) {
        if let Some(k) = &self.hp {
            let mut iv = [0u8; 16];
            iv[4..].copy_from_slice(&salt[..12]);
            let _ = crypto::apply(crypto::cipher::CHACHA20, k, &iv, buf);
        }
    }

    fn mask(&self, p: &mut [u8], pad: usize, ks: &mut [u8]) {
        let (salt, body) = p.split_at_mut(pad);
        self.keystream(salt, ks);
        body.iter_mut().zip(ks).for_each(|(b, k)| *b ^= *k);
    }

    pub fn stamp(&self, m: Msg, msg: &mut [u8]) {
        msg[..4].copy_from_slice(&self.type_bytes(m));
    }

    pub fn wrap_handshake(&self, m: Msg, msg: &[u8]) -> Vec<u8> {
        let pad = self.pad[m as usize];
        let mut out = vec![0u8; pad];
        sdk::random(&mut out);
        out.extend_from_slice(msg);
        if self.hp.is_some() {
            self.mask(&mut out, pad, &mut vec![0u8; msg.len()]);
        }
        if self.trailers && out.len() < TRAILER_WINDOW {
            let n = sdk::random_u32() as usize % (TRAILER_WINDOW - out.len());
            let at = out.len();
            out.resize(at + n, 0);
            sdk::random(&mut out[at..]);
        }
        out
    }

    pub fn data_head(&self, receiver: u32, counter: u64) -> Vec<u8> {
        let pad = self.pad[3];
        let mut out = vec![0u8; pad];
        sdk::random(&mut out);
        out.extend_from_slice(&self.type_bytes(Msg::Data));
        out.extend_from_slice(&receiver.to_le_bytes());
        out.extend_from_slice(&counter.to_le_bytes());
        out
    }

    pub fn protect_data(&self, p: &mut [u8]) {
        if self.hp.is_some() {
            self.mask(p, self.pad[3], &mut [0u8; DATA_HEAD]);
        }
    }

    pub fn classify<'a>(&self, p: &'a mut [u8]) -> Option<(Msg, &'a mut [u8])> {
        let mut ks4 = [0u8; 4];
        if self.hp.is_some() {
            if p.len() < 12 {
                return None;
            }
            self.keystream(&p[..12], &mut ks4);
        }
        let ty = |p: &[u8], pad: usize| {
            let mut b = [0u8; 4];
            b.copy_from_slice(&p[pad..pad + 4]);
            b.iter_mut().zip(ks4).for_each(|(b, k)| *b ^= k);
            self.type_of(b)
        };
        for (m, len) in [(Msg::Init, INIT_LEN), (Msg::Resp, RESP_LEN), (Msg::Cookie, COOKIE_LEN)] {
            let pad = self.pad[m as usize];
            let fits = p.len() == pad + len || (self.trailers && p.len() > pad + len);
            if fits && self.head[m as usize].contains(ty(p, pad)) {
                if self.hp.is_some() {
                    self.mask(p, pad, &mut vec![0u8; len]);
                }
                return Some((m, &mut p[pad..pad + len]));
            }
        }
        let pad = self.pad[3];
        if p.len() >= pad + DATA_MIN && self.head[3].contains(ty(p, pad)) {
            if self.hp.is_some() {
                self.mask(p, pad, &mut [0u8; DATA_HEAD]);
            }
            return Some((Msg::Data, &mut p[pad..]));
        }
        None
    }

    pub fn preamble(&self) -> Vec<Vec<u8>> {
        let mut out: Vec<Vec<u8>> = self.ipackets.iter().map(|t| build(t)).filter(|p| !p.is_empty()).collect();
        for _ in 0..self.jc {
            let n = self.jmin + if self.jmax > self.jmin { sdk::random_u32() % (self.jmax - self.jmin) } else { 0 };
            let mut j = vec![0u8; n as usize];
            sdk::random(&mut j);
            out.push(j);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_and_tags() {
        assert_eq!(Range::parse("123-456"), Some(Range(123, 456)));
        assert_eq!(Range::parse(" 7 "), Some(Range(7, 7)));
        assert_eq!(Range::parse("9-1"), None);
        assert!(Range(1, 4).overlaps(&Range(4, 9)) && !Range(1, 3).overlaps(&Range(4, 9)));
        assert_eq!(parse_tags("<b 0xc0ffee><r 10><t>").unwrap(), vec![Tag::Bytes(vec![0xc0, 0xff, 0xee]), Tag::Rand(10), Tag::Time]);
        assert_eq!(parse_tags("<rc 3> <rd 2><d>").unwrap(), vec![Tag::Chars(3), Tag::Digits(2), Tag::Bytes(vec![])]);
        assert!(parse_tags("<b 0xabc>").is_err());
        assert!(parse_tags("<x 1>").is_err());
        assert!(parse_tags("<r 1").is_err());
    }

    #[test]
    fn plain_wireguard_is_classified_by_size_and_type() {
        let o = Obf::default();
        let mut resp = vec![0u8; RESP_LEN];
        resp[0] = 2;
        assert_eq!(o.classify(&mut resp).map(|(m, b)| (m, b.len())), Some((Msg::Resp, RESP_LEN)));
        let mut data = vec![0u8; 80];
        data[0] = 4;
        assert_eq!(o.classify(&mut data).map(|(m, b)| (m, b.len())), Some((Msg::Data, 80)));
        let mut junk = vec![9u8; 80];
        assert!(o.classify(&mut junk).is_none());
        let w = Obf { reserved: Some([1, 2, 3]), ..Obf::default() };
        let mut d = vec![0u8; 40];
        d[..4].copy_from_slice(&[4, 1, 2, 3]);
        assert_eq!(w.classify(&mut d).map(|(m, _)| m), Some(Msg::Data));
    }

    #[test]
    fn amnezia_paddings_and_headers() {
        let o = Obf { pad: [15, 18, 20, 23], head: [Range(100, 200), Range(300, 400), Range(500, 600), Range(700, 800)], ..Obf::default() };
        o.check().unwrap();
        let mut resp = vec![0u8; 18 + RESP_LEN];
        resp[18..22].copy_from_slice(&350u32.to_le_bytes());
        let (m, body) = o.classify(&mut resp).unwrap();
        assert_eq!((m, body.len(), u32::from_le_bytes(body[..4].try_into().unwrap())), (Msg::Resp, RESP_LEN, 350));
        let mut data = vec![0u8; 23 + 60];
        data[23..27].copy_from_slice(&750u32.to_le_bytes());
        assert_eq!(o.classify(&mut data).map(|(m, b)| (m, b.len())), Some((Msg::Data, 60)));
        let bad = Obf { head: [Range(1, 5), Range(5, 6), Range(7, 7), Range(8, 8)], ..Obf::default() };
        assert!(bad.check().unwrap_err().contains("H1 and H2"));
        let hp = Obf { hp: Some([0; 32]), pad: [15, 18, 20, 4], ..Obf::default() };
        assert!(hp.check().is_err());
    }
}
