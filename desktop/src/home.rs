use crate::app::{App, Phase};
use crate::list::{C, ping_text};
use crate::model::by_remarks;
use crate::util::*;
use crate::view::{S, Ui};

pub struct Reason {
    pub title: String,
    pub hint: String,
    pub details: String,
}

pub fn intro(app: &App) -> bool {
    app.adding || (app.subs.is_empty() && !matches!(app.nav.as_str(), "settings" | "routes" | "log"))
}

fn sub_shown(app: &App) -> String {
    let live = app.phase == Phase::On && !app.connected_server.sub.is_empty();
    let id = if live { app.connected_server.sub.clone() } else { app.current_id() };
    app.sub_name(&id)
}

fn place(app: &App) -> String {
    let name = sub_shown(app);
    if name.chars().count() > 24 { left(&name, 23) + "…" } else { name }
}

pub fn reason(message: &str) -> Reason {
    let m = message.trim();
    let low = m.to_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|p| low.contains(&p.to_lowercase()));
    let update = || t("Обновите подписку или выберите другой сервер", "Update the subscription or choose another server");
    let other = || t("Выберите другой сервер", "Choose another server");
    let net = || t("Проверьте интернет или выберите другой сервер", "Check the internet or choose another server");
    let failed = || t("Не удалось подключиться", "Could not connect");
    let made = |title: String, hint: String| {
        let details = if m != title { m.to_string() } else { String::new() };
        Reason { title, hint, details }
    };
    if m.is_empty() {
        return made(failed(), net());
    }
    if has(&["Не выбран сервер", "No server selected"]) {
        let (title, hint) = (t("Сервер не выбран", "No server selected"), t("Выберите сервер в списке", "Choose a server in the list"));
        return Reason { title, hint, details: String::new() };
    }
    if (low.starts_with("порт ") && low.ends_with(" занят")) || (low.starts_with("port ") && low.ends_with(" is busy")) {
        return made(
            m.to_string(),
            t("Закройте другую программу или смените порт в настройках", "Close the other program or change the port in settings"),
        );
    }
    if has(&["ключ REALITY", "REALITY key"]) {
        return made(t("Сервер отклонил ключ", "The server rejected the key"), update());
    }
    if has(&["Неверный пароль", "неверный UUID", "Wrong password", "wrong UUID"]) {
        return made(t("Сервер не принял пароль", "The server rejected the password"), update());
    }
    if has(&["Сертификат", "certificate"]) {
        return made(t("Сертификат не прошёл проверку", "Certificate check failed"), update());
    }
    if has(&[
        "отказал в TLS",
        "не по TLS",
        "ошибкой HTTP",
        "HTTP/2",
        "не так, как ждали",
        "rejected TLS",
        "answer with TLS",
        "HTTP error",
        "Unexpected server reply",
    ]) {
        return made(t("Сервер не принял настройки", "The server rejected the settings"), update());
    }
    if has(&["Разрыв TLS", "блокировк", "TLS dropped", "blocking"]) {
        return made(
            t("Похоже на блокировку", "Looks like blocking"),
            t("Попробуйте другой сервер или протокол", "Try another server or protocol"),
        );
    }
    if has(&["Таймаут", "Timeout"]) {
        return made(t("Сервер не отвечает", "The server does not respond"), net());
    }
    if has(&["отклонил соединение", "refused the connection"]) {
        return made(t("Сервер не принимает соединения", "The server refuses connections"), other());
    }
    if has(&[
        "закрыл соединение",
        "оборвал поток",
        "Соединение прервано",
        "closed the connection",
        "dropped the stream",
        "Connection aborted",
    ]) {
        return made(t("Сервер оборвал соединение", "The server dropped the connection"), update());
    }
    if has(&["Нет сети", "Нет доступа к сети", "No network"]) {
        return made(t("Нет сети", "No network"), t("Проверьте подключение к интернету", "Check your internet connection"));
    }
    if has(&["недоступен", "unreachable", "not available"]) {
        return made(t("Нет связи с сервером", "Cannot reach the server"), net());
    }
    if has(&["(DNS)"]) {
        return made(
            t("Адрес сервера не найден", "Server address not found"),
            t("Проверьте интернет или обновите подписку", "Check the internet or update the subscription"),
        );
    }
    if has(&["Неправильная конфигурация", "Invalid configuration"]) {
        return made(t("Сервер настроен неверно", "The server is misconfigured"), update());
    }
    if has(&["Не поддерживается", "not supported"]) {
        return made(t("Сервер не поддерживается", "The server is not supported"), other());
    }
    if has(&["Ядро остановилось", "Core stopped"]) {
        return made(t("Подключение прервалось", "The connection was interrupted"), t("Попробуйте ещё раз", "Try again"));
    }
    let head = before(m, ": ");
    let head = head.strip_prefix("Ошибка").or_else(|| head.strip_prefix("Error")).unwrap_or(head).trim();
    let mut c = head.chars();
    let title = c.next().map_or_else(failed, |f| f.to_uppercase().chain(c).collect());
    made(title, net())
}

fn card(app: &App) -> C {
    let live = app.phase == Phase::On && !app.connected_server.remarks.is_empty();
    let (sub, remarks) =
        if live { (app.connected_server.sub.clone(), app.connected_server.remarks.clone()) } else { (app.current_id(), app.profile()) };
    let own = app.is_current(&sub);
    let found = if own { by_remarks(&app.servers, &remarks) } else { None };
    if remarks.is_empty() || (found.is_none() && !live) {
        return C { name: t("Выберите сервер", "Choose a server"), ..Default::default() };
    }
    let (name, flag, kind, about) = match found {
        Some(s) => (s.name.clone(), s.flag.clone(), s.kind.clone(), s.description.clone()),
        None => (app.connected_server.name.clone(), app.connected_server.flag.clone(), String::new(), String::new()),
    };
    let auto = app.settings.auto_select;
    let line = match app.settings.server_info.as_str() {
        _ if auto => [t("авто", "auto"), app.sub_name(&sub)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · "),
        "description" if !about.is_empty() => about,
        "none" => String::new(),
        _ => kind,
    };
    let (ping, tone) = ping_text(app.pings_of(&sub).get(&remarks));
    let waiting = own && app.waiting.contains(&remarks);
    C { id: remarks, name, line, flag, ping, tone, waiting, ..Default::default() }
}

fn chain(app: &App) -> C {
    match app.chain_name() {
        Some((flag, name)) => C { flag, name, line: t("через", "via"), ..Default::default() },
        None => C { line: t("Выберите вход цепочки", "Choose chain entry"), ..Default::default() },
    }
}

pub fn fill(app: &App, ui: &mut Ui, s: &S) {
    let status = app.status();
    s.set_status(status);
    s.set_blocked(app.blocked);
    s.set_down(status == 2 && app.server_down);
    let title = match status {
        2 if !app.server_down => t("Подключено", "Connected"),
        _ => app.status_title(),
    };
    s.set_title(title.into());
    if status == 3 {
        let r = reason(&app.failure);
        let closed = || t("VPN не подключён — трафик закрыт", "VPN not connected — traffic blocked");
        s.set_place(r.title.into());
        s.set_why(if app.blocked { closed() } else { r.hint }.into());
        s.set_details(r.details.into());
    } else {
        s.set_place(place(app).into());
    }
    if status == 1 {
        s.set_why(app.retry_text().into());
    }
    s.set_exit_ip(app.exit_ip.as_str().into());
    s.set_exit_known(!app.exit_flag.is_empty());
    s.set_exit_flag(ui.pic(&app.exit_flag));
    s.set_mode((app.settings.conn_mode == "proxy") as i32);
    let alert = app.expiry_alert();
    s.set_alert(if alert == ui.alert_hidden { String::new() } else { alert }.into());
    let set = &app.settings;
    s.set_card_used(set.chain || set.auto_select);
    s.set_card(ui.cell(&card(app)));
    s.set_chain(set.chain);
    s.set_chain_cell(ui.cell(&if set.chain { chain(app) } else { C::default() }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons() {
        set_ru(true);
        assert_eq!(reason("Таймаут подключения").title, "Сервер не отвечает");
        assert_eq!(reason("Ошибка чтения: код 5").title, "Чтения");
        assert_eq!(reason("").details, "");
        assert!(reason("Не выбран сервер").details.is_empty());
        assert!(reason("Порт 10808 занят").hint.contains("смените порт"));
    }
}
