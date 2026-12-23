use serde_json::json;

use crate::app::*;
use crate::list::{self, SEP};
use crate::local;
use crate::model::{Server, by_remarks};
use crate::rows::*;
use crate::subs::Link;
use crate::util::*;
use crate::{dialogs, filepick, pages, platform, routes, store};

pub fn section(app: &mut App, page: &str) {
    app.set_settings_page(page);
    let open = if page.is_empty() { "Network" } else { page };
    pages::opened(app, open);
}

pub fn act(app: &mut App, id: &str, v: &str) {
    let (scope, rest) = id.split_once(':').unwrap_or((id, ""));
    match scope {
        "win" => window(app, rest, v),
        "nav" => go(app, rest),
        "home" => home(app, rest, v),
        "srv" => servers(app, rest, v),
        "section" => section(app, rest),
        "s" => {
            pages::act(app, rest, v);
            app.mark(SETTINGS);
        }
        "log" => log(app, if rest.is_empty() { v } else { rest }, v),
        "intro" => intro(app, rest, v),
        "route" => routes::act(app, rest, v),
        "routes" => routes::go(app, rest, v),
        "rest" => routes::rest_act(app, rest, v),
        "pane" => routes::pane_act(app, rest, v),
        "chain" if v == "off" => app.set_chain_entry("", ""),
        "chain" => app.open_entry_picker(),
        "sort" => app.set("sort", json!(v), false),
        "server" => server(app, rest, v),
        "sub" => sub(app, rest, v),
        "dlg" => dialogs::act(app, rest, v),
        _ => {}
    }
}

fn window(app: &mut App, what: &str, v: &str) {
    match what {
        "split" => {
            app.ui.split = v == "1";
            if app.ui.split && app.nav == "routes" {
                routes::settle(app);
            }
            app.mark(NAV);
        }
        "compact" => {
            app.ui.compact = v == "1";
            app.mark(NAV);
        }
        "notice" => app.say(""),
        "paste" => paste(app),
        "back" => {
            if app.entry_pick {
                go(app, "home");
            } else if app.adding {
                app.set_adding(false);
            } else if app.nav == "routes" && routes::back(app) {
                app.mark(NAV);
            } else if app.nav == "settings" && !app.settings_page.is_empty() {
                section(app, "");
            } else if app.nav != "home" {
                go(app, if app.ui.compact && matches!(app.nav.as_str(), "routes" | "log") { "settings" } else { "home" });
            }
        }
        _ => {}
    }
}

fn paste(app: &mut App) {
    if app.dialogs.is_open() {
        return;
    }
    let clip = app.ui.clipboard();
    if clip.is_empty() {
        return;
    }
    if crate::rules::is_link(&clip) {
        app.show_link(Link::Route(clip));
    } else if local::deep_link(&clip).is_some() {
        app.open_link(&clip);
    } else if local::is_servers(&clip) {
        let names = local::preview(&clip);
        if !names.is_empty() {
            app.show_link(Link::Servers { text: clip, names });
        }
    } else if !clip.contains('\n') && crate::backup::valid_link(&clip) {
        app.open_link(&format!("rynet://add?url={}", percent_encode(&clip)));
    }
}

fn go(app: &mut App, to: &str) {
    if to == "speed" {
        let profile = app.profile();
        if profile.is_empty() {
            app.say(t("Сервер не выбран", "No server selected"));
        } else {
            app.open_speed(&profile);
        }
        return;
    }
    let compact_back = app.nav == to && to == "settings";
    app.set_nav(to);
    match to {
        "routes" => routes::settle(app),
        "settings" if compact_back => section(app, ""),
        "settings" => {
            let page = app.settings_page.clone();
            pages::opened(app, &page);
        }
        _ => {}
    }
}

fn home(app: &mut App, what: &str, v: &str) {
    match what {
        "toggle" => app.toggle(),
        "retry" => app.connect(),
        "off" => app.disconnect(),
        "card" if app.settings.auto_select => dialogs::why(app),
        "card" if app.ui.split => {
            let now = app.profile();
            dialogs::details(app, &now);
        }
        "card" => go(app, "servers"),
        "entry" => app.open_entry_picker(),
        "alert" => {
            app.ui.alert_hidden = app.expiry_alert();
            app.mark(SUBS);
        }
        "mode" => {
            let mode = if v == "1" { "proxy" } else { "tun" };
            if app.settings.conn_mode != mode {
                app.set("connMode", json!(mode), true);
            }
        }
        _ => {}
    }
}

fn load_every(app: &mut App) {
    app.ui.every.clear();
    let ids: Vec<String> = app.subs.iter().map(|s| s.id.clone()).collect();
    app.ui.every_waits = ids.len();
    for id in ids {
        app.servers_of(&id.clone(), move |app, all| {
            app.ui.every_waits = app.ui.every_waits.saturating_sub(1);
            app.ui.every.insert(id, all.into_iter().filter(Server::usable).collect());
            app.mark(SERVERS);
        });
    }
}

fn servers(app: &mut App, what: &str, v: &str) {
    match what {
        "pick" => pick(app, v),
        "cols" => {
            let cols = v.parse().unwrap_or(1);
            if app.ui.cols != cols {
                app.ui.cols = cols;
                app.mark(SERVERS);
            }
        }
        "sort" => {
            let key = ["default", "ping", "name"][v.parse::<usize>().unwrap_or(0).min(2)];
            app.set("sort", json!(key), false);
            app.mark(SERVERS);
        }
        "refresh" => app.refresh_all(),
        "query" => {
            app.ui.query = v.into();
            app.mark(SERVERS);
        }
        "all" => {
            app.ui.all = !app.ui.all;
            if app.ui.all {
                load_every(app);
            }
            app.mark(SERVERS);
        }
        "sub" => {
            app.ui.all = false;
            if app.entry_pick {
                app.show_entry_sub(v)
            } else {
                app.select_sub(v)
            }
            app.mark(SERVERS);
        }
        "flip" => flip(app, v.parse().unwrap_or(1)),
        "add" => dialogs::add(app),
        "ping" if app.pinging => app.stop_ping(),
        "ping" if app.ui.all => {
            let id = app.current_id();
            if let Some(names) = app.ui.every.get(&id).map(|l| l.iter().map(|s| s.remarks.clone()).collect::<Vec<_>>()) {
                app.ping_some(&names, &id);
            }
        }
        "ping" if app.ui.query.trim().is_empty() => app.ping(&[]),
        "ping" => {
            let names: Vec<String> = list::shown(app, &app.ui.query).into_iter().filter(Server::usable).map(|s| s.remarks).collect();
            if !names.is_empty() {
                app.ping(&names);
            }
        }
        _ => {}
    }
}

fn flip(app: &mut App, by: i64) {
    if app.entry_pick {
        return;
    }
    let n = app.subs.len() as i64 + 1;
    let now = if app.ui.all { 0 } else { app.subs.iter().position(|s| app.is_current(&s.id)).map_or(0, |i| i as i64 + 1) };
    let to = now + by;
    if to == 0 {
        servers(app, "all", "");
    } else if (1..n).contains(&to) {
        let id = app.subs[to as usize - 1].id.clone();
        servers(app, "sub", &id);
    }
}

fn pick(app: &mut App, id: &str) {
    if app.entry_pick {
        app.pick_entry(id);
    } else if id == "auto" {
        if app.settings.auto_select {
            dialogs::why(app);
        } else {
            app.set("autoSelect", json!(true), false);
        }
    } else if let Some((sub, remarks)) = id.split_once(SEP) {
        app.auto_choose(sub, remarks);
    } else {
        app.select_server(id);
    }
}

fn intro(app: &mut App, what: &str, v: &str) {
    match what {
        "settings" => {
            app.set_adding(false);
            go(app, "settings");
        }
        "server" => dialogs::add_server(app),
        "add" => app.add(v),
        "back" => app.set_adding(false),
        "hwid" => app.retry_with_hwid(),
        _ => {}
    }
}

fn log(app: &mut App, what: &str, v: &str) {
    match what {
        "pause" => app.log.paused = !app.log.paused,
        "verbose" => app.set_debug_log(!app.settings.debug_log),
        "copy" => {
            let text = app.log.text();
            app.copy_said(&text);
        }
        "save" => {
            let (y, m, d, h, min, _) = local_time(now_s());
            let ask = filepick::Ask {
                save: true,
                name: format!("rynet-diag-{y:04}-{m:02}-{d:02}-{h:02}{min:02}.zip"),
                title: t("Сохранить журнал", "Save log"),
                ext: "zip",
            };
            filepick::pick(ask, |app, file| app.export_diag(&file));
        }
        "folder" => platform::open(&store::dir().to_string_lossy()),
        "clear" => {
            let ask = dialogs::Confirm::new(
                t("Очистить журнал?", "Clear the log?"),
                t("Записи удалятся с диска", "The entries are removed from the disk"),
                t("Очистить", "Clear"),
                |app| {
                    app.log.clear();
                    app.mark(LOG);
                },
            );
            dialogs::confirm(app, ask.bad());
        }
        "level" => {
            app.log.level = v.into();
            app.log.refilter();
        }
        "query" => {
            app.log.query = v.into();
            app.log.refilter();
        }
        _ => {}
    }
    app.mark(LOG);
}

fn own(app: &App, id: &str) -> (String, String) {
    match id.split_once(SEP) {
        Some((sub, remarks)) => (sub.into(), remarks.into()),
        None => (if app.entry_pick { app.entry_sub.clone() } else { app.current_id() }, id.into()),
    }
}

fn server(app: &mut App, id: &str, v: &str) {
    let (sub, remarks) = own(app, id);
    match v {
        "on" => app.connect_to(&remarks),
        "off" => app.disconnect(),
        "ping" => app.ping_some(&[remarks], &sub),
        "speed" => app.open_speed(&remarks),
        "services" => dialogs::services(app, &remarks),
        "entry" => {
            if app.is_entry(&sub, &remarks) {
                app.set_chain_entry("", "")
            } else {
                app.set_chain_entry(&remarks, &sub)
            }
        }
        "pin" => {
            let on = !app.settings.pinned(Some(&sub)).contains(&remarks);
            let mut next = app.settings.clone();
            next.pin(&sub, &remarks, on);
            app.change_settings(next);
            app.mark(SERVERS);
        }
        "dns" => dialogs::server_dns(app, &remarks),
        "details" => dialogs::details(app, &remarks),
        "copy" | "qr" => {
            let list = if app.is_current(&sub) { &app.servers } else { app.ui.every.get(&sub).unwrap_or(&app.servers) };
            let Some((name, link)) = by_remarks(list, &remarks).map(|s| (s.name.clone(), s.link.clone())) else { return };
            if v == "qr" { dialogs::show_qr(app, name, link) } else { app.copy_said(&link) }
        }
        "rename" => {
            dialogs::prompt(app, dialogs::FieldAsk::new(t("Название", "Name"), &format!("serverName:{remarks}")));
        }
        "delete" => {
            let name = by_remarks(&app.servers, &remarks).map(|s| s.name.clone()).unwrap_or_else(|| remarks.clone());
            let ask = dialogs::Confirm::new(
                t("Удалить сервер?", "Delete the server?"),
                name,
                t("Удалить", "Delete"),
                move |app| app.remove_local(&remarks),
            );
            dialogs::confirm(app, ask.bad());
        }
        _ => {}
    }
}

fn server_menu(app: &App, id: &str) -> Vec<O> {
    let (sub, remarks) = own(app, id);
    let here = app.is_current(&sub);
    let picking = app.entry_pick;
    let list = if picking {
        &app.entry_servers
    } else if here {
        &app.servers
    } else {
        app.ui.every.get(&sub).unwrap_or(&app.entry_servers)
    };
    let Some(s) = by_remarks(list, &remarks) else { return Vec::new() };
    let fine = s.usable();
    let local = sub == local::ID && here && !picking;
    let mut out = Vec::new();
    if !s.supported && !s.reason.is_empty() {
        out.extend([info("", s.reason.clone()), line()]);
    }
    if fine && here {
        let live = app.phase == Phase::On && app.connected_server.sub == sub && app.connected_server.remarks == remarks;
        out.push(if live {
            item("off", "power_settings_new", t("Отключиться", "Disconnect"))
        } else {
            item("on", "power_settings_new", t("Подключиться", "Connect"))
        });
    }
    if fine {
        out.push(item("ping", "bolt", t("Проверить пинг", "Check ping")).off(app.pinging));
    }
    if fine && here && !picking {
        out.push(item("speed", "speed", t("Скорость", "Speed")));
        out.push(item("services", "chat", t("Проверить сервисы", "Check services")));
    }
    let entry = app.is_entry(&sub, &remarks);
    if fine && (entry || !(here && app.settings.profile.as_deref() == Some(&remarks))) {
        out.push(item(
            "entry",
            "link",
            if entry {
                t("Убрать цепочку", "Remove chain")
            } else {
                t("Сделать входом цепочки", "Make chain entry")
            },
        ));
    }
    if fine && !picking {
        let pinned = app.settings.pinned(Some(&sub)).contains(&remarks);
        out.push(item("pin", "push_pin", if pinned { t("Открепить", "Unpin") } else { t("Закрепить", "Pin") }));
    }
    if fine && here && !picking {
        out.push(item("dns", "language", "DNS…"));
    }
    if !s.link.is_empty() {
        out.push(item("copy", "content_copy", t("Скопировать ссылку", "Copy link")));
        out.push(item("qr", "qr_code", t("QR-код", "QR code")));
    }
    if here && !picking {
        out.push(item("details", "info", t("Подробности", "Details")));
    }
    if local {
        out.push(line());
        out.push(item("rename", "edit", t("Переименовать", "Rename")));
        out.push(item("delete", "delete", t("Удалить", "Delete")).bad(true));
    }
    let error = app.pings_of(&sub).get(&remarks).map(|p| p.error.clone()).unwrap_or_default();
    if !error.is_empty() {
        out.push(line());
        out.push(info("", error));
    }
    out
}

fn sub(app: &mut App, id: &str, v: &str) {
    match v {
        "add" => dialogs::add_server(app),
        "dead" => app.remove_dead(),
        "refresh" => app.refresh(id),
        "left" | "right" => {
            if let Some(i) = app.subs.iter().position(|s| s.id == id) {
                let to = if v == "left" { i.checked_sub(1) } else { Some(i + 1) };
                if let Some(to) = to {
                    app.move_sub(id, to);
                }
            }
        }
        "edit" => dialogs::edit_sub(app, id),
        "copy" => app.copy_links(id),
        "qr" => dialogs::qr(app, id),
        "help" | "site" => {
            let link = app.sub(id).map(|s| if v == "help" { s.support_url.clone() } else { s.web_page.clone() }).unwrap_or_default();
            platform::open(&link.unwrap_or_default());
        }
        "delete" => {
            let Some(s) = app.sub(id) else { return };
            let (title, text) = if s.is_local() {
                (
                    t("Удалить свои серверы?", "Delete your servers?"),
                    t("Все добавленные вручную серверы будут удалены.", "All manually added servers will be deleted."),
                )
            } else {
                (
                    t("Удалить подписку?", "Delete subscription?"),
                    t("«%1» и её серверы будут удалены.", "\"%1\" and its servers will be deleted.").replace("%1", &s.name()),
                )
            };
            let id = id.to_string();
            dialogs::confirm(app, dialogs::Confirm::new(title, text, t("Удалить", "Delete"), move |app| app.remove(&id)).bad());
        }
        _ => {}
    }
}

fn sub_menu(app: &App, id: &str) -> Vec<O> {
    let Some(at) = app.subs.iter().position(|s| s.id == id) else { return Vec::new() };
    let s = &app.subs[at];
    let mut out = vec![info(s.name(), app.sub_facts(s))];
    if let Some(news) = s.announce.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
        out.push(info("", news));
    }
    out.push(line());
    if s.is_local() {
        out.push(item("add", "add", t("Добавить сервер", "Add server")));
        out.push(item("dead", "bolt", t("Убрать нерабочие", "Remove dead ones")));
    } else {
        out.push(
            item("refresh", "refresh", if app.busy() { t("Обновляю…", "Updating…") } else { t("Обновить", "Update") }).off(app.busy()),
        );
    }
    out.push(item("edit", "edit", t("Изменить", "Edit")));
    if at > 0 {
        out.push(item("left", "arrow_back", t("Сдвинуть левее", "Move left")));
    }
    if at + 1 < app.subs.len() {
        out.push(item("right", "arrow_forward", t("Сдвинуть правее", "Move right")));
    }
    out.push(item("copy", "content_copy", t("Скопировать конфиги", "Copy configs")));
    if !s.is_local() {
        out.push(item("qr", "qr_code", t("QR-код", "QR code")));
    }
    if s.support_url.as_ref().is_some_and(|x| !x.is_empty()) {
        out.push(item("help", "support_agent", t("Поддержка", "Support")));
    }
    if s.web_page.as_ref().is_some_and(|x| !x.is_empty()) {
        out.push(item("site", "language", t("Сайт", "Website")));
    }
    out.push(line());
    out.push(item("delete", "delete", t("Удалить", "Delete")).bad(true));
    out
}

pub fn ask(app: &mut App, id: &str, x: f32, y: f32) {
    let (scope, rest) = id.split_once(':').unwrap_or((id, ""));
    let items = match scope {
        "server" => server_menu(app, rest),
        "sub" => sub_menu(app, rest),
        "route" => routes::menu(app, rest),
        "rest" => routes::rest_menu(app, rest),
        "pane" => routes::flow_menu(app, rest.strip_prefix("flow:").unwrap_or_default()),
        "chain" => vec![
            item("entry", "dns", t("Выбрать другой сервер", "Choose another server")),
            item("off", "delete", t("Убрать цепочку", "Remove chain")).bad(true),
        ],
        "sort" => {
            let all = [
                ("default", t("Как в подписке", "As in subscription")),
                ("ping", t("По пингу", "By ping")),
                ("name", t("По названию", "By name")),
            ];
            all.into_iter().map(|(k, name)| opt(k, name).on(app.settings.sort == k)).collect()
        }
        "log" => vec![
            if app.log.paused {
                item("pause", "play_arrow", t("Продолжить", "Resume"))
            } else {
                item("pause", "pause", t("Пауза", "Pause"))
            },
            item("verbose", "bug_report", t("Подробный журнал", "Verbose log")).on(app.settings.debug_log),
            item("copy", "content_copy", t("Скопировать", "Copy")).off(app.log.shown.is_empty()),
            item("save", "download", t("Сохранить журнал", "Save log")),
            item("folder", "folder", t("Открыть папку", "Open folder")),
            item("clear", "delete", t("Очистить", "Clear")).bad(true),
        ],
        _ => Vec::new(),
    };
    let anchored = matches!(scope, "sort" | "log" | "rest" | "pane");
    let mut ui = std::mem::take(&mut app.ui);
    ui.menu(id, items, x, y, anchored);
    app.ui = ui;
}
