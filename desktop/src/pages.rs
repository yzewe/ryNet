use serde_json::{Value, json};

use crate::app::App;
use crate::dialogs::{self, FieldAsk};
use crate::endpoints::{CHANNEL, DNS, DNS_GOOGLE, PRIVACY, SITE, SOURCE};
use crate::model::{FRAGMENTS, HEALTH_STEPS, HOME_BGS, Settings};
use crate::rows::*;
use crate::update::Step;
use crate::util::*;
use crate::{filepick, fmt, platform, rt, sysproxy};

const SEEDS: [(&str, &str, &str); 6] = [
    ("", "Фирменный", "Default"),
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
        (
            "Network",
            "shield",
            t("Подключение", "Connection"),
            t("Автовыбор, обход, режим работы и DNS", "Auto select, anti-censorship, connection mode and DNS"),
        ),
        ("Servers", "dns", t("Серверы", "Servers"), t("Вид списка, пинг, страна и сервисы", "List view, ping, country and services")),
        ("Subscription", "link", t("Подписки", "Subscriptions"), t("Автообновление, клиент и HWID", "Auto-update, client and HWID")),
        ("Look", "palette", t("Оформление", "Appearance"), t("Тема, цвета и масштаб", "Theme, colors and scale")),
        (
            "App",
            "settings",
            t("Приложение", "App"),
            t("Уведомления, плагины, резервная копия и логи", "Notifications, plugins, backup and logs"),
        ),
    ]
}

pub fn parent(page: &str) -> &'static str {
    match page {
        "Auto" | "Dns" => "Network",
        "Ping" => "Servers",
        "Plugins" | "Diag" => "App",
        "Plugin" => "Plugins",
        _ => "",
    }
}

pub fn root(page: &str) -> &str {
    match parent(page) {
        "" => page,
        up => root(up),
    }
}

pub fn trail(app: &App, page: &str) -> Vec<O> {
    match parent(page) {
        "" => Vec::new(),
        up => {
            let mut out = trail(app, up);
            out.push(opt(up, title(app, up)));
            out
        }
    }
}

pub fn depth(page: &str) -> i32 {
    if page.is_empty() { 0 } else { 1 + depth(parent(page)) }
}

pub fn title(app: &App, page: &str) -> String {
    match page {
        "Plugin" => app.plug.title().unwrap_or_else(|| t("Плагин", "Plugin")),
        "Auto" => t("Умный автовыбор", "Smart auto select"),
        "Dns" => t("Режим работы и DNS", "Connection mode and DNS"),
        "Ping" => t("Пинг и страна", "Ping and country"),
        "Plugins" => t("Плагины", "Plugins"),
        "Diag" => t("Диагностика", "Diagnostics"),
        _ => sections().into_iter().find(|x| x.0 == page).map(|x| x.2).unwrap_or_default(),
    }
}

pub fn menu(compact: bool) -> Vec<R> {
    let mut out = Vec::new();
    if compact {
        out.push(
            nav("nav:routes", t("Маршруты", "Routes"), t("Какие сайты и приложения идут через VPN", "Which sites and apps use the VPN"))
                .icon("conversion_path"),
        );
    }
    out.extend(sections().into_iter().map(|(k, icon, title, sub)| nav(format!("section:{k}"), title, sub).icon(icon)));
    out
}

pub fn rows(app: &App, transports: &[String], page: &str) -> Vec<R> {
    match page {
        "Servers" => servers(app),
        "Ping" => ping(app),
        "Auto" => auto(app, transports),
        "Dns" => dns(app),
        "Subscription" => subscription(app),
        "Look" => look(app),
        "App" => general(app),
        "Plugins" => app.plug.list_rows(),
        "Diag" => diag(app),
        "Plugin" => app.plug.page(app),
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

fn auto_state(s: &Settings) -> String {
    match s.auto_whitelist.as_str() {
        _ if !s.auto_feature => t("Выкл · подбирать рабочий сервер автоматически", "Off · pick a working server automatically"),
        _ if !s.auto_select => t("На паузе · сервер выбран вручную", "Paused · manual server selected"),
        "auto" => t("Вкл · белые списки (авто)", "On · whitelists (auto)"),
        "always" => t("Вкл · белые списки (всегда)", "On · whitelists (always)"),
        _ => t("Вкл", "On"),
    }
}

fn dns_state(s: &Settings) -> String {
    let own = s.dns_servers.trim();
    let name = match DNS.iter().find(|d| d.1 == own) {
        Some(d) => d.0.to_string(),
        None if own.is_empty() => t("авто", "auto"),
        None => t("свой", "custom"),
    };
    if s.conn_mode != "tun" {
        return format!("DNS: {name} · {}", t("Прокси", "Proxy"));
    }
    let mtu = if s.mtu > 0 { s.mtu.to_string() } else { t("авто", "auto") };
    format!("DNS: {name} · {} · MTU: {mtu}", t("Весь трафик", "All traffic"))
}

fn network(app: &App) -> Vec<R> {
    let s = &app.settings;
    let mut out = vec![nav("section:Auto", title(app, "Auto"), auto_state(s)), head(t("Защита и обход", "Protection and anti-censorship"))];
    let tun = s.conn_mode == "tun";
    if tun || s.system_proxy && sysproxy::available() {
        let about = if tun {
            t("Если VPN оборвётся, интернет не пойдёт напрямую", "If the VPN drops, traffic won't go direct")
        } else {
            t(
                "Если VPN оборвётся, программы с системным прокси не выйдут в интернет напрямую",
                "If the VPN drops, apps that use the system proxy won't go direct",
            )
        };
        out.push(switch("s:killSwitch", t("Защита от утечки трафика", "Kill switch"), about, s.kill_switch));
    }
    let two = t("Трафик идёт через два сервера: вход и выход", "Traffic goes through two servers: entry and exit");
    out.push(switch("s:chain", t("Цепочка", "Chain"), two, s.chain));
    if s.chain {
        let entry = app.chain_name().map_or_else(|| t("Не выбран", "Not selected"), |c| c.1);
        out.push(nav("s:entry", t("Входной сервер", "Entry server"), entry).nest());
    }
    out.push(switch(
        "s:fragment",
        t("Фрагментация TLS", "TLS fragmentation"),
        t("Помогает обойти блокировки у части провайдеров", "Helps get past blocking at some providers"),
        s.fragment,
    ));
    if s.fragment {
        let now = s.fragment_preset().map_or(-1, |i| i as i64);
        let mut list: Vec<(i64, String)> = FRAGMENTS.iter().enumerate().map(|(i, f)| (i as i64, t(f.0, f.1))).collect();
        list.push((-1, t("Своя", "Custom")));
        let sub = match now {
            0 => t(
                "Крупные фрагменты — почти без задержки · 100–200 байт, 10–20 мс",
                "Large fragments — almost no delay · 100–200 bytes, 10–20 ms",
            ),
            1 => t("Если с лёгкой всё ещё блокирует · 30–60 байт, 10–30 мс", "If light still gets blocked · 30–60 bytes, 10–30 ms"),
            2 => t(
                "Мелкие фрагменты — дольше соединение · 5–20 байт, 20–50 мс",
                "Small fragments — slower to connect · 5–20 bytes, 20–50 ms",
            ),
            _ => t("%1 байт, пауза %2 мс", "%1 bytes, %2 ms pause")
                .replace("%1", &s.fragment_length.replace('-', "–"))
                .replace("%2", &s.fragment_interval.replace('-', "–")),
        };
        out.push(choice("seg", "s:strength", t("Сила фрагментации", "Fragmentation strength"), &list, &now).sub(sub));
    }
    out.push(head(t("Контроль соединения", "Connection monitor")));
    out.push(switch(
        "s:healthCheck",
        t("Следить за связью", "Monitor connection"),
        t("Проверять, отвечает ли текущий сервер", "Check that the active server responds"),
        s.health_check,
    ));
    if s.health_check {
        out.push(
            switch(
                "s:healthNotify",
                t("Уведомлять о сбое", "Notify on failure"),
                t("Показывать уведомление, если сервер не отвечает", "Show a notification when the server stops responding"),
                s.health_notify,
            )
            .nest(),
        );
        let list = [(false, t("Только уведомить", "Just notify")), (true, t("Сменить сервер", "Switch server"))];
        out.push(steps("s:healthSec", t("Интервал проверки", "Check interval"), &HEALTH_STEPS, s.health_sec, every));
        let row = choice("seg", "s:autoSwitch", t("Если сервер не отвечает", "If server doesn't respond"), &list, &s.auto_switch);
        let by_auto = t("Сейчас сервер меняет автовыбор", "Auto select handles this now");
        out.push(if s.auto_select { row.sub(by_auto).off(true) } else { row });
    }
    if !cfg!(target_os = "macos") {
        let screen = if platform::WINDOWS {
            t("Когда экран погас или заблокирован", "When the screen is off or locked")
        } else {
            t("Когда экран заблокирован", "When the screen is locked")
        };
        out.extend([
            head(t("Автоматика", "Automation")),
            switch("s:wifiPause", t("Пауза в Wi-Fi", "Pause on Wi-Fi"), crate::pause::about(), s.wifi_pause),
            switch("s:lockOff", t("Отключение через 30 мин без экрана", "Disconnect after 30 min with screen off"), screen, s.lock_off),
        ]);
    }
    out.extend([head(t("Сеть", "Network")), nav("section:Dns", title(app, "Dns"), dns_state(s))]);
    out
}

fn dns(app: &App) -> Vec<R> {
    let s = &app.settings;
    let tun = s.conn_mode == "tun";
    let mut dns = vec![("auto".to_string(), t("Авто", "Auto"))];
    dns.extend(DNS.iter().map(|d| (d.1.to_string(), d.0.to_string())));
    dns.push(("custom".into(), t("Свой", "Custom")));
    let own = dns_choice(&s.dns_servers);
    let mut dns_row = choice("pick", "s:dns", t("DNS для сайтов", "Site DNS"), &dns, &own);
    if own == "custom" {
        dns_row = dns_row.sub(s.dns_servers.split_whitespace().collect::<Vec<_>>().join(", "));
    }
    let via = ["auto", "cloudflare", "google", "system", "custom"].map(String::from);
    let via = pairs(&via, vec![t("Авто", "Auto"), "Cloudflare".into(), "Google".into(), t("Системный", "System"), t("Свой", "Custom")]);
    let mut via_row = choice("pick", "s:serverDns", t("DNS для серверов", "Server DNS"), &via, &s.server_dns);
    if s.server_dns == "custom" {
        via_row = via_row.sub(s.server_dns_custom.clone());
    }
    let ways = pairs(&["tun", "proxy"].map(String::from), vec![t("Весь трафик", "All traffic"), t("Прокси", "Proxy")]);
    let about = if tun {
        t("Трафик приложений идёт через VPN по правилам маршрутов", "App traffic goes through the VPN according to your routes")
    } else {
        t("Через VPN идёт то, что настроено на прокси", "Only apps configured for the proxy use the VPN")
    };
    let mut out = vec![choice("seg", "s:connMode", t("Режим работы", "Connection mode"), &ways, &s.conn_mode).sub(about)];
    out.push(gap());
    let mut size = None;
    if tun {
        if !app.tun_capable {
            out.push(
                nav(
                    "s:grant",
                    t("Разрешить режим «Весь трафик»", "Allow “All traffic” mode"),
                    t("Один раз попросит пароль администратора", "Asks for the administrator password once"),
                )
                .off(app.granting),
            );
        }
        let about = if app.local_busy {
            t("Порт занят другой программой, выберите другой", "Another app is using this port, choose a different one")
        } else {
            t("Для программ, где прокси указан вручную", "For apps with a proxy set manually")
        };
        out.push(nav("s:port", t("Порт прокси", "Proxy port"), about).value(format!("127.0.0.1:{}", s.port)));
        let mut mtu: Vec<(i64, String)> = vec![(0, t("Авто", "Auto")), (1500, "1500".into()), (1400, "1400".into()), (1280, "1280".into())];
        let own = !mtu.iter().any(|m| m.0 == s.mtu);
        mtu.push((-1, t("Свой", "Custom")));
        let row = choice("pick", "s:mtu", "MTU", &mtu, &if own { -1 } else { s.mtu });
        size = Some(if own { row.value(s.mtu.to_string()) } else { row });
    } else {
        if sysproxy::available() {
            out.push(switch(
                "s:systemProxy",
                t("Системный прокси", "System proxy"),
                t("Браузер и программы пойдут через прокси сами", "Browsers and apps use the proxy automatically"),
                s.system_proxy,
            ));
        }
        out.push(nav("s:port", t("Порт", "Port"), "").value(format!("127.0.0.1:{}", s.port)));
    }
    out.extend([
        head("DNS"),
        dns_row,
        via_row,
        switch(
            "s:fakeDns",
            "FakeDNS",
            t("Сайты открываются быстрее, без ожидания DNS", "Sites open faster, without waiting for DNS"),
            s.fake_dns,
        ),
        gap(),
    ]);
    out.extend(size);
    out.push(switch(
        "s:ipv4Only",
        t("Только IPv4", "IPv4 only"),
        t("Соединения и DNS только по IPv4", "Use IPv4 for connections and DNS"),
        s.ipv4_only,
    ));
    if app.tun_capable && platform::revocable() {
        out.push(gap());
        let row = nav(
            "s:revoke",
            t("Забрать разрешение на «Весь трафик»", "Remove “All traffic” permission"),
            t("Останется режим прокси, вернуть можно здесь же", "Proxy mode stays, you can allow it again here"),
        );
        out.push(row.off(app.granting));
    }
    out
}

fn servers(app: &App) -> Vec<R> {
    let s = &app.settings;
    let names = |list: &[&str]| list.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let mut services = s.services.iter().take(3).map(|x| x.title()).collect::<Vec<_>>().join(", ");
    if s.services.len() > 3 {
        services += &format!(" +{}", s.services.len() - 3);
    }
    let mut state = ping_ways().into_iter().find(|w| w.0 == s.ping_mode).map(|w| w.1).unwrap_or_default();
    if s.ping_on_start {
        state += &t(" · при запуске", " · at launch");
    }
    if s.exit_flags {
        state += &t(" · флаг по IP", " · IP flag");
    }
    vec![
        choice(
            "seg",
            "s:view",
            t("Вид списка", "List view"),
            &pairs(&names(&["groups", "single"]), vec![t("По группам", "By groups"), t("Единый список", "Single list")]),
            &s.view,
        ),
        choice(
            "seg",
            "s:grid",
            t("Карточки серверов", "Server cards"),
            &pairs(&names(&["2x1", "1x1"]), vec![t("Компактные", "Compact"), t("Широкие", "Wide")]),
            &s.grid,
        ),
        choice(
            "seg",
            "s:sort",
            t("Сортировка", "Sorting"),
            &pairs(&names(&["default", "ping", "name"]), vec![t("По умолчанию", "Default"), t("По пингу", "By ping"), t("А–Я", "A–Z")]),
            &s.sort,
        ),
        choice(
            "seg",
            "s:serverInfo",
            t("Подпись в карточке", "Card caption"),
            &pairs(
                &names(&["description", "protocol", "none"]),
                vec![t("Описание", "Description"), t("Протокол", "Protocol"), t("Ничего", "None")],
            ),
            &s.server_info,
        ),
        head(t("Проверки", "Checks")),
        nav("section:Ping", title(app, "Ping"), state),
        nav(
            "s:services",
            t("Сервисы", "Services"),
            if services.is_empty() { t("Сервисы не выбраны", "No services selected") } else { services },
        ),
    ]
}

fn ping_ways() -> Vec<(String, String)> {
    let mut ways = vec![("tcp".to_string(), "TCP".to_string())];
    if !platform::WINDOWS {
        ways.push(("icmp".into(), "ICMP".into()));
    }
    ways.push(("proxy".into(), t("Через сервер", "Via server")));
    ways.push(("proxy2".into(), t("Через сервер ×2", "Via server ×2")));
    ways
}

fn ping(app: &App) -> Vec<R> {
    let s = &app.settings;
    let or = |v: &str| if v.is_empty() { t("По умолчанию", "Default") } else { v.to_string() };
    vec![
        choice("pick", "s:pingMode", t("Способ замера", "Measure method"), &ping_ways(), &s.ping_mode),
        switch(
            "s:pingOnStart",
            t("Пинг при запуске", "Ping on startup"),
            t("Проверять серверы при открытии приложения", "Check servers when the app opens"),
            s.ping_on_start,
        ),
        nav("s:pingUrl", t("URL проверки", "Test URL"), or(&s.ping_url)),
        head(t("Определение страны", "Country detection")),
        switch(
            "s:exitFlags",
            t("Флаг по IP выхода", "Flag by exit IP"),
            t("Определяется через внешний сервис, точнее названия", "Detected via an external service, more accurate than the name"),
            s.exit_flags,
        ),
        nav("s:ipUrl", t("URL определения IP", "IP lookup URL"), or(&s.ip_url)),
        steps("s:pingParallel", t("Серверов одновременно", "Servers at once"), &PARALLEL, s.ping_parallel, |n| {
            n.to_string()
        }),
        steps("s:pingTimeout", t("Таймаут", "Timeout"), &TIMEOUTS, s.ping_timeout, every),
    ]
}

fn every(n: i64) -> String {
    if n < 60 { t("%1 с", "%1 s").replace("%1", &n.to_string()) } else { t("%1 мин", "%1 min").replace("%1", &(n / 60).to_string()) }
}

fn steps(id: &str, title: String, list: &[i64], now: i64, label: impl Fn(i64) -> String) -> R {
    let near = list.iter().min_by_key(|x| (**x - now).abs()).copied().unwrap_or(now);
    choice("steps", id, title, &list.iter().map(|n| (*n, label(*n))).collect::<Vec<_>>(), &near)
}

fn auto(app: &App, transports: &[String]) -> Vec<R> {
    let s = &app.settings;
    let mut out = vec![switch(
        "s:autoFeature",
        t("Умный автовыбор", "Smart auto select"),
        t("Автоматически подбирает рабочий и быстрый сервер", "Automatically picks a working, fast server"),
        s.auto_feature,
    )];
    if !s.auto_feature {
        return out;
    }
    if !s.auto_select {
        out.push(nav(
            "s:autoBack",
            t("Вернуться к автовыбору", "Return to auto select"),
            t("Сейчас сервер выбран вручную", "A server is selected manually"),
        ));
    }
    out.push(head(t("Где искать", "Where to look")));
    if app.subs.len() > 1 {
        out.push(chips(
            "s:autoSkipSubs",
            app.subs.iter().map(|x| opt(x.id.as_str(), x.name()).on(!s.auto_skip_subs.contains(&x.id))).collect(),
        ));
        out.push(row("gap", "g1", ""));
    }
    let skipped: usize = s.auto_skip.values().map(Vec::len).sum();
    let mut skips: Vec<String> = s.auto_skip_countries.iter().map(|c| crate::fmt::country_name(c)).collect();
    skips.extend(dialogs::words(&s.auto_skip_names));
    if skipped > 0 {
        skips.push(plural(skipped as i64, "сервер", "сервера", "серверов", "server"));
    }
    let skip = if !skips.is_empty() {
        skips.join(", ")
    } else {
        t("Серверы, которые автовыбор не использует", "Servers auto select skips")
    };
    out.push(nav("s:autoSkip", t("Исключённые серверы", "Excluded servers"), skip));
    out.push(switch(
        "s:autoPins",
        t("Предпочитать закреплённые", "Prefer pinned servers"),
        t("Выбирать закреплённый сервер при близком пинге", "Pick a pinned server when ping is close"),
        s.auto_pins,
    ));
    let lists =
        pairs(&["auto", "always", "never"].map(String::from), vec![t("Авто", "Auto"), t("Всегда", "Always"), t("Никогда", "Never")]);
    let about = match s.auto_whitelist.as_str() {
        "auto" => t("Определять по тому, какие сайты открываются напрямую", "Detect by which sites open directly"),
        "always" => t("Считать, что белые списки включены всегда", "Always assume whitelists are on"),
        _ => t("Считать сеть всегда открытой", "Always assume an open network"),
    };
    let (subs, servers) = (s.auto_wl_subs.len() as i64, s.auto_wl.values().map(|l| l.len() as i64).sum::<i64>());
    let mut marked = Vec::new();
    if subs > 0 {
        marked.push(plural(subs, "подписка", "подписки", "подписок", "subscription"));
    }
    if servers > 0 {
        marked.push(plural(servers, "сервер", "сервера", "серверов", "server"));
    }
    let first = t("Проверяются первыми, когда включены белые списки", "Checked first when whitelists are on");
    out.push(choice("seg", "s:autoWhitelist", t("Белые списки", "Whitelists"), &lists, &s.auto_whitelist).sub(about));
    out.push(row("gap", "g2", ""));
    out.push(nav("s:autoWl", t("Для белых списков", "For whitelists"), if marked.is_empty() { first } else { marked.join(", ") }));
    let min = |n: i64| t("%1 мин", "%1 min").replace("%1", &n.to_string());
    let ms = |n: i64| t("%1 мс", "%1 ms").replace("%1", &n.to_string());
    let times = [(5, min(5)), (15, min(15)), (30, min(30)), (0, t("Только при сбое", "On failure only"))];
    let margins = [(30, ms(30)), (50, ms(50)), (100, ms(100))];
    let known = |list: &[(i64, String)], v: i64, d: i64| if list.iter().any(|x| x.0 == v) { v } else { d };
    out.push(choice("seg", "s:autoInterval", t("Интервал проверки", "Check interval"), &times, &known(&times, s.auto_interval, 15)));
    out.push(choice(
        "seg",
        "s:autoMargin",
        t("Менять, если быстрее на", "Switch if faster by"),
        &margins,
        &known(&margins, s.auto_margin, 50),
    ));
    out.push(row("gap", "g3", ""));
    out.push(switch(
        "s:autoSpeed",
        t("Учитывать скорость", "Factor in speed"),
        t("При близком пинге выбирает более быстрый", "With similar ping, picks the faster one"),
        s.auto_speed,
    ));
    if !cfg!(target_os = "macos") {
        out.push(switch(
            "s:autoSaveData",
            t("Экономить лимитный трафик", "Save metered data"),
            t("Проверять меньше серверов в лимитной сети", "Check fewer servers on a metered network"),
            s.auto_save_data,
        ));
    }
    out.push(switch(
        "s:autoNotify",
        t("Сообщать о смене", "Notify on switch"),
        t("Уведомление, когда автовыбор переключил сервер", "A notification when auto select switches the server"),
        s.auto_notify,
    ));
    if s.auto_whitelist == "auto" {
        out.push(head(t("Сайты проверки белых списков", "Whitelist check sites")));
        out.push(nav("s:autoHome", t("Доступные сайты", "Reachable sites"), s.auto_home.clone()));
        out.push(nav("s:autoFree", t("Зарубежные сайты", "Foreign sites"), s.auto_free.clone()));
    }
    let mut kinds = transports.to_vec();
    kinds.extend(s.auto_transports.iter().filter(|x| !transports.contains(x)).cloned());
    if kinds.len() > 1 || !s.auto_transports.is_empty() {
        out.push(head(t("Предпочитать транспорт", "Prefer transport")));
        out.push(chips("s:autoTransports", kinds.iter().map(|k| opt(k.as_str(), k.as_str()).on(s.auto_transports.contains(k))).collect()));
    }
    out
}

fn subscription(app: &App) -> Vec<R> {
    let s = &app.settings;
    let clients =
        pairs(&["rynet", "happ", "custom"].map(String::from), vec!["ryNet".into(), "Happ".into(), t("Свои заголовки", "Custom headers")]);
    let count = app.subs.iter().filter(|x| !x.is_local()).count() as i64;
    let mut out = vec![
        nav(
            "s:refreshSubs",
            t("Обновить подписки сейчас", "Update subscriptions now"),
            if app.busy() {
                t("Обновление…", "Updating…")
            } else {
                plural(count, "подписка", "подписки", "подписок", "subscription")
            },
        )
        .off(count == 0 || app.busy()),
        head(t("Обновление", "Updates")),
        switch(
            "s:autoUpdate",
            t("Автообновление", "Auto-update"),
            t("Обновлять подписки в фоне", "Refresh subscriptions in the background"),
            s.auto_update,
        ),
        switch(
            "s:subRenew",
            t("Обновлять при сбое", "Refresh on server failure"),
            t(
                "Если сервер не отвечает, взять его новые настройки из подписки",
                "If the server doesn't answer, get its new settings from the subscription",
            ),
            s.sub_renew,
        ),
        switch(
            "s:refreshNotices",
            t("Сообщения об обновлении", "Update messages"),
            t("Показывать в приложении число серверов", "Show the server count in the app"),
            s.refresh_notices,
        ),
        choice("seg", "s:subClient", t("Клиент подписки", "Subscription client"), &clients, &s.sub_client),
    ];
    if s.sub_client == "custom" {
        let own = s.sub_headers.trim();
        out.push(nav("s:subHeaders", t("Заголовки", "Headers"), if own.is_empty() { t("Не заданы", "Not set") } else { own.to_string() }));
    }
    out.push(gap());
    out.push(switch(
        "s:sendHwid",
        t("Отправлять HWID", "Send HWID"),
        t("Передавать ID устройства для учёта лимита подключений", "Send device ID to track connection limits"),
        s.send_hwid,
    ));
    if s.send_hwid {
        out.push(
            nav(
                "s:hwid",
                "HWID",
                if s.hwid.is_empty() {
                    t("%1 · по умолчанию", "%1 · default").replace("%1", &app.hwid_default)
                } else {
                    s.hwid.clone()
                },
            )
            .nest(),
        );
    }
    out
}

fn look(app: &App) -> Vec<R> {
    let s = &app.settings;
    let themes = pairs(
        &["system", "light", "dark", "amoled"].map(String::from),
        vec![t("Авто", "Auto"), t("Светлая", "Light"), t("Тёмная", "Dark"), "AMOLED".into()],
    );
    let scales: Vec<(i64, String)> =
        [0, 90, 100, 110, 125, 150, 175, 200].iter().map(|n| (*n, if *n == 0 { t("Авто", "Auto") } else { format!("{n}%") })).collect();
    let (accent, about) = if platform::WINDOWS {
        (t("Динамические цвета", "Dynamic colors"), t("Цвета берутся из акцента Windows", "Colors come from the Windows accent"))
    } else {
        (t("Цвет акцента системы", "System accent color"), t("Цвета берутся из акцента системы", "Colors follow the system accent"))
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
    let mut out = Vec::new();
    if crate::theme::styled() {
        let styles = pairs(
            &["windows", "rynet"].map(String::from),
            vec![if cfg!(target_os = "macos") { "macOS" } else { "Windows" }.into(), "ryNet".into()],
        );
        out.push(choice("seg", "s:style", t("Стиль", "Style"), &styles, &s.style));
    }
    let grounds = pairs(&HOME_BGS.map(String::from), vec![t("Точки", "Dots"), t("Гладкий", "Smooth"), t("Без фона", "Plain")]);
    if crate::theme::native() {
        let now = if s.theme == "amoled" { "dark".into() } else { s.theme.clone() };
        out.push(choice("seg", "s:theme", t("Тема", "Theme"), &themes[..3], &now));
        out.push(choice("seg", "s:homeBg", t("Фон главного экрана", "Home screen background"), &grounds, &s.home_bg));
        return out;
    }
    out.push(choice("seg", "s:theme", t("Тема", "Theme"), &themes, &s.theme));
    out.push(head(t("Цвета", "Colors")));
    out.push(switch("s:wallpaperColors", accent, about, s.wallpaper_colors));
    out.push(row("swatches", "s:color", "").opts(colors));
    let scale = if scales.iter().any(|x| x.0 == s.ui_scale) { s.ui_scale } else { 0 };
    out.push(choice("seg", "s:uiScale", t("Масштаб", "Scale"), &scales, &scale));
    out.push(head(t("Фон главного экрана", "Home screen background")));
    out.push(choice("grounds", "s:homeBg", "", &grounds, &s.home_bg));
    if !crate::theme::fluent() {
        out.extend([
            steps("s:cardRadius", t("Скругление карточек", "Card corners"), &CORNERS, s.section_radius, |n| {
                n.to_string()
            }),
            choice(
                "seg",
                "s:sectionDivider",
                t("Строки в группах", "Rows in groups"),
                &pairs(&["none", "gap"].map(String::from), vec![t("Слитно", "Joined"), t("С зазором", "Separated")]),
                &s.section_divider,
            ),
        ]);
    }
    out
}

fn general(app: &App) -> Vec<R> {
    let s = &app.settings;
    let mut out = vec![
        switch(
            "s:autostart",
            t("Запуск при входе в систему", "Start at sign-in"),
            t("Запускать ryNet и сразу подключаться", "Launch ryNet and connect automatically"),
            s.autostart,
        ),
        switch(
            "s:notifications",
            t("Уведомления", "Notifications"),
            t("Обрыв связи, смена сервера, подписки и обновления", "Connection drops, server switches, subscriptions and updates"),
            s.notifications,
        ),
        head(t("Инструменты", "Tools")),
        nav(
            "section:Plugins",
            t("Плагины", "Plugins"),
            t("Дополнительные протоколы и провайдеры (.rnp)", "Extra protocols and providers (.rnp)"),
        ),
        nav("section:Diag", t("Диагностика", "Diagnostics"), t("Логи, отправка отчётов и состояние VPN", "Logs, reports and VPN status")),
        head(t("Резервная копия", "Backup")),
        nav(
            "s:export",
            t("Сохранить копию", "Save backup"),
            t("Подписки, маршруты и настройки в один файл", "Save subscriptions, routes and settings to a file"),
        ),
        nav(
            "s:import",
            t("Восстановить из копии", "Restore backup"),
            t("Перенести данные из сохранённого файла", "Import data from a backup file"),
        ),
        nav("s:reset", t("Сбросить настройки", "Reset settings"), t("Вернуть значения по умолчанию", "Go back to the defaults")),
        head(t("Обновление", "Update")),
    ];
    if let Some(f) = &app.update {
        out.push(
            row("entry", "update", t("Доступна версия %1", "Version %1 is available").replace("%1", &f.version))
                .icon("campaign")
                .tone(ACCENT),
        );
        if !f.changelog.is_empty() {
            out.push(text(f.changelog.clone()));
        }
        let get = match app.update_step {
            Step::Idle if f.installs() => btn("get", t("Установить %1", "Install %1").replace("%1", &f.version), "main").icon("download"),
            Step::Idle => btn("get", t("Скачать", "Download"), "main").icon("download"),
            Step::Load(n) => btn("get", t("Скачивание: %1%", "Downloading: %1%").replace("%1", &n.to_string()), "main").off(true),
            Step::Install => btn("get", t("Установка…", "Installing…"), "main").off(true),
            Step::Done => btn("get", t("Перезапустить ryNet", "Restart ryNet"), "main").icon("refresh"),
        };
        let mut b = vec![get];
        if !f.post.is_empty() {
            b.push(btn("post", t("Открыть пост", "Open post"), "flat"));
        }
        if !f.sha256.is_empty() {
            b.push(btn("sha", t("Скопировать SHA-256", "Copy SHA-256"), "flat"));
        }
        out.push(btns("s:update", b));
        out.push(row("gap", "ug", ""));
    }
    let check = if app.update_checking {
        t("Проверка…", "Checking…")
    } else {
        t("Установлена версия ", "Installed version ") + platform::VERSION
    };
    out.extend([
        nav("s:check", t("Проверить обновления", "Check for updates"), check).off(app.update_checking),
        switch("s:updateCheck", t("Проверять автоматически", "Check automatically"), t("Раз в день", "Once a day"), s.update_check),
        head(t("О приложении", "About")),
        nav("s:version", t("Версия", "Version"), format!("ryNet {}", platform::VERSION)),
        nav("s:site", t("Сайт и документация", "Site and docs"), "rynet.app"),
        nav("s:channel", t("Канал обновлений", "Updates channel"), "@ryNetApp"),
        nav("s:source", t("Исходный код", "Source code"), "GitHub"),
        nav("s:privacy", t("Политика конфиденциальности", "Privacy policy"), "rynet.app/privacy"),
    ]);
    out
}

fn diag(app: &App) -> Vec<R> {
    let s = &app.settings;
    let size = std::fs::metadata(crate::store::path("core.log")).map_or(0, |m| m.len() as i64);
    let sent = crate::reports::state().sent_at;
    let sent =
        if s.send_logs && sent > 0 { t("отправлено ", "sent ") + &fmt::ago((now_ms() - sent) / 1000) } else { String::new() };
    let mut out = vec![
        head(t("Запись", "Recording")).on(true),
        switch("s:debugLog", t("Подробные логи", "Verbose logs"), if size > 0 { fmt::bytes(size) } else { String::new() }, s.debug_log),
        switch("s:sendLogs", t("Отправлять логи разработчику", "Send logs to the developer"), sent, s.send_logs),
        nav("nav:log", t("Логи", "Logs"), t("Просмотр и сохранение", "View and save")),
        head(t("Служба VPN", "VPN service")),
    ];
    let live = app.phase == crate::app::Phase::On;
    out.push(match app.usage.as_ref().filter(|_| live) {
        Some(u) => row("facts", "", "").opts(facts(u)),
        None => {
            let state = if live { t("Загрузка данных…", "Loading…") } else { t("VPN выключен", "VPN is off") };
            row("facts", "", "").opts(vec![opt("", t("Состояние", "Status")).sub(state)])
        }
    });
    out
}

fn facts(u: &Obj) -> Vec<O> {
    let n = |k: &str| u.get(k).and_then(Value::as_i64);
    let of = |k: &str| n(k).unwrap_or(0);
    let mut out = Vec::new();
    let mut fact = |name: String, value: String| out.push(opt("", name).sub(value));
    if let Some(rss) = n("rss") {
        fact(t("Память", "Memory"), fmt::bytes(rss));
    }
    if let Some(own) = n("own") {
        fact(t("Из неё своя", "Private"), fmt::bytes(own));
    }
    fact(t("Процессор", "CPU"), t("%1 с", "%1 s").replace("%1", &fmt::decimal(of("cpuMs") as f64 / 1000.0, 1)));
    if let Some(w) = n("wakeups") {
        let rate = fmt::decimal(w as f64 / of("ageS").max(1) as f64, 1);
        fact(t("Пробуждения", "Wakeups"), format!("{w} · {}", t("%1 в секунду", "%1 per second").replace("%1", &rate)));
    }
    let all = t("%1 TCP · %2 UDP · TCP за сеанс: %3", "%1 TCP · %2 UDP · TCP this session: %3");
    let all = all.replace("%1", &of("tcp").to_string()).replace("%2", &of("udp").to_string()).replace("%3", &of("tcpTotal").to_string());
    fact(t("Соединения", "Connections"), all);
    fact(t("DNS-запросы", "DNS queries"), of("dns").to_string());
    let errors: Vec<i64> = array(u.get("errors")).iter().filter_map(num).collect();
    if let [a, b, c, d, e] = errors[..]
        && errors.iter().any(|x| *x > 0)
    {
        let line = t("таймаут %1 · TLS %2 · сброс %3 · отказ %4 · прочие %5", "timeout %1 · TLS %2 · reset %3 · refused %4 · other %5");
        let line = [a, b, c, d, e].iter().enumerate().fold(line, |l, (i, x)| l.replace(&format!("%{}", i + 1), &x.to_string()));
        fact(t("Ошибки", "Errors"), line);
    }
    fact(t("Трафик", "Traffic"), format!("↓ {} · ↑ {}", fmt::bytes(of("down")), fmt::bytes(of("up"))));
    out
}

pub fn poll_usage(app: &mut App) {
    app.core.request(json!({"cmd": "health"}), |app, r| {
        app.usage = Some(r).filter(|r| r.contains_key("cpuMs"));
        app.mark(crate::app::SETTINGS);
    });
}

fn reconnects(key: &str) -> bool {
    matches!(key, "fakeDns" | "fragment" | "killSwitch" | "ipv4Only" | "connMode" | "serverDns" | "mtu")
}

pub fn toggled(list: &[String], one: &str) -> Vec<String> {
    let mut out: Vec<String> = list.iter().filter(|x| *x != one).cloned().collect();
    if out.len() == list.len() {
        out.push(one.into());
    }
    out
}

pub fn opened(app: &mut App, page: &str) {
    if page == "Auto" {
        app.load_auto_servers(|app, groups, transports| {
            app.auto_groups = groups;
            app.auto_transports = transports;
            app.mark(crate::app::AUTO | crate::app::DIALOG);
        });
    }
    if page == "Plugins" {
        dialogs::plugins::reload(app);
    }
    if page == "Plugin" {
        dialogs::plugins::logs(app);
    }
}

pub fn act(app: &mut App, key: &str, v: &str) {
    let s = app.settings.clone();
    let ask = |app: &mut App, title: String, key: &str| dialogs::prompt(app, FieldAsk::new(title, key));
    match key {
        "dns" => match v {
            "custom" => dialogs::prompt(
                app,
                FieldAsk {
                    multi: true,
                    empty: true,
                    hint: "https://dns.example/dns-query".into(),
                    ..FieldAsk::new(t("DNS для сайтов", "Site DNS"), "dns")
                },
            ),
            "auto" => app.set("dnsServers", json!(""), true),
            v => app.set("dnsServers", json!(v), true),
        },
        "serverDns" if v == "custom" => {
            let hint = "1.1.1.1\nhttps://dns.example/dns-query\ntls://dns.example";
            dialogs::prompt(
                app,
                FieldAsk {
                    multi: true, hint: hint.into(), ..FieldAsk::new(t("DNS для серверов", "Server DNS"), "serverDnsCustom")
                },
            );
        }
        "chain" if s.chain => app.set("chain", json!(false), true),
        "chain" => {
            let ready = Settings { chain: true, ..s }.chain_entry().is_some();
            app.set("chain", json!(true), ready);
        }
        "entry" => app.open_entry_picker(),
        "strength" => match v.parse::<usize>().ok().and_then(|i| FRAGMENTS.get(i)) {
            Some(f) => {
                let next = Settings { fragment_length: f.2.into(), fragment_interval: f.3.into(), ..s };
                app.apply(next, true);
            }
            None => dialogs::prompt(
                app,
                FieldAsk {
                    hint: "10-30 10-20".into(),
                    ..FieldAsk::new(t("Размер, байт · пауза, мс", "Size, bytes · pause, ms"), "fragment")
                },
            ),
        },
        "grant" => app.grant_tun(),
        "revoke" => app.revoke_tun(),
        "mtu" if v == "-1" => dialogs::prompt(app, FieldAsk { empty: true, hint: "1280–9000".into(), ..FieldAsk::new("MTU", "mtu") }),
        "autoBack" => app.set("autoSelect", json!(true), false),
        "refreshSubs" => app.refresh_all(),
        "version" => app.copy_said(&format!("ryNet {}", platform::VERSION)),
        "systemProxy" => app.set_system_proxy(!s.system_proxy),
        "port" => ask(app, t("Порт", "Port"), "port"),
        "pingUrl" => dialogs::prompt(
            app,
            FieldAsk {
                empty: true,
                multi: true,
                hint: "http://www.gstatic.com/generate_204".into(),
                about: t(
                    "Можно указать несколько URL: сервер считается рабочим, если отвечает хотя бы один",
                    "You can enter several URLs: a server counts as working if at least one responds",
                ),
                ..FieldAsk::new(t("URL проверки", "Test URL"), "pingUrl")
            },
        ),
        "ipUrl" => dialogs::prompt(
            app,
            FieldAsk {
                empty: true,
                reset: true,
                hint: "https://api.ipify.org".into(),
                about: t(
                    "Для IP текущего подключения: текст с IP или JSON с полями ip и country_code (для флага). Список серверов всегда проверяет ipwho.is",
                    "For the active connection's IP: plain IP text, or JSON with ip and country_code (for the flag). The server list always uses ipwho.is",
                ),
                ..FieldAsk::new(t("URL определения IP", "IP lookup URL"), "ipUrl")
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
                t("Доступные сайты", "Reachable sites")
            } else {
                t("Зарубежные сайты", "Foreign sites")
            };
            let hint = if key == "autoHome" { "yandex.ru\nvk.ru" } else { "google.com\ncloudflare.com" };
            dialogs::prompt(app, FieldAsk { multi: true, hint: hint.into(), ..FieldAsk::new(title, key) });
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
        "hwid" => dialogs::prompt(
            app,
            FieldAsk {
                empty: true,
                hint: app.hwid_default.clone(),
                about: t(
                    "Новый HWID провайдер подписки считает новым устройством",
                    "The subscription provider treats a new HWID as a new device",
                ),
                random: true,
                ..FieldAsk::new("HWID", "hwid")
            },
        ),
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
                "get" => app.install_update(),
                "post" => platform::open(&f.post),
                _ => app.copy_said(&f.sha256),
            }
        }
        "site" => platform::open(SITE),
        "channel" => platform::open(CHANNEL),
        "source" => platform::open(SOURCE),
        "privacy" => platform::open(PRIVACY),
        "check" => app.check_update(true),
        "export" => dialogs::backup(app, None),
        "import" => {
            if app.can_import() {
                let ask =
                    filepick::Ask {
                        save: false, name: String::new(), title: t("Восстановить из копии", "Restore backup"), ext: "rynet"
                    };
                filepick::pick(ask, |app, file| {
                    if !file.is_empty() {
                        dialogs::backup(app, Some(file));
                    }
                });
            }
        }
        "reset" => dialogs::confirm(
            app,
            dialogs::Confirm::new(
                t("Сбросить настройки?", "Reset settings?"),
                t(
                    "Настройки станут такими, как после установки. Подписки, серверы, маршруты и HWID останутся.",
                    "Settings go back to how they were after install. Subscriptions, servers, routes and HWID stay.",
                ),
                t("Сбросить настройки", "Reset settings"),
                |app| {
                    let was = app.settings.clone();
                    app.apply(Settings { autostart: was.autostart, ..was.reset() }, true);
                    if was.autostart {
                        app.set_autostart(false);
                    }
                    rt::later(0, crate::view::scale);
                    app.say(t("Настройки сброшены", "Settings reset"));
                },
            )
            .bad(),
        ),
        "debugLog" => app.set_debug_log(!s.debug_log),
        "sendLogs" if s.send_logs => app.set_send_logs(false),
        "sendLogs" => dialogs::confirm(
            app,
            dialogs::Confirm::new(
                t("Отправлять логи разработчику?", "Send logs to the developer?"),
                t(
                    "Включатся подробные логи, и каждые 2 часа работы VPN они будут уходить на api.rynet.app. В них адреса сайтов и серверов, к которым шли подключения, версия системы и настройки ryNet. Ключей и ссылок подписок там нет.",
                    "Verbose logs turn on and are sent to api.rynet.app every 2 hours of VPN use. They hold the addresses of sites and servers that were connected to, the system version and ryNet settings. No keys or subscription links.",
                ),
                t("Отправлять логи", "Send logs"),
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
