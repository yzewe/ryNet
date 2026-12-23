use serde_json::{Value, json};

use crate::model::{Settings, Sub, valid_range};
use crate::re;
use crate::util::*;

const KEYS: [(&str, &[&str]); 6] = [
    ("routing", &["routingMode", "routingFor", "rules", "sets", "rest", "userRules", "geoSources", "fakeDns"]),
    (
        "network",
        &[
            "ipv4Only",
            "chain",
            "chainSub",
            "chainProfile",
            "fragment",
            "fragmentLength",
            "fragmentInterval",
            "mtu",
            "killSwitch",
            "processes",
            "processesMode",
            "directPorts",
            "serverDns",
            "serverDnsCustom",
            "dnsServers",
            "perServerDns",
        ],
    ),
    (
        "ping",
        &[
            "pingOnStart",
            "pingMode",
            "pingParallel",
            "pingTimeout",
            "pingUrl",
            "ipUrl",
            "services",
            "healthCheck",
            "healthSec",
            "healthInterval",
            "healthNotify",
            "autoSwitch",
            "autoSelect",
            "autoFeature",
            "autoInterval",
            "autoSkipSubs",
            "autoSkip",
            "autoWlSubs",
            "autoWl",
            "autoPins",
            "autoTransports",
            "autoWhitelist",
            "autoHome",
            "autoFree",
            "autoMargin",
            "autoSpeed",
            "autoSaveData",
            "autoNotify",
            "reserveOnlyOnWhitelists",
        ],
    ),
    ("subSettings", &["autoUpdate", "sendHwid", "subClient", "subHeaders", "hwid", "refreshNotices"]),
    (
        "app",
        &[
            "theme",
            "font",
            "wallpaperColors",
            "seedColor",
            "sectionRadius",
            "sectionDivider",
            "sort",
            "view",
            "grid",
            "serverInfo",
            "exitFlags",
            "pins",
            "autostart",
            "debugLog",
            "sendLogs",
            "updateCheck",
        ],
    ),
    ("desktop", &["connMode", "port", "systemProxy"]),
];
const LIMIT: usize = 32 << 20;
const MAGIC: &[u8] = b"RYNET\x01";

pub fn parts() -> [(&'static str, String); 7] {
    [
        ("subs", t("Подписки и выбранный сервер", "Subscriptions and selected server")),
        ("routing", t("Маршруты", "Routes")),
        ("network", t("Сеть: цепочка, фрагментация, MTU", "Network: chain, fragmentation, MTU")),
        ("ping", t("Пинг, проверка сервера и автовыбор", "Ping, server check and auto select")),
        ("subSettings", t("Обновление подписок и HWID", "Subscription updates and HWID")),
        ("app", t("Внешний вид и приложение", "Appearance and app")),
        ("desktop", t("Режим подключения и порт", "Connection mode and port")),
    ]
}

fn too_large() -> String {
    t("Резервная копия слишком большая", "The backup is too large")
}

pub fn read(file: &str) -> Result<Vec<u8>, String> {
    if std::fs::metadata(file).is_ok_and(|m| m.len() > LIMIT as u64) {
        return Err(too_large());
    }
    std::fs::read(file).map_err(|_| t("Не удалось открыть файл", "Couldn't open the file"))
}

pub fn encode(settings: &Settings, subs: &[Sub], body: impl Fn(&str) -> Option<String>, chosen: &[String]) -> Result<Vec<u8>, String> {
    let has = |k: &str| chosen.iter().any(|c| c == k);
    let geo_sources = settings.geo_sources.iter().filter(|s| !s.url.is_empty()).cloned().collect();
    let all = Settings { geo_sources, ..settings.clone() }.to_json();
    let mut out = Obj::new();
    for (part, names) in KEYS.iter().filter(|(p, _)| has(p)) {
        let o: Obj = names.iter().filter_map(|n| Some((n.to_string(), all.get(*n)?.clone()))).collect();
        out.insert(part.to_string(), Value::Object(o));
    }
    if has("subs") {
        let mut list = Vec::new();
        for sub in subs {
            let Some(text) = body(&sub.id) else { continue };
            let mut info = sub.to_json();
            info.insert("updatedAt".into(), json!(sub.updated * 1000));
            if let Some(h) = sub.interval_hours {
                info.insert("updateIntervalHours".into(), json!(h));
            }
            list.push(json!({"id": sub.id, "info": info, "body": text}));
        }
        let mut selection = Obj::new();
        for (k, v) in [("sub", &settings.sub), ("profile", &settings.profile)] {
            if let Some(v) = v {
                selection.insert(k.into(), json!(v));
            }
        }
        out.insert("subs".into(), json!({"list": list, "selection": selection}));
    }
    let text = json!({"app": "ryNet Desktop", "created": now_ms(), "parts": out}).to_string();
    if text.len() > LIMIT {
        return Err(too_large());
    }
    Ok([MAGIC, &gzip(text.as_bytes())].concat())
}

fn open(bytes: &[u8]) -> Result<Obj, String> {
    let not_ours = || t("Это не резервная копия ryNet", "This is not a ryNet backup");
    if bytes.len() <= MAGIC.len() || !bytes.starts_with(&MAGIC[..5]) {
        return Err(not_ours());
    }
    if bytes[5] != 1 {
        return Err(t("Неизвестная версия резервной копии", "Unknown backup version"));
    }
    let text = gunzip(&bytes[6..], LIMIT)
        .ok_or_else(|| t("Резервная копия слишком большая или повреждена", "The backup is too large or damaged"))?;
    let doc = parse_object(&String::from_utf8_lossy(&text)).ok_or_else(not_ours)?;
    doc.get("parts").and_then(Value::as_object).cloned().ok_or_else(not_ours)
}

pub fn parts_in(bytes: &[u8]) -> Result<(Vec<String>, usize), String> {
    let all = open(bytes)?;
    let keys = parts().iter().map(|p| p.0.to_string()).filter(|k| all.get(k).is_some_and(Value::is_object)).collect();
    let subs = all.get("subs").map_or(0, |s| array(s.get("list")).len());
    Ok((keys, subs))
}

pub fn valid_link(url: &str) -> bool {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
    rest.is_some_and(|r| {
        let host = r.split(['/', '?', '#']).next().unwrap_or_default().rsplit('@').next().unwrap_or_default();
        !host.is_empty()
            && !host.starts_with(':')
            && !url.chars().any(|c| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\\' | '^' | '`' | '{' | '|' | '}'))
    })
}

pub fn decode(bytes: &[u8], current: &Settings, chosen: &[String]) -> Result<(Settings, Vec<(Sub, String)>), String> {
    let mut all = open(bytes)?;
    all.retain(|k, _| chosen.contains(k));
    let mut merged = current.to_json();
    for (part, names) in KEYS {
        let Some(src) = all.get(part).and_then(Value::as_object) else { continue };
        if part == "routing" {
            merged.retain(|k, _| k != "routingFor" && k != "sets");
        }
        for n in names {
            if let Some(v) = src.get(*n) {
                merged.insert(n.to_string(), v.clone());
            }
        }
        if src.contains_key("healthInterval") && !src.contains_key("healthSec") {
            merged.remove("healthSec");
        }
    }
    let bad_link = || t("Неверная ссылка подписки", "Invalid subscription link");
    let subs = all.get("subs").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut list: Vec<(Sub, String)> = Vec::new();
    for e in array(subs.get("list")).iter().filter_map(Value::as_object) {
        let id = str_of(e, "id");
        if !re!("^[A-Za-z0-9-]{1,64}$").is_match(&id) {
            return Err(t("Неверный идентификатор подписки", "Invalid subscription ID"));
        }
        let mut info = e.get("info").and_then(Value::as_object).cloned().unwrap_or_default();
        info.insert("id".into(), json!(id));
        info.insert("updated".into(), json!(long_of(&info, "updatedAt") / 1000));
        match info.get("updateIntervalHours").cloned() {
            Some(h) => info.insert("intervalHours".into(), h),
            None => info.remove("intervalHours"),
        };
        let sub = Sub::from(&info).ok_or_else(bad_link)?;
        if !sub.is_local() && !valid_link(&sub.url) {
            return Err(bad_link());
        }
        let body = e.get("body").and_then(Value::as_str).ok_or_else(|| t("Это не резервная копия ryNet", "This is not a ryNet backup"))?;
        if list.iter().any(|(s, _)| s.id == id) {
            return Err(t("Повтор идентификатора подписки", "Duplicate subscription ID"));
        }
        list.push((sub, body.to_string()));
    }
    if let Some(sel) = subs.get("selection").and_then(Value::as_object) {
        let id = str_of(sel, "sub");
        if list.iter().any(|(s, _)| s.id == id) {
            merged.insert("sub".into(), json!(id));
            merged.insert("profile".into(), json!(str_of(sel, "profile")));
        }
    }
    let mut s = Settings::from(&merged);
    for x in current.geo_sources.iter().filter(|x| x.url.is_empty()) {
        if s.geo_sources.iter().all(|y| y.id != x.id) {
            s.geo_sources.push(x.clone());
        }
    }
    if !(1..=65535).contains(&s.port) || !(1..=64).contains(&s.ping_parallel) || !(1..=60).contains(&s.ping_timeout) {
        return Err(t("Неверные настройки резервной копии", "Invalid backup settings"));
    }
    if s.mtu != 0 && !(1280..=9000).contains(&s.mtu) {
        return Err(t("Неверный MTU", "Invalid MTU"));
    }
    if s.fragment && !(valid_range(&s.fragment_length, 65535) && valid_range(&s.fragment_interval, 1000)) {
        return Err(t("Неверная фрагментация", "Invalid fragmentation"));
    }
    Ok((s, list))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::Source;
    use crate::local;

    fn sub(id: &str, url: &str) -> Sub {
        Sub { id: id.into(), url: url.into(), updated: 1000, interval_hours: Some(6), ..Default::default() }
    }

    #[test]
    fn round_trip() {
        let source = |id: &str, url: &str| Source { id: id.into(), name: "x".into(), url: url.into() };
        let linked = source("s0a1b2c3d", "https://example.com/geosite.dat");
        let s = Settings {
            geo_sources: vec![linked.clone()],
            port: 2080,
            fake_dns: true,
            sub: Some("a".into()),
            profile: Some("x".into()),
            ..Default::default()
        };
        let subs = [sub("a", "https://example.com/s"), sub(local::ID, local::URL)];
        let all: Vec<String> = parts().iter().map(|p| p.0.to_string()).collect();
        let bytes = encode(&s, &subs, |id| Some(format!("body {id}")), &all).unwrap();
        let (keys, n) = parts_in(&bytes).unwrap();
        assert_eq!((keys.len(), n), (7, 2));
        let (got, list) = decode(&bytes, &Settings::default(), &all).unwrap();
        assert_eq!(got, s);
        assert_eq!(list[0].1, "body a");
        assert_eq!(list[0].0.interval_hours, Some(6));
        let (only, none) = decode(&bytes, &Settings::default(), &["routing".to_string()]).unwrap();
        let own = Settings { geo_sources: vec![source("s00000001", "")], ..Default::default() };
        let (kept, _) = decode(&bytes, &own, &all).unwrap();
        assert_eq!(kept.geo_sources, [linked, own.geo_sources[0].clone()]);
        let route = |id: &str| crate::rules::Route { id: id.into(), text: "GEOSITE,x,REJECT".into(), ..Default::default() };
        let now =
            Settings { routes: vec![route("now")], routing_for: [("a".to_string(), "direct".to_string())].into(), ..Default::default() };
        assert_eq!(decode(&encode(&now, &[], |_| None, &all).unwrap(), &Settings::default(), &all).unwrap().0, now);
        let (gone, _) = decode(&bytes, &now, &all).unwrap();
        assert!(gone.routes.is_empty() && gone.routing_for.is_empty());
        let bare = encode(&own, &[], |_| None, &all).unwrap();
        assert!(decode(&bare, &Settings::default(), &all).unwrap().0.geo_sources.is_empty());
        assert!(only.fake_dns && only.port == 10808 && none.is_empty());
    }

    #[test]
    fn refuses() {
        assert!(parts_in(b"RYNET\x02abc").is_err());
        assert!(parts_in(b"hello there").is_err());
        assert!(valid_link("https://a.com/x?y") && !valid_link("https:///x") && !valid_link("ftp://a.com"));
    }
}
