use crate::icons::icon;
use crate::model::split_flag;
use crate::rows::*;
use crate::rules::{GEOIP, Part, Piece, Route, Target, rows};
use crate::services;
use crate::util::*;

pub const ICONS: [&str; 23] = [
    "grid_view",
    "language",
    "lock",
    "bolt",
    "smartphone",
    "campaign",
    "home",
    "work",
    "school",
    "account_balance",
    "shopping_cart",
    "mail",
    "chat",
    "movie",
    "music_note",
    "tv",
    "videogame_asset",
    "code",
    "cloud",
    "shield",
    "block",
    "flight",
    "star",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub pic: &'static str,
    pub text: String,
}

fn look(pic: &'static str, text: impl Into<String>) -> Look {
    Look { pic, text: text.into() }
}

pub fn site(host: &str) -> String {
    let name = services::unicode(host);
    if name.contains('.') { name } else { format!(".{name}") }
}

pub fn app(name: &str) -> Look {
    let text = name.strip_suffix(".exe").unwrap_or(name);
    let known = services::READY.iter().find(|r| text.eq_ignore_ascii_case(r.key));
    #[cfg(target_os = "macos")]
    let text = &crate::platform::bundle(text).map_or(text.to_string(), |b| b.0);
    look(known.map_or(icon("apps"), |r| r.key), text)
}

fn category(name: &str) -> String {
    match name {
        "category-bank-ru" => t("Российские банки", "Russian banks"),
        "category-gov-ru" => t("Госуслуги и госсайты", "Russian government sites"),
        "category-ru" => t("Российские сайты", "Russian sites"),
        "category-ai-!cn" => t("Нейросети", "AI services"),
        "category-ads-all" => t("Реклама и трекеры", "Ads and trackers"),
        "category-games" => t("Игры", "Games"),
        _ => name.strip_prefix("category-").unwrap_or(name).into(),
    }
}

fn net(value: &str) -> String {
    match value.strip_prefix(GEOIP) {
        Some("private") => t("Локальная сеть", "Local network"),
        Some(c) => t("Адреса: %1", "Addresses: %1").replace("%1", &if c == "ru" { t("Россия", "Russia") } else { c.into() }),
        None => value.strip_suffix(if value.contains(':') { "/128" } else { "/32" }).unwrap_or(value).into(),
    }
}

fn port(value: &str) -> String {
    let (proto, ports) = value.split_once(':').unwrap_or(("", value));
    let ports = ports.replace('-', "–");
    if proto.is_empty() { t("Порт %1", "Port %1").replace("%1", &ports) } else { format!("{} {ports}", proto.to_uppercase()) }
}

pub fn of(p: &Piece) -> Look {
    if let Some(r) = services::with(p) {
        return look(r.key, r.title());
    }
    let v = &p.value;
    match p.part {
        Part::Category => look(icon("list"), category(v)),
        Part::App => app(v),
        Part::Site => look(services::at(v).map_or(icon("language"), |r| r.key), site(v)),
        Part::Word => look(icon("search"), format!("*{v}*")),
        Part::Net => look(icon("lan"), net(v)),
        Part::Port => look(icon("conversion_path"), port(v)),
    }
}

pub fn all(what: &[Piece]) -> Vec<(Look, Vec<Piece>)> {
    let mut out: Vec<(Look, Vec<Piece>)> = Vec::new();
    for p in what {
        let l = of(p);
        match out.iter_mut().find(|x| x.0 == l) {
            Some(x) => x.1.push(p.clone()),
            None => out.push((l, vec![p.clone()])),
        }
    }
    out
}

pub fn own_text(text: &str) -> String {
    t("Свой текст, ", "Text rules, ") + &plural(rows(text).count() as i64, "строка", "строки", "строк", "line")
}

pub fn parts(r: &Route) -> Vec<Look> {
    let mut out: Vec<Look> = all(&r.what).into_iter().map(|x| x.0).collect();
    if rows(&r.text).next().is_some() {
        out.push(look(icon("data_object"), own_text(&r.text)));
    }
    out
}

pub fn name(r: &Route) -> String {
    if !r.name.is_empty() {
        return r.name.clone();
    }
    let all = parts(r);
    let names: Vec<&str> = all.iter().take(2).map(|l| l.text.as_str()).collect();
    match all.len() {
        0 => t("Новый маршрут", "New route"),
        1 | 2 => names.join(", "),
        n => t("%1 и ещё %2", "%1 and %2 more").replace("%1", &names.join(", ")).replace("%2", &(n - 2).to_string()),
    }
}

pub fn pic(r: &Route) -> &'static str {
    let first = parts(r).into_iter().next().map(|l| l.pic).filter(|p| r.icon == 0 && r.name.is_empty() && services::of(p).is_some());
    first.unwrap_or_else(|| icon(ICONS[r.icon.rem_euclid(ICONS.len() as i64) as usize]))
}

pub fn stack(all: &[Look]) -> (Vec<O>, String) {
    let take = if all.len() > 4 { 3 } else { all.len() };
    let more = if all.len() > take { format!("+{}", (all.len() - take).min(99)) } else { String::new() };
    (all.iter().take(take).enumerate().map(|(i, l)| opt(i.to_string(), "").sub(l.text.as_str()).kind("pic").pic(l.pic)).collect(), more)
}

pub fn action_name(action: &str) -> String {
    match action {
        "direct" => t("Напрямую", "Direct"),
        "block" => t("Блокировать", "Block"),
        "server" => t("Через сервер", "Through a server"),
        _ => t("Через VPN", "Through VPN"),
    }
}

pub fn action_pic(action: &str) -> &'static str {
    icon(match action {
        "direct" => "swap_horiz",
        "block" => "block",
        "server" => "dns",
        _ => "shield",
    })
}

pub fn mode_pic(mode: &str) -> &'static str {
    icon(match mode {
        "smart" => "auto_awesome",
        "subscription" => "format_list_bulleted",
        "direct" => "swap_horiz",
        _ => "shield",
    })
}

pub fn best() -> String {
    t("Лучший сервер", "Best server")
}

pub fn server(target: &Target) -> (String, String) {
    if target.1.is_empty() { (String::new(), best()) } else { split_flag(&target.1) }
}

pub fn dest(action: &str, servers: &[Target]) -> (String, String) {
    match servers.first().filter(|_| action == "server") {
        Some(first) => {
            let (flag, name) = server(first);
            (flag, if servers.len() > 1 { format!("{name} +{}", servers.len() - 1) } else { name })
        }
        None => (String::new(), action_name(action)),
    }
}

pub fn way(r: &Route) -> (String, String) {
    if r.own_way() { (String::new(), t("Как указано в тексте", "As the text says")) } else { dest(&r.action, &r.servers) }
}

pub fn dest_tag(action: &str, servers: &[Target]) -> O {
    opt("dest", dest(action, servers).1).kind("dest").on(matches!(action, "proxy" | "server")).bad(action == "block")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::piece;

    #[test]
    fn names() {
        let route = |what: &[(Part, &str)]| Route { what: what.iter().map(|(p, v)| piece(*p, *v)).collect(), ..Default::default() };
        let telegram = route(&[(Part::Category, "telegram"), (Part::Net, "geoip:telegram")]);
        assert_eq!((name(&telegram).as_str(), pic(&telegram)), ("Telegram", "telegram"));
        let some = route(&[(Part::Site, "xn--p1ai"), (Part::Port, "udp:27000-27100"), (Part::Net, "1.1.1.1/32"), (Part::Word, "vk")]);
        let text: Vec<String> = parts(&some).into_iter().map(|l| l.text).collect();
        assert_eq!(text, [".рф", "UDP 27000–27100", "1.1.1.1", "*vk*"]);
        assert!(name(&some).starts_with(".рф, UDP 27000–27100 "));
        assert_eq!(stack(&parts(&some)).1, "");
        let many: Vec<Look> = (0..150).map(|i| look("", i.to_string())).collect();
        assert_eq!((stack(&many).0.len(), stack(&many).1.as_str()), (3, "+99"));
    }

    #[test]
    fn categories() {
        let name = |c: &str| of(&piece(Part::Category, c)).text;
        assert_eq!(name("category-bank-ru"), t("Российские банки", "Russian banks"));
        assert_eq!(name("category-ru"), t("Российские сайты", "Russian sites"));
        assert_eq!(name("category-dev"), "dev");
    }

    #[test]
    fn dests() {
        let list = [("a".to_string(), "🇫🇮 Helsinki".to_string()), ("a".to_string(), String::new())];
        assert_eq!(dest("server", &list), ("🇫🇮".to_string(), "Helsinki +1".to_string()));
        assert_eq!(dest("server", &list[1..]).1, best());
        assert_eq!(dest("direct", &list).1, action_name("direct"));
    }
}
