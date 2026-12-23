use serde_json::{Value, json};

use crate::app::App;
use crate::dialogs::{self, FieldAsk};
use crate::endpoints::{DNS, DNS_GOOGLE};
use crate::model::{FRAGMENTS, HEALTH_STEPS, Settings};
use crate::rows::*;
use crate::util::*;
use crate::{filepick, platform, rt, sysproxy};

const SEEDS: [(&str, &str, &str); 6] = [
    ("", "Бирюзовый", "Teal"),
    ("#0061a4", "Синий", "Blue"),
    ("#6750a4", "Фиолетовый", "Violet"),
    ("#b4236b", "Розовый", "Rose"),
    ("#c4501f", "Оранжевый", "Orange"),
    ("#5e7c16", "Зелёный", "Green"),
];
const PARALLEL: [i64; 8] = [2, 4, 6, 8, 12, 16, 24, 32];
const TIMEOUTS: [i64; 8] = [2, 3, 4, 5, 6, 8, 10, 12];
const CORNERS: [i64; 8] = [0, 4, 8, 12, 16, 20, 24, 28];

pub fn sections() -> Vec<(&'static str, &'static str, String, String)> {
    vec![
        ("Network", "language", t("Сеть", "Network"), t("DNS, обход блокировок, прокси", "DNS, anti-censorship, proxy")),
        ("Servers", "dns", t("Серверы", "Servers"), t("Вид списка и сортировка", "List view and sorting")),
        ("Ping", "bolt", t("Пинг", "Ping"), t("Способ проверки, слежение за сервером", "Test method, server monitoring")),
        ("Auto", "swap_horiz", t("Автовыбор", "Auto select"), t("Лучший сервер, белые списки", "Best server, whitelists")),
        ("Subscription", "link", t("Подписка", "Subscription"), t("Обновление, маскировка", "Updates, disguise")),
        ("App", "palette", t("Приложение", "App"), t("Оформление, запуск, резервная копия", "Look, startup, backup")),
    ]
}

pub fn menu(compact: bool) -> Vec<R> {
    let mut out: Vec<R> = sections().into_iter().map(|(k, icon, title, sub)| nav(format!("section:{k}"), title, sub).icon(icon)).collect();
    if compact {
        out.push(head(t("Ещё", "More")));
        out.push(nav("nav:routes", t("Маршруты", "Routes"), t("Что идёт через VPN, а что напрямую", "What goes through the VPN and what goes direct")).icon("conversion_path"));
        out.push(nav("nav:log", t("Журнал", "Log"), t("Что происходит с подключением", "What happens with the connection")).icon("terminal"));
    }
    out
}

pub fn rows(app: &App, transports: &[String], page: &str) -> Vec<R> {
    match page {
        "Servers" => servers(&app.settings),
        "Ping" => ping(app),
        "Auto" => auto(app, transports),
        "Subscription" => subscription(app),
        "App" => look(app),
        _ => network(app),
    }
}

fn pairs<K: Clone>(keys: &[K], labels: Vec<String>) -> Vec<(K, String)> {
    keys.iter().cloned().zip(labels).collect()
}

pub fn dns_choice(v: &str) -> String {
    let v = v.trim();
    if v.is_empty() {
        "auto".into()
    } else if DNS.iter().any(|d| d.1 == v) {
        v.into()
    } else {
        "custom".into()
    }
}

fn network(app: &App) -> Vec<R> {
    let s = &app.settings;
    let mut dns = vec![("auto".to_string(), t("Авто", "Auto"))];
    dns.extend(DNS.iter().map(|d| (d.1.to_string(), d.0.to_string())));
    dns.push(("custom".into(), t("Своё", "Custom")));
    let own = dns_choice(&s.dns_servers);
    let mut dns_row = choice("pick", "s:dns", "DNS", &dns, &own);
    if own == "custom" {
        dns_row = dns_row.sub(s.dns_servers.split_whitespace().collect::<Vec<_>>().join(", "));
    }
    let via = ["auto", "cloudflare", "google", "system", "custom"].map(String::from);
    let via = pairs(&via, vec![t("Авто", "Auto"), "Cloudflare".into(), "Google".into(), t("Системный", "System"), t("Свой", "Custom")]);
    let mut via_row = choice("pick", "s:serverDns", t("DNS серверов", "Server DNS"), &via, &s.server_dns);
    if s.server_dns == "custom" {
        via_row = via_row.sub(s.server_dns_custom.clone());
    }
    let entry = app.chain_name().map(|c| c.1).filter(|_| s.chain);
    let two = t("Трафик идёт через два сервера: вход и выход", "Traffic goes through two servers: entry and exit");
    let mut out = vec![
        head("DNS").on(true),
        dns_row,
        via_row,
        switch(
            "s:fakeDns",
            "FakeDNS",
            t("Сайты открываются быстрее, без ожидания DNS", "Sites open faster, without waiting for DNS"),
            s.fake_dns,
        ),
        head(t("Обход блокировок", "Anti-censorship")),
        switch("s:chain", t("Цепочка", "Chain"), entry.unwrap_or(two), s.chain),
        switch(
            "s:fragment",
            t("Фрагментация", "Fragmentation"),
            t("Помогает обойти блокировки у части провайдеров", "Helps get past blocking at some providers"),
            s.fragment,
        ),
    ];
    if s.fragment {
        let now = s.fragment_preset().map_or(-1, |i| i as i64);
        let mut list: Vec<(i64, String)> = FRAGMENTS.iter().enumerate().map(|(i, f)| (i as i64, t(f.0, f.1))).collect();
        list.push((-1, t("Своя", "Custom")));
        let sub = match now {
            0 => {
                t("Крупные куски — почти без задержки · 100-200 байт, 10-20 мс", "Large chunks — almost no delay · 100-200 bytes, 10-20 ms")
            }
            1 => t("Если с лёгкой всё ещё режут · 30-60 байт, 10-30 мс", "If light still gets blocked · 30-60 bytes, 10-30 ms"),
            2 => t("Мелкие куски — дольше соединение · 5-20 байт, 20-50 мс", "Small chunks — slower to connect · 5-20 bytes, 20-50 ms"),
            _ => t("%1 байт, пауза %2 мс", "%1 bytes, %2 ms pause").replace("%1", &s.fragment_length).replace("%2", &s.fragment_interval),
        };
        out.push(choice("pick", "s:strength", t("Сила фрагментации", "Fragmentation strength"), &list, &now).sub(sub));
    }
    let tun = s.conn_mode == "tun";
    let ways = pairs(&["tun", "proxy"].map(String::from), vec![t("Весь трафик", "All traffic"), t("Прокси", "Proxy")]);
    out.push(head(t("Трафик", "Traffic")));
    out.push(choice("segs", "s:connMode", "", &ways, &s.conn_mode).sub(if tun {
        t("Через VPN идут все программы", "Every program goes through the VPN")
    } else {
        t("Через VPN идёт то, что настроено на прокси", "What is set to use the proxy goes through the VPN")
    }));
    out.push(gap());
    if tun {
        if !app.tun_capable {
            out.push(
                nav(
                    "s:grant",
                    t("Разрешить режим «Весь трафик»", "Allow \"All traffic\" mode"),
                    t("Один раз попросит пароль администратора", "Asks for the administrator password once"),
                )
                .off(app.granting),
            );
        }
        let mut mtu: Vec<(i64, String)> = vec![(0, t("Авто", "Auto")), (1500, "1500".into()), (1400, "1400".into()), (1280, "1280".into())];
        let own = !mtu.iter().any(|m| m.0 == s.mtu);
        mtu.push((-1, t("Своё", "Custom")));
        let row = choice("pick", "s:mtu", "MTU", &mtu, &if own { -1 } else { s.mtu });
        out.push(if own { row.value(s.mtu.to_string()) } else { row });
        out.push(switch(
            "s:killSwitch",
            t("Защита от утечки трафика", "Kill switch"),
            t("Если VPN оборвётся, интернет не пойдёт напрямую", "If the VPN drops, traffic won't go direct"),
            s.kill_switch,
        ));
        let some = |n: usize| if n > 0 { n.to_string() } else { t("Нет", "None") };
        if platform::WINDOWS {
            let sub = if s.processes_mode == "include" {
                t("Через VPN идут только выбранные", "Only the chosen ones use the VPN")
            } else {
                t("Выбранные идут мимо VPN", "The chosen ones skip the VPN")
            };
            out.push(nav("s:programs", t("Программы", "Programs"), sub).value(some(dialogs::words(&s.processes).len())));
        }
        out.push(
            nav(
                "s:ports",
                t("Порты напрямую", "Ports that go direct"),
                t("Трафик на эти порты идёт мимо VPN", "Traffic to these ports skips the VPN"),
            )
            .value(some(dialogs::words(&s.direct_ports).len())),
        );
    } else {
        if sysproxy::available() {
            out.push(switch(
                "s:systemProxy",
                t("Системный прокси", "System proxy"),
                t("Браузер и программы пойдут через прокси сами", "The browser and apps go through the proxy by themselves"),
                s.system_proxy,
            ));
        }
        out.push(nav("s:port", t("Порт", "Port"), "").value(format!("127.0.0.1:{}", s.port)));
    }
    out.push(switch(
        "s:ipv4Only",
        t("Только IPv4", "IPv4 only"),
        t("Не использовать IPv6 для соединений и DNS", "Use IPv4 for connections and DNS"),
        s.ipv4_only,
    ));
    out.push(gap());
    out.push(nav(
        "s:plugins",
        t("Плагины", "Plugins"),
        t("Протоколы и транспорты, которых нет в приложении", "Protocols and transports the app doesn't ship"),
    ));
    out
}

fn servers(s: &Settings) -> Vec<R> {
    let two = |a: &str, b: &str| [a.to_string(), b.to_string()];
    let three = |a: &str, b: &str, c: &str| [a.to_string(), b.to_string(), c.to_string()];
    vec![
        choice(
            "seg",
            "s:view",
            t("Отображение", "View"),
            &pairs(&two("groups", "single"), vec![t("Группы", "Groups"), t("Единый", "Single list")]),
            &s.view,
        ),
        choice("seg", "s:grid", t("Колонки", "Columns"), &pairs(&two("2x1", "1x1"), vec![t("Две", "Two"), t("Одна", "One")]), &s.grid),
        choice(
            "seg",
            "s:sort",
            t("Сортировка", "Sorting"),
            &pairs(&three("default", "ping", "name"), vec![t("Как есть", "Default"), t("Пинг", "Ping"), t("А–Я", "A–Z")]),
            &s.sort,
        ),
        choice(
            "seg",
            "s:serverInfo",
            t("Подпись в карточке", "Card caption"),
            &pairs(
                &three("description", "protocol", "none"),
                vec![t("Описание", "Description"), t("Протокол", "Protocol"), t("Ничего", "None")],
            ),
            &s.server_info,
        ),
        switch(
            "s:exitFlags",
            t("Страна по IP выхода", "Country by exit IP"),
            t("По стороннему сервису, бывает точнее названия", "From a third-party service, often more accurate than the name"),
            s.exit_flags,
        ),
    ]
}

fn every(n: i64) -> String {
    if n < 60 { t("%1 с", "%1 s").replace("%1", &n.to_string()) } else { t("%1 мин", "%1 min").replace("%1", &(n / 60).to_string()) }
}

fn steps(id: &str, title: String, list: &[i64], now: i64, label: impl Fn(i64) -> String) -> R {
    let near = list.iter().min_by_key(|x| (**x - now).abs()).copied().unwrap_or(now);
    choice("steps", id, title, &list.iter().map(|n| (*n, label(*n))).collect::<Vec<_>>(), &near)
}

fn ping(app: &App) -> Vec<R> {
    let s = &app.settings;
    let mut ways = vec![("tcp".to_string(), "TCP".to_string())];
    if !platform::WINDOWS {
        ways.push(("icmp".into(), "ICMP".into()));
    }
    ways.push(("proxy".into(), t("Прокси", "Proxy")));
    ways.push(("proxy2".into(), t("Прокси ×2", "Proxy ×2")));
    let or =
        |v: &str, d: &str| if v.is_empty() { t("%1 · по умолчанию", "%1 · default").replace("%1", d) } else { v.to_string() };
    let services = s.services.iter().map(|x| x.title()).collect::<Vec<_>>().join(", ");
    let mut out = vec![
        head(t("Замер", "Measuring")).on(true),
        choice("pick", "s:pingMode", t("Способ", "Method"), &ways, &s.ping_mode),
        switch(
            "s:pingOnStart",
            t("Пинг при запуске", "Ping on startup"),
            t("Проверять серверы при открытии приложения", "Check servers when the app opens"),
            s.ping_on_start,
        ),
        nav("s:pingUrl", t("Адрес проверки", "Test URL"), or(&s.ping_url, "generate_204")),
        nav("s:ipUrl", t("Адрес проверки IP", "IP check URL"), or(&s.ip_url, "ipwho.is")),
        steps("s:pingParallel", t("Одновременно", "Parallel"), &PARALLEL, s.ping_parallel, |n| n.to_string()),
        steps("s:pingTimeout", t("Таймаут", "Timeout"), &TIMEOUTS, s.ping_timeout, every),
        gap(),
        nav(
            "s:services",
            t("Проверка сервисов", "Service checks"),
            if services.is_empty() { t("Список пуст", "The list is empty") } else { services },
        ),
        head(t("Проверка соединения", "Connection check")),
        switch(
            "s:healthCheck",
            t("Проверять сервер", "Check server"),
            t("Следить, что подключённый сервер отвечает", "Watch that the connected server responds"),
            s.health_check,
        ),
    ];
    if s.health_check {
        out.push(steps("s:healthSec", t("Раз в", "Every"), &HEALTH_STEPS, s.health_sec, every));
        let list = [(false, t("Переподключиться", "Reconnect")), (true, t("Сменить сервер", "Switch server"))];
        out.push(choice("seg", "s:autoSwitch", t("Если не отвечает", "If not responding"), &list, &s.auto_switch));
        out.push(switch(
            "s:healthNotify",
            t("Уведомлять об отключении", "Notify on disconnect"),
            t("Уведомление, если сервер перестал отвечать", "A notification if the server stops responding"),
            s.health_notify,
        ));
    }
    out
}

fn auto(app: &App, transports: &[String]) -> Vec<R> {
    let s = &app.settings;
    let on = s.auto_feature;
    let mut out = vec![
        switch(
            "s:autoFeature",
            t("Умный автовыбор", "Smart auto select"),
            t("Сам выбирает рабочий быстрый сервер", "Picks a working, fast server for you"),
            on,
        ),
        head(t("Где искать", "Where to look")),
    ];
    if app.subs.len() > 1 {
        out.push(
            chips("s:autoSkipSubs", app.subs.iter().map(|x| opt(x.id.as_str(), x.name()).on(!s.auto_skip_subs.contains(&x.id))).collect())
                .off(!on),
        );
        out.push(row("gap", "g1", ""));
    }
    let skipped: usize = s.auto_skip.values().map(Vec::len).sum();
    let skip = if skipped > 0 {
        plural(skipped as i64, "сервер", "сервера", "серверов", "server")
    } else {
        t("Серверы, которые автовыбор пропускает", "Servers auto select skips")
    };
    out.push(nav("s:autoSkip", t("Не брать", "Never use"), skip).off(!on));
    out.push(
        switch(
            "s:autoPins",
            t("Закреплённые первыми", "Pinned first"),
            t("Закреплённые серверы выбираются чаще", "Pinned servers are picked more often"),
            s.auto_pins,
        )
        .off(!on),
    );
    let mut kinds = transports.to_vec();
    kinds.extend(s.auto_transports.iter().filter(|x| !transports.contains(x)).cloned());
    if kinds.len() > 1 || !s.auto_transports.is_empty() {
        out.push(head(t("Предпочитать транспорт", "Prefer transport")));
        out.push(
            chips("s:autoTransports", kinds.iter().map(|k| opt(k.as_str(), k.as_str()).on(s.auto_transports.contains(k))).collect())
                .off(!on),
        );
    }
    let lists =
        pairs(&["auto", "always", "never"].map(String::from), vec![t("Авто", "Auto"), t("Всегда", "Always"), t("Никогда", "Never")]);
    let about = match s.auto_whitelist.as_str() {
        "auto" => t("Определять по тому, какие сайты открываются напрямую", "Detect by which sites open directly"),
        "always" => t("Считать, что белые списки включены всегда", "Always assume whitelists are on"),
        _ => t("Считать интернет всегда обычным", "Always assume open internet"),
    };
    let (subs, servers) = (s.auto_wl_subs.len() as i64, s.auto_wl.values().map(|l| l.len() as i64).sum::<i64>());
    let mut marked = Vec::new();
    if subs > 0 {
        marked.push(plural(subs, "подписка", "подписки", "подписок", "subscription"));
    }
    if servers > 0 {
        marked.push(plural(servers, "сервер", "сервера", "серверов", "server"));
    }
    let first = t("Проверяются первыми", "Tried first");
    out.push(head(t("Белые списки", "Whitelists")));
    out.push(choice("segs", "s:autoWhitelist", "", &lists, &s.auto_whitelist).sub(about).off(!on));
    out.push(row("gap", "g2", ""));
    out.push(
        nav(
            "s:autoWl",
            t("Для белых списков", "For whitelists"),
            if marked.is_empty() { first } else { format!("{first}: {}", marked.join(", ")) },
        )
        .off(!on),
    );
    if s.auto_whitelist == "auto" {
        out.push(
            nav(
                "s:autoHome",
                t("Свои сайты", "Home sites"),
                t("Открыты и при белых списках: ", "Open even under whitelists: ") + &s.auto_home,
            )
            .off(!on),
        );
        out.push(
            nav(
                "s:autoFree",
                t("Зарубежные сайты", "Foreign sites"),
                t("Закрыты при белых списках: ", "Blocked under whitelists: ") + &s.auto_free,
            )
            .off(!on),
        );
    }
    let min = |n: i64| t("%1 мин", "%1 min").replace("%1", &n.to_string());
    let ms = |n: i64| t("%1 мс", "%1 ms").replace("%1", &n.to_string());
    let times = [(5, min(5)), (15, min(15)), (30, min(30)), (0, t("При сбое", "On failure"))];
    let margins = [(30, ms(30)), (50, ms(50)), (100, ms(100))];
    let known = |list: &[(i64, String)], v: i64, d: i64| if list.iter().any(|x| x.0 == v) { v } else { d };
    out.push(head(t("Проверка и смена", "Checking and switching")));
    out.push(choice("seg", "s:autoInterval", t("Проверять", "Check"), &times, &known(&times, s.auto_interval, 15)).off(!on));
    out.push(
        choice("seg", "s:autoMargin", t("Менять, если быстрее на", "Switch if faster by"), &margins, &known(&margins, s.auto_margin, 50))
            .off(!on),
    );
    out.push(
        switch(
            "s:autoSpeed",
            t("Учитывать скорость", "Count speed"),
            t("При равном пинге берёт более быстрый", "With equal ping, takes the faster one"),
            s.auto_speed,
        )
        .off(!on),
    );
    out.push(
        switch(
            "s:autoSaveData",
            t("Беречь мобильный трафик", "Save mobile data"),
            t("В мобильной сети проверок меньше", "Fewer checks on mobile data"),
            s.auto_save_data,
        )
        .off(!on),
    );
    out.push(
        switch(
            "s:autoNotify",
            t("Сообщать о смене", "Notify on switch"),
            t("Уведомление, когда автовыбор переключил сервер", "A notification when auto select switches the server"),
            s.auto_notify,
        )
        .off(!on),
    );
    out
}

fn subscription(app: &App) -> Vec<R> {
    let s = &app.settings;
    let clients = pairs(&["rynet", "happ", "custom"].map(String::from), vec!["ryNet".into(), "Happ".into(), t("Своё", "Custom")]);
    let mut out = vec![
        head(t("Обновление", "Updates")).on(true),
        switch(
            "s:autoUpdate",
            t("Автообновление", "Auto-update"),
            t("Подписка обновляется сама в фоне", "The subscription refreshes itself in the background"),
            s.auto_update,
        ),
        switch(
            "s:refreshNotices",
            t("Сообщения об обновлении", "Update notices"),
            t("Сколько серверов пришло после обновления", "How many servers came after an update"),
            s.refresh_notices,
        ),
        head(t("Маскировка", "Disguise")),
        choice("seg", "s:subClient", t("Представляться как", "Present as"), &clients, &s.sub_client),
    ];
    if s.sub_client == "custom" {
        let own = s.sub_headers.trim();
        out.push(nav("s:subHeaders", t("Заголовки", "Headers"), if own.is_empty() { t("Не заданы", "Not set") } else { own.to_string() }));
    }
    out.push(switch(
        "s:sendHwid",
        t("Отправлять HWID", "Send HWID"),
        t("Провайдер подписки увидит устройство и учтёт в лимите", "The subscription provider sees the device and counts it in the limit"),
        s.send_hwid,
    ));
    out.push(nav(
        "s:hwid",
        "HWID",
        if s.hwid.is_empty() {
            t("%1 · по умолчанию", "%1 · default").replace("%1", &app.hwid_default)
        } else {
            s.hwid.clone()
        },
    ));
    out
}

fn look(app: &App) -> Vec<R> {
    let s = &app.settings;
    let themes = pairs(
        &["system", "light", "dark", "amoled"].map(String::from),
        vec![t("Авто", "Auto"), t("Светлая", "Light"), t("Тёмная", "Dark"), "AMOLED".into()],
    );
    let scales: Vec<(i64, String)> =
        [0, 90, 100, 110, 125, 150].iter().map(|n| (*n, if *n == 0 { t("Авто", "Auto") } else { format!("{n}%") })).collect();
    let (title, sub) = if platform::WINDOWS {
        (t("Цвет акцента Windows", "Windows accent color"), t("Цвета берутся из акцента Windows", "Colors come from the Windows accent"))
    } else {
        (t("Цвета обоев", "Wallpaper colors"), t("Цвета берутся из обоев", "Colors come from the wallpaper"))
    };
    let own = !s.wallpaper_colors;
    let custom = !s.seed_color.is_empty() && !SEEDS.iter().any(|x| x.0 == s.seed_color);
    let sys = app.ui.sys.unwrap_or_default();
    let dark = crate::theme::colors(s, &sys).dark;
    let mut colors: Vec<O> = SEEDS
        .iter()
        .map(|(c, r, e)| {
            O {
                color: crate::theme::swatch(crate::theme::hex(c).unwrap_or(crate::theme::BRAND), dark),
                ..opt(if c.is_empty() { "brand" } else { c }, t(r, e))
            }
            .on(own && s.seed_color == *c)
        })
        .collect();
    let mut plus = opt("own", t("Свой цвет", "Custom color"));
    if own && custom {
        plus = O { color: crate::theme::swatch(crate::theme::hex(&s.seed_color).unwrap_or(crate::theme::BRAND), dark), on: true, ..plus };
    } else {
        plus = plus.icon("add");
    }
    colors.push(plus);
    let mut out = vec![
        choice("seg", "s:theme", t("Тема", "Theme"), &themes, &s.theme),
        switch("s:wallpaperColors", title, sub, s.wallpaper_colors),
        head(t("Цвет", "Color")),
        row("swatches", "s:color", "").opts(colors),
        head(t("Вид", "Look")),
        choice("pick", "s:uiScale", t("Масштаб", "Scale"), &scales, &if scales.iter().any(|x| x.0 == s.ui_scale) { s.ui_scale } else { 0 }),
    ];
    if !crate::theme::fluent() {
        out.extend([
            steps("s:sectionRadius", t("Скругление секций", "Section corners"), &CORNERS, s.section_radius, |n| {
                format!("{n} px")
            })
            .on(true),
            choice(
                "seg",
                "s:sectionDivider",
                t("Разделитель", "Divider"),
                &pairs(&["none", "gap"].map(String::from), vec![t("Сплошные", "Solid"), t("С зазором", "With gap")]),
                &s.section_divider,
            ),
        ]);
    }
    out.extend([
        head(t("Запуск", "Startup")),
        switch(
            "s:autostart",
            t("Запуск при входе в систему", "Start at sign-in"),
            t("Подключаться сразу после входа в систему", "Connect right after signing in"),
            s.autostart,
        ),
        switch(
            "s:notifications",
            t("Уведомления", "Notifications"),
            t("Обрыв связи, смена сервера и конец подписки", "A dropped connection, a server switch and the subscription's end"),
            s.notifications,
        ),
        head(t("Обновления", "Updates")),
    ]);
    if let Some(f) = &app.update {
        out.push(
            row("entry", "update", t("Доступна версия %1", "Version %1 is available").replace("%1", &f.version))
                .icon("campaign")
                .tone(ACCENT),
        );
        if !f.changelog.is_empty() {
            out.push(text(f.changelog.clone()));
        }
        let mut b = vec![btn("get", t("Скачать", "Download"), "main").icon("download")];
        if !f.post.is_empty() {
            b.push(btn("post", t("Открыть пост", "Open post"), "flat"));
        }
        if !f.sha256.is_empty() {
            b.push(btn("sha", t("Скопировать SHA-256", "Copy SHA-256"), "flat"));
        }
        out.push(btns("s:update", b));
    }
    let check = if app.update_checking {
        t("Проверка…", "Checking…")
    } else {
        t("Установлена версия ", "Installed version ") + platform::VERSION
    };
    out.extend([
        nav("s:check", t("Проверить обновления", "Check for updates"), check).off(app.update_checking),
        switch("s:updateCheck", t("Проверять автоматически", "Check automatically"), t("Раз в день", "Once a day"), s.update_check),
        head(t("Резервная копия", "Backup")),
        nav("s:export", t("Экспорт настроек", "Export settings"), t("Сохранить настройки в файл", "Save settings to a file")),
        nav("s:import", t("Импорт настроек", "Import settings"), t("Восстановить настройки из файла", "Restore settings from a file")),
        head(t("Диагностика", "Diagnostics")),
        switch(
            "s:debugLog",
            t("Подробный журнал", "Verbose log"),
            t("Больше подробностей в журнале, чтобы найти ошибку", "More detail in the log to track down a problem"),
            s.debug_log,
        ),
        switch(
            "s:sendLogs",
            t("Отправлять логи разработчику", "Send logs to the developer"),
            t("Отчёты о сбоях помогут быстрее их исправить", "Crash reports help get them fixed sooner"),
            s.send_logs,
        ),
        text(format!("ryNet {}", platform::VERSION)).on(true),
    ]);
    out
}

fn reconnects(key: &str) -> bool {
    matches!(key, "fakeDns" | "fragment" | "killSwitch" | "ipv4Only" | "connMode" | "serverDns" | "mtu")
}

fn toggled(list: &[String], one: &str) -> Vec<String> {
    let mut out: Vec<String> = list.iter().filter(|x| *x != one).cloned().collect();
    if out.len() == list.len() {
        out.push(one.into());
    }
    out
}

pub fn opened(app: &mut App, page: &str) {
    if page == "Auto" {
        app.load_auto_servers(|app, groups, transports| {
            app.ui.auto_groups = groups;
            app.ui.auto_transports = transports;
            app.mark(crate::app::AUTO | crate::app::DIALOG);
        });
    }
}

pub fn act(app: &mut App, key: &str, v: &str) {
    let s = app.settings.clone();
    let ask = |app: &mut App, title: String, key: &str| dialogs::prompt(app, FieldAsk::new(title, key));
    match key {
        "dns" => match v {
            "custom" => dialogs::prompt(
                app,
                FieldAsk { multi: true, empty: true, hint: "https://dns.example/dns-query".into(), ..FieldAsk::new("DNS", "dns") },
            ),
            "auto" => app.set("dnsServers", json!(""), true),
            v => app.set("dnsServers", json!(v), true),
        },
        "serverDns" if v == "custom" => {
            let hint = "1.1.1.1\nhttps://dns.example/dns-query\ntls://dns.example";
            dialogs::prompt(
                app,
                FieldAsk { multi: true, hint: hint.into(), ..FieldAsk::new(t("DNS серверов", "Server DNS"), "serverDnsCustom") },
            );
        }
        "chain" if s.chain => app.set("chain", json!(false), true),
        "chain" => {
            app.set("chain", json!(true), false);
            app.open_entry_picker();
        }
        "strength" => match v.parse::<usize>().ok().and_then(|i| FRAGMENTS.get(i)) {
            Some(f) => {
                let next = Settings { fragment_length: f.2.into(), fragment_interval: f.3.into(), ..s };
                app.apply(next, true);
            }
            None => dialogs::prompt(
                app,
                FieldAsk {
                    hint: "10-30 10-20".into(),
                    ..FieldAsk::new(t("Куски, байт · пауза, мс", "Chunks, bytes · pause, ms"), "fragment")
                },
            ),
        },
        "grant" => app.grant_tun(),
        "mtu" if v == "-1" => {
            dialogs::prompt(app, FieldAsk { empty: true, hint: t("Авто (9000)", "Auto (9000)"), ..FieldAsk::new("MTU", "mtu") })
        }
        "programs" => dialogs::programs(app),
        "ports" => dialogs::ports(app),
        "plugins" => dialogs::plugins(app, None),
        "systemProxy" => app.set_system_proxy(!s.system_proxy),
        "port" => ask(app, t("Порт", "Port"), "port"),
        "pingUrl" => dialogs::prompt(
            app,
            FieldAsk {
                empty: true,
                hint: "http://www.gstatic.com/generate_204".into(),
                ..FieldAsk::new(t("Адрес проверки", "Test URL"), "pingUrl")
            },
        ),
        "ipUrl" => dialogs::prompt(
            app,
            FieldAsk {
                empty: true,
                reset: true,
                hint: "https://api.ipify.org".into(),
                about: t("Ответ: JSON с полем ip или просто IP-адрес текстом", "Reply: JSON with an ip field, or a plain IP address"),
                ..FieldAsk::new(t("Адрес проверки IP", "IP check URL"), "ipUrl")
            },
        ),
        "services" => dialogs::services_edit(app),
        "autoFeature" => {
            app.set("autoFeature", json!(!s.auto_feature), false);
            app.set("autoSelect", json!(!s.auto_feature), false);
        }
        "autoSkipSubs" => app.set(key, json!(toggled(&s.auto_skip_subs, v)), false),
        "autoTransports" => app.set(key, json!(toggled(&s.auto_transports, v)), false),
        "autoSkip" => dialogs::auto_list(app, false),
        "autoWl" => dialogs::auto_list(app, true),
        "autoHome" | "autoFree" => {
            let title = if key == "autoHome" {
                t("Свои сайты", "Home sites")
            } else {
                t("Зарубежные сайты", "Foreign sites")
            };
            dialogs::prompt(app, FieldAsk { multi: true, hint: "yandex.ru\nvk.ru".into(), ..FieldAsk::new(title, key) });
        }
        "subClient" => {
            app.set(key, json!(v), false);
            if v == "custom" && s.sub_headers.trim().is_empty() {
                act(app, "subHeaders", "");
            }
        }
        "subHeaders" => dialogs::prompt(
            app,
            FieldAsk {
                multi: true,
                empty: true,
                hint: "User-Agent: Happ/4.3.0\nX-Client: ryNet".into(),
                ..FieldAsk::new(t("Заголовки", "Headers"), "subHeaders")
            },
        ),
        "hwid" => dialogs::prompt(app, FieldAsk { empty: true, hint: app.hwid_default.clone(), ..FieldAsk::new("HWID", "hwid") }),
        "color" if v == "own" => dialogs::color(app),
        "color" => app.set_seed_color(if v == "brand" { "" } else { v }),
        "uiScale" => {
            app.set(key, json!(v.parse::<i64>().unwrap_or(0)), false);
            rt::later(0, crate::view::scale);
        }
        "autostart" => app.set_autostart(!s.autostart),
        "update" => {
            let Some(f) = app.update.clone() else { return };
            match v {
                "get" => platform::open(&f.link),
                "post" => platform::open(&f.post),
                _ => app.copy_said(&f.sha256),
            }
        }
        "check" => app.check_update(true),
        "export" => dialogs::backup(app, None),
        "import" => {
            if app.can_import() {
                let ask = filepick::Ask {
                    save: false, name: String::new(), title: t("Импорт настроек", "Import settings"), ext: "rynet"
                };
                filepick::pick(ask, |app, file| {
                    if !file.is_empty() {
                        dialogs::backup(app, Some(file));
                    }
                });
            }
        }
        "debugLog" => app.set_debug_log(!s.debug_log),
        "sendLogs" if s.send_logs => app.set_send_logs(false),
        "sendLogs" => dialogs::confirm(
            app,
            dialogs::Confirm::new(
                t("Отправлять логи разработчику?", "Send logs to the developer?"),
                t(
                    "Включится подробный журнал, и каждые 2 часа работы VPN он будет уходить на api.rynet.app. В нём адреса сайтов и серверов, к которым шли подключения, и версия системы. Ключей и ссылок подписок там нет.",
                    "The verbose log turns on and is sent to api.rynet.app every 2 hours of VPN use. It holds the addresses of sites and servers that were connected to and the system version. No keys or subscription links.",
                ),
                t("Включить", "Turn on"),
                |app| app.set_send_logs(true),
            ),
        ),
        _ => {
            let old = s.to_json();
            let value = match old.get(key) {
                Some(Value::Bool(_)) => json!(matches!(v, "1" | "true")),
                Some(Value::Number(_)) => json!(v.parse::<i64>().unwrap_or(0)),
                Some(Value::String(_)) => json!(v),
                _ => return,
            };
            if old.get(key) != Some(&value) {
                app.set(key, value, reconnects(key));
            }
        }
    }
}

pub fn dns_presets() -> Vec<(String, String)> {
    let mut out = vec![(String::new(), t("Как в настройках", "As in settings"))];
    out.extend(DNS.iter().chain([&DNS_GOOGLE]).map(|d| (d.1.to_string(), d.0.to_string())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn dns() {
        assert_eq!(dns_choice(" "), "auto");
        assert_eq!(dns_choice(DNS[0].1), DNS[0].1);
        assert_eq!(dns_choice("1.2.3.4"), "custom");
    }

    #[test]
    fn toggles() {
        let l = names(&["a", "b"]);
        assert_eq!(toggled(&l, "a"), names(&["b"]));
        assert_eq!(toggled(&l, "c"), names(&["a", "b", "c"]));
    }
}
