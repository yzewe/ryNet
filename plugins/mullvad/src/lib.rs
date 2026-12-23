use std::rc::Rc;

use rynet_plugin_sdk::{self as sdk, Config, Plugin, ServerList, Value, b64, crypto, json};
use rynet_wg::Wg;

#[cfg(not(feature = "mock"))]
sdk::manifest!("../manifest.json");
#[cfg(feature = "mock")]
sdk::manifest!("../manifest.mock.json");

const API: &str = match option_env!("MULLVAD_API") {
    Some(a) => a,
    None => "https://api.mullvad.net",
};
const DEVICE: &str = "device";

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub private: String,
    pub v4: String,
    pub v6: String,
    pub account: String,
}

impl Device {
    fn to_json(&self) -> Value {
        json!({ "private": self.private, "v4": self.v4, "v6": self.v6, "account": self.account })
    }

    fn public(&self) -> String {
        let secret: [u8; 32] = b64::decode(&self.private).and_then(|k| k.try_into().ok()).unwrap_or_default();
        b64::encode(&crypto::x25519_public(&secret))
    }

    fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            private: v["private"].as_str()?.into(),
            v4: v["v4"].as_str()?.into(),
            v6: v["v6"].as_str().unwrap_or_default().into(),
            account: v["account"].as_str().unwrap_or_default().into(),
        })
    }
}

pub fn account_number(raw: &str) -> sdk::Result<String> {
    let n: String = raw.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    if n.len() != 16 || !n.bytes().all(|b| b.is_ascii_digit()) {
        return Err(sdk::Error::invalid(sdk::t("Номер аккаунта — 16 цифр. Проверьте его на mullvad.net", "The account number has 16 digits. Check it at mullvad.net")));
    }
    Ok(n)
}

fn tag(account: &str) -> String {
    sdk::hex(&crypto::hash(crypto::hash::SHA256, account.as_bytes())[..8])
}

fn stored() -> Option<Device> {
    Device::from_json(&sdk::json_from_slice(&sdk::kv::get(DEVICE)?)?)
}

fn odd_answer() -> String {
    sdk::t("Mullvad ответил с ошибкой. Повторите позже", "Mullvad answered with an error. Try again later")
}

fn api_error(status: u16, body: &[u8]) -> sdk::Error {
    let v = sdk::json_from_slice(body).unwrap_or(Value::Null);
    let code = v["code"].as_str().or_else(|| v["error"].as_str()).unwrap_or_default();
    let text = match (status, code) {
        (_, "MAX_DEVICES_REACHED") => sdk::t("На аккаунте уже 5 устройств. Удалите одно на mullvad.net", "This account already has 5 devices. Remove one at mullvad.net"),
        (_, "INVALID_ACCOUNT") | (401 | 404, _) => sdk::t("Mullvad не нашёл такой номер. Проверьте цифры", "Mullvad doesn't know this number. Check the digits"),
        (429, _) => sdk::t("Mullvad просит подождать. Повторите через минуту", "Mullvad asks to wait. Try again in a minute"),
        _ => format!("{} (HTTP {status})", odd_answer()),
    };
    sdk::Error::new(text)
}

async fn call(method: &str, path: &str, token: Option<&str>, body: Option<Value>) -> sdk::Result<Value> {
    let auth = token.map(|t| format!("Bearer {t}"));
    let mut headers = vec![("Content-Type", "application/json"), ("Accept", "application/json")];
    if let Some(a) = &auth {
        headers.push(("Authorization", a.as_str()));
    }
    let body = body.map(|b| b.to_string());
    let (status, _, reply) = sdk::http(method, &format!("{API}{path}"), &headers, body.as_deref()).await?;
    if !(200..300).contains(&status) {
        return Err(api_error(status, &reply));
    }
    Ok(sdk::json_from_slice(&reply).unwrap_or(Value::Null))
}

async fn token(account: &str) -> sdk::Result<String> {
    let v = call("POST", "/auth/v1/token", None, Some(json!({ "account_number": account }))).await?;
    v["access_token"].as_str().map(String::from).ok_or_else(|| sdk::Error::new(odd_answer()))
}

async fn register(account: &str, token: &str) -> sdk::Result<Device> {
    let secret = crypto::random_key();
    let public = crypto::x25519_public(&secret);
    let v = call("POST", "/accounts/v1/devices", Some(token), Some(json!({ "pubkey": b64::encode(&public), "hijack_dns": false }))).await?;
    let v4 = v["ipv4_address"].as_str().ok_or_else(|| sdk::Error::new(odd_answer()))?;
    let d = Device {
        private: b64::encode(&secret),
        v4: v4.into(),
        v6: v["ipv6_address"].as_str().unwrap_or_default().into(),
        account: tag(account),
    };
    sdk::kv::set(DEVICE, d.to_json().to_string().as_bytes())?;
    sdk::info!("registered a Mullvad device, address {}", d.v4);
    Ok(d)
}

fn flag(country: &str) -> String {
    country
        .bytes()
        .filter(u8::is_ascii_alphabetic)
        .take(2)
        .filter_map(|b| char::from_u32(0x1F1E6 + u32::from(b.to_ascii_uppercase() - b'A')))
        .collect()
}

pub fn links(relays: &Value, per_city: bool, owned_only: bool, port: u16) -> Vec<String> {
    let locations = &relays["locations"];
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for r in relays["wireguard"]["relays"].as_array().into_iter().flatten() {
        if r["active"] == Value::Bool(false) || owned_only && r["owned"] != Value::Bool(true) {
            continue;
        }
        let (Some(host), Some(ip), Some(key), Some(loc)) =
            (r["hostname"].as_str(), r["ipv4_addr_in"].as_str(), r["public_key"].as_str(), r["location"].as_str())
        else {
            continue;
        };
        if per_city && !seen.insert(loc.to_string()) {
            continue;
        }
        let l = &locations[loc];
        let place = [l["city"].as_str(), l["country"].as_str()].into_iter().flatten().collect::<Vec<_>>().join(", ");
        let name = if per_city { format!("{} {place}", flag(loc)) } else { format!("{} {place} · {host}", flag(loc)) };
        let mut extra = String::new();
        if r["features"].get("lwo").is_some() {
            extra.push_str("&lwo=1");
        }
        let ss: Vec<&str> = r["shadowsocks_extra_addr_in"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|a| !a.contains(':')).take(2).collect();
        if !ss.is_empty() {
            extra.push_str(&format!("&ss={}", ss.join(",")));
        }
        out.push(format!("mullvad://{ip}:{port}?pk={}&relay={host}{extra}#{}", sdk::link::percent_encode(key), sdk::link::percent_encode(name.trim())));
    }
    out
}

async fn servers(cfg: Config) -> sdk::Result<ServerList> {
    let account = account_number(cfg.global["account"].as_str().unwrap_or_default())?;
    let t = token(&account).await?;
    match stored() {
        Some(d) if d.account == tag(&account) => {
            if let Ok(list) = call("GET", "/accounts/v1/devices", Some(&t), None).await
                && let Some(devices) = list.as_array()
                && !devices.iter().any(|v| v["pubkey"].as_str() == Some(d.public().as_str()))
            {
                sdk::info!("the Mullvad device was removed from the account, registering a new one");
                register(&account, &t).await?;
            }
        }
        _ => {
            register(&account, &t).await?;
        }
    }
    let me = call("GET", "/accounts/v1/accounts/me", Some(&t), None).await.unwrap_or(Value::Null);
    let expire = me["expiry"].as_str().and_then(sdk::parse_rfc3339);
    let relays = call("GET", "/app/v1/relays", None, None).await?;
    let port = cfg.global["port"].as_str().and_then(|p| p.parse().ok()).unwrap_or(51820);
    let list = links(&relays, cfg.global["per_city"].as_str() != Some("all"), cfg.global["owned"] == Value::Bool(true), port);
    if list.is_empty() {
        return Err(sdk::Error::new(sdk::t("Mullvad не прислал серверы. Повторите позже", "Mullvad sent no servers. Try again later")));
    }
    Ok(ServerList { links: list, title: Some("Mullvad".into()), expire, info: None })
}

sdk::export_servers!(servers);

const UDP2TCP_PORTS: [u16; 3] = [443, 80, 5001];
const SS_PORTS: (u16, u16) = (51900, 51949);

pub fn obfuscation(mode: &str, server: &Value, host: &str, port: u16, pick: usize) -> Value {
    let lwo = server["lwo"] == Value::Bool(true);
    let dedicated: Vec<&str> = server["ss"].as_str().unwrap_or_default().split(',').map(str::trim).filter(|a| !a.is_empty()).collect();
    let ss = match dedicated.get(pick % dedicated.len().max(1)) {
        Some(a) => json!({ "mode": "shadowsocks", "server": a, "port": 1024 + pick % 64000 }),
        None => json!({ "mode": "shadowsocks", "server": host, "port": usize::from(SS_PORTS.0) + pick % usize::from(SS_PORTS.1 - SS_PORTS.0 + 1) }),
    };
    let tcp = |p: u16| json!({ "mode": "tcp", "port": p });
    let routes: Vec<Value> = match mode {
        "off" => vec![],
        "lwo" if lwo => vec![json!({ "mode": "lwo" })],
        "lwo" => vec![],
        "shadowsocks" => vec![ss],
        "tcp" => UDP2TCP_PORTS.iter().map(|p| tcp(*p)).collect(),
        _ => {
            let mut v = vec![json!({ "mode": "udp", "port": port })];
            if lwo {
                v.push(json!({ "mode": "lwo", "port": port }));
            }
            v.push(ss);
            v.extend(UDP2TCP_PORTS[..2].iter().map(|p| tcp(*p)));
            v
        }
    };
    Value::Array(routes)
}

pub fn wg_settings(d: &Device, server: &str, port: u16, peer: &str) -> Value {
    let mut addr = vec![d.v4.clone()];
    if !d.v6.is_empty() {
        addr.push(d.v6.clone());
    }
    json!({
        "server": server,
        "server_port": port,
        "private_key": d.private,
        "peer_public_key": peer,
        "local_address": addr,
        "dns": ["10.64.0.1"],
        "mtu": 1380,
    })
}

pub struct Mullvad(Rc<Wg>);

impl Plugin for Mullvad {
    fn init(cfg: Config) -> sdk::Result<Self> {
        let d = stored().ok_or_else(|| sdk::Error::invalid(sdk::t("Введите номер аккаунта Mullvad в настройках плагина", "Enter the Mullvad account number in the plugin settings")))?;
        let account = account_number(cfg.global["account"].as_str().unwrap_or_default())?;
        if d.account != tag(&account) {
            return Err(sdk::Error::invalid(sdk::t("Аккаунт сменился. Обновите серверы в плагине", "The account changed. Refresh the servers in the plugin")));
        }
        let (host, port) = cfg.server()?;
        let peer = cfg.settings["public_key"].as_str().unwrap_or_default().to_string();
        let mut settings = wg_settings(&d, &host, port, &peer);
        settings["obfuscation"] = obfuscation(cfg.global["obfuscation"].as_str().unwrap_or("auto"), &cfg.settings, &host, port, sdk::random_u32() as usize);
        Ok(Self(Rc::new(Wg::init(Config { settings, server: Some((host, port)), ..cfg })?)))
    }

    async fn start(self: Rc<Self>) {
        self.0.clone().start().await;
    }

    fn stop(&self) {
        self.0.stop();
    }
}

sdk::export!(Mullvad);

pub fn parse_link(link: &str) -> sdk::Result<Value> {
    let l = sdk::link::Link::parse_as(link, &["mullvad"], "not a mullvad link")?;
    let pk = l.any(&["pk", "public_key"]).ok_or_else(|| sdk::Error::invalid("no server key (pk)"))?;
    Ok(json!({
        "name": if l.name.is_empty() { l.host.clone() } else { l.name.clone() },
        "outbound": { "protocol": "mullvad", "settings": {
            "server": l.host, "server_port": l.port.unwrap_or(51820), "public_key": pk, "relay": l.any(&["relay"]).unwrap_or_default(),
            "lwo": l.flag(&["lwo"]),
            "ss": l.any(&["ss"]).unwrap_or_default(),
        } },
    }))
}

sdk::export_link_parser!(parse_link);

#[cfg(test)]
mod tests {
    use super::*;

    fn relays() -> Value {
        json!({
            "locations": {"se-got": {"city": "Gothenburg", "country": "Sweden"}, "de-fra": {"city": "Frankfurt", "country": "Germany"}},
            "wireguard": {"relays": [
                {"hostname": "se-got-wg-001", "location": "se-got", "active": true, "owned": true, "ipv4_addr_in": "185.213.154.68", "public_key": "veLqpZazR9j/Ol2G8TfrO32yEhc1i543MCN8rpy1FBA="},
                {"hostname": "se-got-wg-002", "location": "se-got", "active": true, "owned": true, "ipv4_addr_in": "185.213.154.69", "public_key": "x+yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fB="},
                {"hostname": "de-fra-wg-001", "location": "de-fra", "active": true, "owned": false, "ipv4_addr_in": "185.209.196.70", "public_key": "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg="},
                {"hostname": "de-fra-wg-009", "location": "de-fra", "active": false, "owned": true, "ipv4_addr_in": "185.209.196.79", "public_key": "x"}
            ]}
        })
    }

    #[test]
    fn relay_list_becomes_links() {
        let l = links(&relays(), true, false, 51820);
        assert_eq!(l.len(), 2);
        let v = parse_link(&l[0]).unwrap();
        assert_eq!(v["outbound"]["settings"]["server"], "185.213.154.68");
        assert_eq!(v["outbound"]["settings"]["public_key"], "veLqpZazR9j/Ol2G8TfrO32yEhc1i543MCN8rpy1FBA=");
        assert_eq!(v["name"], "🇸🇪 Gothenburg, Sweden");
        assert_eq!(links(&relays(), false, false, 53).len(), 3);
        assert_eq!(links(&relays(), false, true, 53).len(), 2);
    }

    #[test]
    fn links_carry_lwo_and_shadowsocks_addresses() {
        let mut r = relays();
        r["wireguard"]["relays"][0]["features"] = json!({ "lwo": {}, "quic": {} });
        r["wireguard"]["relays"][0]["shadowsocks_extra_addr_in"] = json!(["185.213.154.70", "2a03:1b20::1", "185.213.154.71", "185.213.154.72"]);
        let l = links(&r, true, false, 51820);
        let v = parse_link(&l[0]).unwrap();
        let s = &v["outbound"]["settings"];
        assert_eq!((s["lwo"].clone(), s["ss"].clone()), (json!(true), json!("185.213.154.70,185.213.154.71")));
        let plain = parse_link(&l[1]).unwrap();
        assert_eq!(plain["outbound"]["settings"]["lwo"], json!(false));
        let modes = |m: &str, s: &Value| -> Vec<String> {
            obfuscation(m, s, "185.213.154.68", 51820, 7).as_array().unwrap().iter().map(|r| format!("{} {} {}", r["mode"], r["server"], r["port"])).collect()
        };
        assert_eq!(
            modes("auto", s),
            [r#""udp" null 51820"#, r#""lwo" null 51820"#, r#""shadowsocks" "185.213.154.71" 1031"#, r#""tcp" null 443"#, r#""tcp" null 80"#]
        );
        assert_eq!(modes("shadowsocks", &plain["outbound"]["settings"]), [r#""shadowsocks" "185.213.154.68" 51907"#]);
        assert!(modes("lwo", &plain["outbound"]["settings"]).is_empty());
        assert!(modes("off", s).is_empty());
        assert_eq!(modes("tcp", s).len(), 3);
    }

    #[test]
    fn account_numbers() {
        assert_eq!(account_number("1234 5678 9012 3456").unwrap(), "1234567890123456");
        assert!(account_number("1234").is_err());
        assert!(account_number("abcd5678901234567").is_err());
    }

    #[test]
    fn settings_for_the_tunnel() {
        let d = Device { private: "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=".into(), v4: "10.66.1.2/32".into(), v6: "fc00:bbbb:bbbb:bb01::3:1/128".into(), account: "x".into() };
        let s = wg_settings(&d, "185.213.154.68", 51820, "veLqpZazR9j/Ol2G8TfrO32yEhc1i543MCN8rpy1FBA=");
        rynet_wg::settings(&s, ("185.213.154.68".into(), 51820)).unwrap();
    }
}
