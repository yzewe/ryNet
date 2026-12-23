use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;

use serde_json::{Value, json};

use crate::app::{App, NAV, Phase};
use crate::dialogs::{self, FieldAsk};
use crate::list::{SEP, ping_text};
use crate::looks::{self, ICONS, Look};
use crate::model::by_remarks;
use crate::rows::*;
use crate::rules::{self, GEOIP, Part, Piece, Route, Target, piece};
use crate::rulesops::{Source, mode_name};
use crate::util::*;
use crate::{fmt, platform, services};

const SHOWN: usize = 40;
const HITS_MAX: usize = 400;
const CHECK_MAX: usize = 500;
const CHECK_MS: u64 = 200;
const ADD: &str = "\u{1}add";
const MORE: &str = "\u{1}more";
const TEXT: &str = "\u{1}text";
const BROWSERS: [&str; 14] = [
    "chrome",
    "chromium",
    "firefox",
    "msedge",
    "brave",
    "opera",
    "vivaldi",
    "browser",
    "yandex_browser",
    "librewolf",
    "zen",
    "floorp",
    "waterfox",
    "thorium",
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum View {
    #[default]
    List,
    Route,
    Add,
    What,
    Except,
    Flows,
}

#[derive(Clone, Debug, PartialEq)]
struct Hit {
    app: String,
    host: String,
    action: String,
    servers: Vec<Target>,
    bytes: i64,
    count: i64,
    at: i64,
}

#[derive(Debug, PartialEq)]
struct Flow {
    look: Look,
    what: Vec<Piece>,
    via: String,
    action: String,
    servers: Vec<Target>,
    bytes: i64,
    count: i64,
}

#[derive(Clone, Debug, PartialEq)]
struct Spot {
    look: Look,
    what: Vec<Piece>,
    action: String,
    servers: Vec<Target>,
    by: String,
}

#[derive(Default)]
pub struct Pane {
    pub tab: String,
    pub view: View,
    pub key: i32,
    pub query: String,
    id: String,
    draft: Route,
    icons: bool,
    all: Vec<View>,
    procs: Vec<String>,
    sites: Vec<(String, i64)>,
    nets: Vec<(String, i64)>,
    warns: Vec<String>,
    run: u64,
    hits: Vec<Hit>,
    spot: Option<Spot>,
}

fn encode(what: &[Piece]) -> String {
    what.iter().map(|p| format!("{}{}", p.part as usize, p.value)).collect::<Vec<_>>().join("\u{2}")
}

fn decode(text: &str) -> Vec<Piece> {
    let one = |s: &str| Some(piece(*Part::ALL.get(s.get(..1)?.parse::<usize>().ok()?)?, &s[1..]));
    text.split('\u{2}').filter_map(one).collect()
}

fn target_id(t: &Target) -> String {
    format!("{}{SEP}{}", t.0, t.1)
}

fn target_of(id: &str) -> Target {
    let (sub, profile) = id.split_once(SEP).unwrap_or((id, ""));
    (sub.into(), profile.into())
}

fn whose(app: &App, target: &Target) -> String {
    if target.1.is_empty() { app.sub_name(&target.0) } else { looks::server(target).1 }
}

fn find(pic: &'static str, title: impl Into<String>, sub: impl Into<String>, what: &[Piece], chosen: &[Piece]) -> R {
    let mark = opt("", "").kind("plus").on(rules::holds(chosen, what));
    row("entry", format!("pane:put:{}", encode(what)), title).sub(sub).pic(pic).on(true).opts(vec![mark])
}

fn rank(name: &str, q: &str) -> Option<usize> {
    let name = name.to_lowercase();
    if name == q {
        return Some(0);
    }
    name.find(q).map(|at| if at == 0 { 1 } else { 2 })
}

fn nearest<T>(all: impl Iterator<Item = T>, q: &str, max: usize, name: impl Fn(&T) -> &str) -> Vec<T> {
    let mut found: Vec<(usize, T)> = all.filter_map(|x| Some((rank(name(&x), q)?, x))).collect();
    found.sort_by_key(|x| x.0);
    found.into_iter().take(max).map(|x| x.1).collect()
}

impl Pane {
    fn shown<'a>(&self, app: &'a App) -> Vec<&'a Route> {
        let here = |r: &&Route| self.tab.is_empty() || r.scope.is_empty() || r.scope.iter().any(|s| s.0 == self.tab);
        app.settings.routes.iter().filter(here).collect()
    }

    pub fn route<'a>(&'a self, app: &'a App) -> Option<&'a Route> {
        match self.view {
            View::Add => Some(&self.draft),
            View::Route | View::What | View::Except => app.settings.routes.iter().find(|r| r.id == self.id),
            _ => None,
        }
    }

    pub fn text(&self, app: &App) -> String {
        self.route(app).map(|r| r.text.clone()).unwrap_or_default()
    }

    pub fn tabs(&self, app: &App) -> Vec<O> {
        if app.subs.len() < 2 {
            return Vec::new();
        }
        let mut out = vec![opt("", t("Все", "All")).on(self.tab.is_empty())];
        out.extend(app.subs.iter().map(|s| opt(s.id.as_str(), s.name()).on(s.id == self.tab)));
        out
    }

    pub fn list(&self, app: &App, split: bool) -> Vec<R> {
        let all = self.shown(app);
        let open = split && matches!(self.view, View::Route | View::What | View::Except);
        let title = if self.tab.is_empty() {
            t("Всё остальное", "Everything else")
        } else {
            t("«%1»: всё остальное", "%1: everything else").replace("%1", &app.sub_name(&self.tab))
        };
        let own = self.tab.is_empty() || app.settings.routing_for.contains_key(&self.tab);
        let now = if own { mode_name(app.settings.mode(&self.tab)) } else { same_for_all() };
        let pic = looks::mode_pic(app.settings.mode(&self.tab));
        let mut out = vec![row("rest", format!("rest:{}", self.tab), title).value(now).pic(pic), row("gap", "g", "")];
        let routes = all
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let (flag, mut sub) = looks::way(r);
                if !r.enabled {
                    sub = t("Выключен", "Off");
                } else if let Some(first) = r.scope.first().filter(|_| self.tab.is_empty()) {
                    sub = format!("{sub} · {}", whose(app, first));
                    if r.scope.len() > 1 {
                        sub += &format!(" +{}", r.scope.len() - 1);
                    }
                }
                let (pics, more) = looks::stack(&looks::parts(r));
                row("route", format!("route:{}", r.id), looks::name(r))
                    .sub(sub)
                    .pic(looks::pic(r))
                    .flag(if r.enabled { flag } else { String::new() })
                    .tone(if r.action == "block" && r.enabled { BAD } else { 0 })
                    .on(open && r.id == self.id)
                    .off(!r.enabled)
                    .value(more)
                    .sorted(i, all.len())
                    .opts(pics)
            });
        out.extend(routes);
        if all.is_empty() {
            let title = t("Своих маршрутов пока нет", "No routes yet");
            let sub = t("Выберите сайт или приложение и куда его отправить", "Pick a site or an app and choose where to send it");
            out.push(row("empty", "none", title).sub(sub).icon("conversion_path"));
        }
        out
    }

    pub fn title(&self) -> String {
        match self.view {
            View::List => String::new(),
            View::Route => t("Маршрут", "Route"),
            View::Add => t("Новый маршрут", "New route"),
            View::What => t("Что отправить", "What to send"),
            View::Except => t("Что не трогать", "What to leave out"),
            View::Flows => t("Куда идёт трафик", "Where traffic goes"),
        }
    }

    pub fn hint(&self) -> String {
        match self.view {
            View::List | View::Route => String::new(),
            View::Flows => t("Проверить сайт или приложение", "Check a site or an app"),
            _ => t("Сайт, приложение, сеть или порт", "Site, app, network or port"),
        }
    }

    pub fn tools(&self, app: &App) -> Vec<O> {
        let Some(r) = self.route(app).filter(|_| self.view == View::Route) else { return Vec::new() };
        let mut out =
            vec![opt("toggle", if r.enabled { t("Выключить", "Turn off") } else { t("Включить", "Turn on") }).kind("switch").on(r.enabled)];
        if !r.empty() {
            out.push(item("share", "share", t("Поделиться", "Share")));
        }
        out.push(item("delete", "delete", t("Удалить", "Delete")));
        out
    }

    pub fn bar(&self) -> Vec<R> {
        let r = &self.draft;
        if self.view != View::Add || r.empty() {
            return Vec::new();
        }
        let (pics, more) = looks::stack(&looks::parts(r));
        let (flag, text) = looks::way(r);
        vec![row("bar", "pane:bar", text).flag(flag).bad(r.action == "block").value(more).opts(pics)]
    }

    pub fn rows(&self, app: &App) -> Vec<R> {
        match self.view {
            View::List => Vec::new(),
            View::Route => self.route(app).map(|r| self.route_rows(app, r)).unwrap_or_default(),
            View::Flows => self.flow_rows(app),
            _ => {
                let mut out = self.find_rows(app);
                out.push(row("gap", "end", "").on(!self.bar().is_empty()));
                out
            }
        }
    }

    fn section(&self, view: View, key: &str, r: &Route) -> R {
        let what = if view == View::What { &r.what } else { &r.except };
        let all = looks::all(what);
        let take = if self.all.contains(&view) { all.len() } else { SHOWN };
        let chip = |(l, p): &(Look, Vec<Piece>)| opt(encode(p), l.text.as_str()).pic(l.pic).kind("x");
        let mut out: Vec<O> = all.iter().take(take).map(chip).collect();
        if all.len() > take {
            out.push(opt(MORE, t("Ещё %1", "%1 more").replace("%1", &(all.len() - take).to_string())).on(true));
        }
        if view == View::What && rules::rows(&r.text).next().is_some() {
            out.push(item(TEXT, "data_object", looks::own_text(&r.text)).kind("x"));
        }
        out.push(item(ADD, "add", t("Добавить", "Add")).kind("add"));
        chips(key, out).at(1)
    }

    fn route_rows(&self, app: &App, r: &Route) -> Vec<R> {
        let auto = looks::name(&Route { name: String::new(), ..r.clone() });
        let tile = opt("pane:icons", t("Значок", "Icon")).pic(looks::pic(r)).on(self.icons);
        let mut out = vec![row("name", format!("pane:name:{}", r.id), "").sub(auto).value(r.name.clone()).opts(vec![tile])];
        if self.icons {
            let now = r.icon.rem_euclid(ICONS.len() as i64) as usize;
            out.push(
                row("swatches", "pane:icon", "")
                    .opts(ICONS.iter().enumerate().map(|(i, n)| item(&i.to_string(), n, "").on(i == now)).collect()),
            );
        }
        out.push(row("head", "what", t("Что", "What")));
        out.push(self.section(View::What, "pane:what", r));
        out.extend(self.warns.iter().map(|w| row("text", w.as_str(), w.as_str()).tone(WARN)));
        out.push(row("head", "except", t("Кроме", "Except")));
        out.push(self.section(View::Except, "pane:except", r));
        out.push(row("head", "scope", t("Где работает", "Where it works")));
        out.push(chips("pane:scope", scope_chips(app, r)).at(1));
        if !r.own_way() {
            out.push(row("head", "where", t("Куда", "Where")));
            self.where_rows(app, r, &mut out);
        }
        out
    }

    fn where_rows(&self, app: &App, r: &Route, out: &mut Vec<R>) {
        if r.action != "server" {
            let now = row("dest", "pane:dest", looks::action_name(&r.action)).pic(looks::action_pic(&r.action));
            return out.push(now.on(r.action == "proxy").bad(r.action == "block"));
        }
        for (i, s) in r.servers.iter().enumerate() {
            let (flag, name) = looks::server(s);
            let here = app.is_current(&s.0) && !app.servers.is_empty();
            let gone = app.sub(&s.0).is_none() || here && !s.1.is_empty() && by_remarks(&app.servers, &s.1).is_none();
            let (ping, tone) = if s.1.is_empty() { (String::new(), 0) } else { ping_text(app.pings_of(&s.0).get(&s.1)) };
            let sub = if gone {
                t("Этого сервера больше нет в подписке", "This server is no longer in the subscription")
            } else if s.1.is_empty() || app.subs.len() > 1 {
                app.sub_name(&s.0)
            } else {
                String::new()
            };
            let icon = if s.1.is_empty() { "auto_awesome" } else { "" };
            let one =
                row("server", format!("pane:srv:{}", target_id(s)), name).sub(sub).flag(flag).icon(icon).value(ping).tone(tone).bad(gone);
            out.push(one.sorted(i, r.servers.len()).opts(vec![item("x", "close", t("Убрать", "Remove"))]));
        }
        out.push(chips("pane:dest", vec![item("", "edit", t("Изменить", "Change")).kind("add")]).at(2));
        if r.servers.len() > 1 {
            let order = t("Если первый не отвечает, подключится следующий", "If the first one doesn't respond, the next one takes over");
            out.push(row("text", "order", order));
        }
    }

    fn chosen<'a>(&'a self, app: &'a App) -> &'a [Piece] {
        self.route(app).map_or(&[], |r| if self.view == View::Except { &r.except } else { &r.what })
    }

    fn find_rows(&self, app: &App) -> Vec<R> {
        let (q, chosen) = (self.query.trim().to_lowercase(), self.chosen(app));
        if q.is_empty() {
            return self.offers(chosen);
        }
        let mut out = Vec::new();
        let mut section = |title: String, rows: Vec<R>| {
            if !rows.is_empty() {
                let first = out.is_empty();
                out.push(row("head", title.clone(), title).on(first));
                out.extend(rows);
            }
        };
        let words = rules::split(&q);
        let list: Vec<Piece> = words.iter().filter_map(|w| rules::guess(w)).collect();
        if words.len() > 1 && list.len() == words.len() {
            let list = rules::tidy(list);
            let names = looks::all(&list).into_iter().map(|x| x.0.text).collect::<Vec<_>>().join(", ");
            section(t("Список", "List"), vec![find(crate::icons::icon("list"), t("Всё из списка", "Whole list"), names, &list, chosen)]);
        }
        let of = |r: &services::Ready| r.key;
        let mut known = nearest(services::READY.iter(), &q, 6, |r| r.title);
        known.extend(services::READY.iter().filter(|r| of(r).contains(&q) && rank(r.title, &q).is_none()));
        section(t("Сервисы", "Services"), known.into_iter().map(|r| find(r.key, r.title, "", &r.pieces(), chosen)).collect());
        let guess = rules::guess(&q);
        let site = guess.as_ref().filter(|p| p.part == Part::Site).cloned();
        let site = site.or_else(|| rules::domain(&q).filter(|_| q.starts_with('.')).map(|d| piece(Part::Site, d)));
        let mut apps: Vec<String> = nearest(self.procs.iter(), &q, 8, |p| p.as_str()).into_iter().cloned().collect();
        let typed = self.query.trim();
        if guess.is_none()
            && site.is_none()
            && rules::valid_process(typed)
            && !apps.iter().any(|a| looks::app(a).text.eq_ignore_ascii_case(typed))
        {
            apps.push(if platform::WINDOWS && !typed.contains('.') { format!("{typed}.exe") } else { typed.into() });
        }
        let app_row = |a: &String| {
            let l = looks::app(a);
            find(l.pic, l.text, "", &[piece(Part::App, a.as_str())], chosen)
        };
        let mut sites = Vec::new();
        if let Some(p) = &site {
            let l = looks::of(p);
            sites.push(find(l.pic, l.text, t("Вместе с поддоменами", "Including subdomains"), std::slice::from_ref(p), chosen));
        }
        if let Some(w) = rules::word(&q).filter(|_| guess.as_ref().is_none_or(|p| p.part == Part::Site)) {
            let title = t("Адреса со словом «%1»", "Addresses containing “%1”").replace("%1", &w);
            sites.push(find(crate::icons::icon("search"), title, "", &[piece(Part::Word, w)], chosen));
        }
        section(t("Приложения", "Apps"), apps.iter().map(app_row).collect());
        section(t("Сайты", "Sites"), sites);
        let port = guess.as_ref().filter(|p| p.part == Part::Port).map(|p| p.value.clone());
        let ports =
            port.map_or(Vec::new(), |p| if p.contains(':') { vec![p] } else { vec![p.clone(), format!("tcp:{p}"), format!("udp:{p}")] });
        let plain = |p: Piece| {
            let l = looks::of(&p);
            find(l.pic, l.text, "", &[p], chosen)
        };
        section(t("Порты", "Ports"), ports.into_iter().map(|p| plain(piece(Part::Port, p))).collect());
        let mut nets: Vec<Piece> = guess.iter().filter(|p| p.part == Part::Net).cloned().collect();
        let bare = q.strip_prefix(GEOIP).unwrap_or(&q);
        if bare.len() > 1 {
            let more = nearest(self.nets.iter(), bare, 10, |x| x.0.as_str());
            nets.extend(more.into_iter().map(|x| piece(Part::Net, format!("{GEOIP}{}", x.0))).filter(|p| guess.as_ref() != Some(p)));
        }
        section(t("Сети", "Networks"), nets.into_iter().map(plain).collect());
        let bare = q.strip_prefix("geosite:").unwrap_or(&q);
        if bare.len() > 1 {
            let mut all = nearest(self.sites.iter().map(|x| (x.0.clone(), x.1)), bare, 20, |x| x.0.as_str());
            if let Some(p) = guess.as_ref().filter(|p| p.part == Part::Category && all.iter().all(|x| x.0 != p.value)) {
                all.insert(0, (p.value.clone(), 0));
            }
            let own = |(name, n): (String, i64)| {
                let p = piece(Part::Category, name.as_str());
                if services::with(&p).is_some() {
                    return None;
                }
                let (l, count) = (looks::of(&p), if n > 0 { entries(n as usize) } else { String::new() });
                let sub = if l.text == name {
                    count
                } else {
                    [name, count].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")
                };
                Some(find(l.pic, l.text, sub, &[p], chosen))
            };
            section(t("Категории", "Categories"), all.into_iter().filter_map(own).collect());
        }
        if out.is_empty() {
            let sub = t(
                "Введите адрес сайта, название приложения, сеть вроде 10.0.0.0/8 или порт",
                "Enter a site address, an app name, a network like 10.0.0.0/8 or a port",
            );
            out.push(row("empty", "nothing", t("Ничего не нашлось", "Nothing found")).sub(sub).icon("search"));
        }
        out
    }

    fn offers(&self, chosen: &[Piece]) -> Vec<R> {
        let mut out = Vec::new();
        let text = nav("pane:own:text", t("Свой текст", "Text rules"), t("Правила в формате mihomo", "Rules in the mihomo format"))
            .icon("data_object");
        if self.view == View::Add {
            out.push(head(t("Своё", "Custom")).on(true));
            let link = t("Маршрут, которым с вами поделились", "A route someone shared with you");
            out.push(nav("pane:own:link", t("Ссылка или QR-код", "Link or QR code"), link).icon("link"));
            let files = t("Свои категории сайтов и сетей", "Your own site and network categories");
            out.push(nav("pane:own:geo", t("Geo-файлы", "Geo files"), files).icon("folder"));
            out.push(text);
        } else {
            let chip = |r: &services::Ready| opt(encode(&r.pieces()), r.title).pic(r.key).on(rules::holds(chosen, &r.pieces()));
            out.push(head(t("Сервисы", "Services")).on(true));
            out.push(chips("pane:put", services::READY.iter().map(chip).collect()));
            if self.view == View::What {
                out.push(row("gap", "g", ""));
                out.push(text);
            }
        }
        if !self.procs.is_empty() {
            out.push(row("head", "apps", t("Приложения", "Apps")));
            out.extend(self.procs.iter().map(|a| {
                let l = looks::app(a);
                find(l.pic, l.text, "", &[piece(Part::App, a.as_str())], chosen)
            }));
        }
        out
    }

    fn flow_rows(&self, app: &App) -> Vec<R> {
        let q = self.query.trim().to_lowercase();
        let mut out = Vec::new();
        if let Some(s) = self.spot.as_ref().filter(|_| !q.is_empty()) {
            let id = format!("pane:flow:{}\u{3}{}", encode(&s.what), s.action);
            out.push(
                row("flow", id, s.look.text.as_str())
                    .sub(s.by.as_str())
                    .pic(s.look.pic)
                    .flag(looks::dest(&s.action, &s.servers).0)
                    .opts(vec![looks::dest_tag(&s.action, &s.servers)]),
            );
        }
        if app.phase != Phase::On {
            if out.is_empty() {
                let sub = t("Сайты и приложения появятся здесь, когда VPN заработает", "Sites and apps show up here once the VPN is on");
                out.push(row("empty", "off", t("VPN не подключён", "VPN is not connected")).sub(sub).icon("power_settings_new"));
            }
            return out;
        }
        let from = out.len();
        for f in group(&self.hits)
            .into_iter()
            .filter(|f| q.is_empty() || f.look.text.to_lowercase().contains(&q) || f.via.to_lowercase().contains(&q))
        {
            let size = if f.bytes > 0 {
                fmt::bytes(f.bytes)
            } else {
                plural_en(f.count, "запрос", "запроса", "запросов", "request", "requests")
            };
            let sub = if f.via.is_empty() { size } else { format!("{}, {size}", f.via) };
            let id = format!("pane:flow:{}\u{3}{}", encode(&f.what), f.action);
            out.push(
                row("flow", id, f.look.text.as_str())
                    .sub(sub)
                    .pic(f.look.pic)
                    .flag(looks::dest(&f.action, &f.servers).0)
                    .opts(vec![looks::dest_tag(&f.action, &f.servers)]),
            );
        }
        if out.len() > from {
            out.insert(from, row("head", "now", t("Сейчас", "Now")).on(from == 0));
        } else if out.is_empty() && q.is_empty() {
            let sub = t("Откройте сайт или приложение, и оно появится здесь", "Open a site or an app and it will show up here");
            out.push(row("empty", "quiet", t("Пока ничего не открывалось", "Nothing opened yet")).sub(sub).icon("show_chart"));
        } else if out.is_empty() {
            let sub = t("Введите адрес сайта или название приложения", "Enter a site address or an app name");
            out.push(row("empty", "nothing", t("Ничего не нашлось", "Nothing found")).sub(sub).icon("search"));
        }
        out
    }
}

fn same_for_all() -> String {
    t("Как для всех подписок", "Same as for all subscriptions")
}

fn scope_chips(app: &App, r: &Route) -> Vec<O> {
    let ticked = |o: O, on: bool, off: &str| if on { o.icon("check").on(true) } else { o.icon(off).kind("add") };
    let mut out = vec![ticked(opt("", t("Везде", "Everywhere")), r.scope.is_empty(), "language")];
    if app.subs.len() > 1 {
        out.extend(app.subs.iter().map(|s| {
            let whole = target_id(&(s.id.clone(), String::new()));
            ticked(opt(whole.as_str(), s.name()), r.scope.iter().any(|x| target_id(x) == whole), "add")
        }));
    }
    out.extend(r.scope.iter().filter(|s| !s.1.is_empty()).map(|s| opt(target_id(s), whose(app, s)).kind("x").on(true)));
    out.push(item(ADD, "dns", t("Выбрать серверы", "Choose servers")).kind("add"));
    out
}

pub fn entries(n: usize) -> String {
    plural_en(n as i64, "запись", "записи", "записей", "entry", "entries")
}

pub fn open_category(app: &mut App, kind: &str, name: &str) {
    let key = before(name, "@").trim_start_matches('!').to_lowercase();
    let page = format!("{}/{kind}/{}.list", crate::endpoints::GEO_PAGES, name.to_lowercase());
    if app.settings.geo_sources.is_empty() {
        return platform::open(&page);
    }
    let name = name.to_string();
    app.geo_names(kind, move |app, list| match list.iter().find(|x| x.0 == key && x.1 > 0) {
        Some(x) => app.say(format!("{name} · {}", entries(x.1 as usize))),
        None => platform::open(&page),
    });
}

fn look_at(app: &mut App, view: View) {
    let p = &mut app.ui.pane;
    (p.view, p.query, p.spot, p.icons) = (view, String::new(), None, false);
    p.key += 1;
    if view == View::Flows {
        p.hits.clear();
    }
    if matches!(view, View::Add | View::What | View::Except) {
        p.procs = platform::processes();
        app.geo_names("geosite", |app, list| app.ui.pane.sites = list);
        app.geo_names("geoip", |app, list| app.ui.pane.nets = list);
    }
    app.mark(NAV);
}

fn open(app: &mut App, id: &str) {
    if app.ui.pane.id != id {
        app.ui.pane.warns.clear();
        app.ui.pane.all.clear();
    }
    app.ui.pane.id = id.into();
    look_at(app, View::Route);
    check(app);
}

pub fn start(app: &mut App) {
    app.ui.pane.draft = Route::default();
    look_at(app, View::Add);
}

pub fn settle(app: &mut App) {
    if !app.ui.pane.tab.is_empty() && app.sub(&app.ui.pane.tab).is_none() {
        app.ui.pane.tab.clear();
    }
    let p = &app.ui.pane;
    let lost = matches!(p.view, View::Route | View::What | View::Except) && p.route(app).is_none();
    if !lost && (p.view != View::List || !app.ui.split) {
        return;
    }
    match p.shown(app).first().map(|r| r.id.clone()).filter(|_| app.ui.split) {
        Some(id) => open(app, &id),
        None if app.ui.split => start(app),
        None => look_at(app, View::List),
    }
}

pub fn back(app: &mut App) -> bool {
    match app.ui.pane.view {
        View::What | View::Except => open(app, &app.ui.pane.id.clone()),
        View::List => return false,
        View::Route if app.ui.split => return false,
        _ => {
            let id = app.ui.pane.id.clone();
            look_at(app, View::List);
            if app.ui.split && app.settings.routes.iter().any(|r| r.id == id) {
                open(app, &id);
            } else {
                settle(app);
            }
        }
    }
    true
}

pub fn has_back(app: &App, pane: &Pane, split: bool) -> bool {
    !split || pane.view != View::Route && (pane.view != View::Add || !app.settings.routes.is_empty())
}

fn change(app: &mut App, f: impl FnOnce(&mut Route)) {
    if app.ui.pane.view == View::Add {
        f(&mut app.ui.pane.draft);
        return app.mark(NAV);
    }
    let id = app.ui.pane.id.clone();
    app.save_routes(|s| {
        if let Some(r) = s.routes.iter_mut().find(|r| r.id == id) {
            f(r);
        }
    });
    check(app);
}

pub fn set_text(app: &mut App, text: &str) {
    let text = text.trim().to_string();
    change(app, |r| r.text = text);
    if app.ui.pane.view == View::What {
        back(app);
    }
}

fn toggle(app: &mut App, what: &[Piece]) {
    if what.is_empty() {
        return;
    }
    let view = app.ui.pane.view;
    change(app, |r| {
        let list = if view == View::Except { &mut r.except } else { &mut r.what };
        *list = rules::toggled(std::mem::take(list), what);
    });
}

fn save_new(app: &mut App, mut r: Route) {
    r.id = rules::new_id();
    if r.icon == 0 && r.name.is_empty() {
        r.icon = if r.what.is_empty() { 17 } else { rules::icon(&r.what) };
    }
    if !app.ui.pane.tab.is_empty() && r.scope.is_empty() {
        r.scope.push((app.ui.pane.tab.clone(), String::new()));
    }
    let id = r.id.clone();
    app.save_routes(|s| rules::put(&mut s.routes, r));
    if app.ui.split { open(app, &id) } else { look_at(app, View::List) }
}

pub fn import(app: &mut App, r: Route) {
    app.set_nav("routes");
    save_new(app, r);
}

fn raw(app: &mut App) {
    let hint = "DOMAIN-SUFFIX,example.com,DIRECT\nGEOSITE,youtube,PROXY";
    let ask = FieldAsk::new(t("Свой текст", "Text rules"), "routeText");
    dialogs::prompt(app, FieldAsk { multi: true, empty: true, happ: true, hint: hint.into(), ..ask });
}

fn reorder(app: &mut App, id: &str, to: usize) {
    let shown: Vec<String> = app.ui.pane.shown(app).iter().filter(|r| r.id != id).map(|r| r.id.clone()).collect();
    let id = id.to_string();
    app.save_routes(|s| {
        let Some(from) = s.routes.iter().position(|r| r.id == id) else { return };
        let r = s.routes.remove(from);
        let at = |id: &String| s.routes.iter().position(|x| x.id == *id);
        let to = match shown.get(to) {
            Some(next) => at(next),
            None => shown.last().and_then(at).map(|i| i + 1),
        };
        s.routes.insert(to.unwrap_or(from).min(s.routes.len()), r);
    });
    check(app);
}

pub fn act(app: &mut App, id: &str, v: &str) {
    if let Some(to) = v.strip_prefix("drop:") {
        return reorder(app, id, to.parse().unwrap_or(0));
    }
    let Some(r) = app.settings.routes.iter().find(|r| r.id == id).cloned() else { return };
    match v {
        "" => open(app, id),
        "toggle" => {
            let id = id.to_string();
            app.save_routes(|s| s.routes.iter_mut().filter(|r| r.id == id).for_each(|r| r.enabled = !r.enabled));
            check(app);
        }
        "copy" => app.save_routes(|s| {
            let at = s.routes.iter().position(|x| x.id == r.id).map_or(0, |i| i + 1);
            s.routes.insert(at, Route { id: rules::new_id(), ..r });
        }),
        "share" => dialogs::share(app, r),
        "delete" => {
            let ask = dialogs::Confirm::new(
                t("Удалить маршрут?", "Delete route?"),
                looks::name(&r),
                t("Удалить", "Delete"),
                move |app| {
                    app.save_routes(|s| s.routes.retain(|x| x.id != r.id));
                    settle(app);
                },
            );
            dialogs::confirm(app, ask.bad());
        }
        _ => {}
    }
}

pub fn menu(app: &App, id: &str) -> Vec<O> {
    let Some(r) = app.settings.routes.iter().find(|r| r.id == id) else { return Vec::new() };
    let mut out = vec![
        if r.enabled {
            item("toggle", "visibility_off", t("Выключить", "Turn off"))
        } else {
            item("toggle", "visibility", t("Включить", "Turn on"))
        },
        item("copy", "content_copy", t("Создать копию", "Duplicate")),
    ];
    if !r.empty() {
        out.push(item("share", "share", t("Поделиться", "Share")));
    }
    out.extend([line(), item("delete", "delete", t("Удалить", "Delete")).bad(true)]);
    out
}

pub fn rest_act(app: &mut App, tab: &str, v: &str) {
    match v {
        "inside" => dialogs::mode_rules(app, tab),
        "same" => app.set_rest(tab, ""),
        mode => app.set_rest(tab, mode),
    }
}

pub fn rest_menu(app: &App, tab: &str) -> Vec<O> {
    let own = tab.is_empty() || app.settings.routing_for.contains_key(tab);
    let now = app.settings.mode(tab);
    let mut out = Vec::new();
    if !tab.is_empty() {
        out.push(opt("same", same_for_all()).sub(mode_name(&app.settings.routing)).on(!own));
    }
    out.extend(rules::MODES.iter().map(|m| opt(*m, mode_name(m)).sub(app.mode_note(m, tab)).on(own && *m == now)));
    if matches!(now, "smart" | "subscription") {
        out.extend([line(), item("inside", "info", t("Что внутри", "See what's inside"))]);
    }
    out
}

pub fn go(app: &mut App, what: &str, v: &str) {
    match what {
        "add" => start(app),
        "flows" => look_at(app, View::Flows),
        "tab" => {
            app.ui.pane.tab = v.into();
            app.mark(NAV);
            settle(app);
        }
        _ => {}
    }
}

pub fn pane_act(app: &mut App, id: &str, v: &str) {
    let (verb, rest) = id.split_once(':').unwrap_or((id, ""));
    match verb {
        "back" => {
            back(app);
        }
        "do" => act(app, &app.ui.pane.id.clone(), v),
        "query" => {
            app.ui.pane.query = v.into();
            app.mark(NAV);
            if app.ui.pane.view == View::Flows {
                app.ui.pane_wait.once(CHECK_MS, verify);
            }
        }
        "name" => {
            let (name, id) = (left(v.trim(), 40), rest.to_string());
            let mut next = app.settings.clone();
            next.routes.iter_mut().filter(|r| r.id == id).for_each(|r| r.name = name.clone());
            app.change_settings(next);
            app.mark(NAV);
        }
        "icons" => {
            app.ui.pane.icons = !app.ui.pane.icons;
            app.mark(NAV);
        }
        "icon" => change(app, |r| r.icon = v.parse().unwrap_or(0)),
        "what" | "except" => chip_act(app, if verb == "what" { View::What } else { View::Except }, v),
        "scope" => scope_act(app, v),
        "dest" => pick_dest(app),
        "srv" => {
            let target = target_of(rest);
            change(app, |r| {
                let Some(from) = r.servers.iter().position(|s| *s == target) else { return };
                let one = r.servers.remove(from);
                if let Some(to) = v.strip_prefix("drop:").and_then(|n| n.parse::<usize>().ok()) {
                    r.servers.insert(to.min(r.servers.len()), one);
                } else if r.servers.is_empty() {
                    r.action = "proxy".into();
                }
            });
        }
        "put" => toggle(app, &decode(if rest.is_empty() { v } else { rest })),
        "own" => match rest {
            "link" => dialogs::import_route(app, ""),
            "geo" => dialogs::geo(app),
            _ => raw(app),
        },
        "bar" if v == "dest" => pick_dest(app),
        "bar" => {
            let r = std::mem::take(&mut app.ui.pane.draft);
            save_new(app, r);
        }
        "flow" => flow_act(app, rest, v),
        _ => {}
    }
}

fn pick_dest(app: &mut App) {
    let Some(r) = app.ui.pane.route(app) else { return };
    let (action, servers) = (r.action.clone(), r.servers.clone());
    dialogs::whither(app, &action, servers, |app, action, servers| change(app, |r| (r.action, r.servers) = (action, servers)));
}

fn chip_act(app: &mut App, view: View, v: &str) {
    if v == ADD {
        look_at(app, view);
    } else if v == MORE {
        app.ui.pane.all.push(view);
        app.mark(NAV);
    } else if v == TEXT {
        raw(app);
    } else if v.strip_prefix("x:") == Some(TEXT) {
        change(app, |r| r.text.clear());
    } else if let Some(gone) = v.strip_prefix("x:") {
        let gone = decode(gone);
        change(app, |r| {
            let list = if view == View::Except { &mut r.except } else { &mut r.what };
            *list = rules::without(std::mem::take(list), &gone);
        });
    } else if let Some(p) = decode(v).first() {
        match p.part {
            Part::Category => open_category(app, "geosite", &p.value),
            Part::Net if p.value.starts_with(GEOIP) => open_category(app, "geoip", &p.value[GEOIP.len()..]),
            _ => {}
        }
    }
}

fn scope_act(app: &mut App, v: &str) {
    if v == ADD {
        let Some(r) = app.ui.pane.route(app) else { return };
        let (whole, some): (Vec<Target>, Vec<Target>) = r.scope.iter().cloned().partition(|s| s.1.is_empty());
        return dialogs::works_for(app, some, move |app, picked| {
            let left = whole.into_iter().filter(|w| picked.iter().all(|p| p.0 != w.0));
            let scope: Vec<Target> = left.chain(picked.iter().cloned()).collect();
            change(app, |r| r.scope = scope);
        });
    }
    if v.is_empty() {
        return change(app, |r| r.scope.clear());
    }
    let target = target_of(v.strip_prefix("x:").unwrap_or(v));
    if !target.1.is_empty() && !v.starts_with("x:") {
        return;
    }
    change(app, |r| {
        if r.scope.contains(&target) {
            r.scope.retain(|s| *s != target);
        } else {
            r.scope.retain(|s| s.0 != target.0);
            r.scope.push(target);
        }
    });
}

fn meet(a: &Route, b: &Route) -> bool {
    let same = |x: &Target, y: &Target| x.0 == y.0 && (x.1.is_empty() || y.1.is_empty() || x.1 == y.1);
    a.scope.is_empty() || b.scope.is_empty() || a.scope.iter().any(|x| b.scope.iter().any(|y| same(x, y)))
}

fn check(app: &mut App) {
    app.ui.pane.run += 1;
    let run = app.ui.pane.run;
    let all = &app.settings.routes;
    let Some(at) = all.iter().position(|r| r.id == app.ui.pane.id && r.enabled) else {
        app.ui.pane.warns.clear();
        return;
    };
    let r = &all[at];
    let first = |x: &&Route| x.enabled && (&x.action, &x.servers) != (&r.action, &r.servers) && meet(x, r);
    let sources = Rc::new(app.sources(&all[..at].iter().filter(first).collect::<Vec<_>>()));
    let what: Vec<Piece> = r.what.iter().take(CHECK_MAX).cloned().collect();
    if sources.is_empty() {
        app.ui.pane.warns.clear();
        return;
    }
    let (from, seen) = (sources.clone(), Rc::new(RefCell::new(Vec::new())));
    app.cover(&what, &sources, move |app, got| {
        if app.ui.pane.run != run {
            return;
        }
        let mut seen = seen.borrow_mut();
        for (p, i) in got {
            let Some(r) = usize::try_from(i).ok().and_then(|i| from.get(i)).and_then(|s| s.route.as_ref()) else { continue };
            let text = t("%1: раньше сработает маршрут «%2»", "%1: the route “%2” applies first");
            seen.push(text.replace("%1", &looks::of(&p).text).replace("%2", &looks::name(r)));
        }
        app.ui.pane.warns = seen.iter().take(3).cloned().collect();
        app.mark(NAV);
    });
}

fn verify(app: &mut App) {
    let q = app.ui.pane.query.trim().to_lowercase();
    app.ui.pane.run += 1;
    let run = app.ui.pane.run;
    let service = services::READY.iter().find(|r| q.len() > 1 && (rank(r.title, &q).is_some_and(|n| n < 2) || r.key == q));
    let named = || nearest(platform::processes().into_iter(), &q, 1, |p| p.as_str()).pop().map(|p| piece(Part::App, p));
    let (what, asked) = match service {
        Some(r) => (r.pieces(), Some(piece(Part::Site, services::site_of(r.host)))),
        None => {
            let one = rules::guess(&q).filter(|p| matches!(p.part, Part::Site | Part::Net)).or_else(|| named().filter(|_| q.len() > 1));
            (one.iter().cloned().collect(), one)
        }
    };
    let Some(asked) = asked else {
        app.ui.pane.spot = None;
        return app.mark(NAV);
    };
    let look = looks::of(&what[0]);
    let sub = app.current_id();
    let mut sources = app.sources(&app.settings.active());
    let inside = app.mode_rules(&sub);
    let rest = match (&inside, app.mode()) {
        (Some(m), _) => m.rest.clone(),
        (None, "direct") => "direct".into(),
        _ => "proxy".into(),
    };
    sources.extend(inside.into_iter().flat_map(|m| m.entries).map(|entry| Source { entry, route: None, not: Vec::new() }));
    let sources = Rc::new(sources);
    let from = sources.clone();
    app.cover(&[asked], &sources, move |app, got| {
        if app.ui.pane.run != run || app.ui.pane.view != View::Flows {
            return;
        }
        let hit = got.first().and_then(|x| usize::try_from(x.1).ok()).and_then(|i| from.get(i));
        let (action, servers, by) = match hit.map(|s| (s, s.route.as_ref())) {
            Some((s, Some(r))) => {
                let by = t("По маршруту «%1»", "By the route “%1”").replace("%1", &looks::name(r));
                if r.servers.is_empty() { (s.entry.action.clone(), Vec::new(), by) } else { (r.action.clone(), r.servers.clone(), by) }
            }
            Some((s, None)) => {
                (s.entry.action.clone(), Vec::new(), t("По правилам из «Всё остальное»", "By the rules in “Everything else”"))
            }
            None => (rest.clone(), Vec::new(), t("Подходит под «Всё остальное»", "Matches “Everything else”")),
        };
        app.ui.pane.spot = Some(Spot { look: look.clone(), what: what.clone(), action, servers, by });
        app.mark(NAV);
    });
}

fn hit(r: &Value, tags: &[(Vec<Target>, String)], now: i64) -> Hit {
    let text = |k: &str| r[k].as_str().unwrap_or_default();
    let (action, servers) = match (tags.iter().find(|x| x.1 == text("to")), text("to")) {
        (Some((servers, _)), _) => ("server", servers.clone()),
        (None, to @ ("direct" | "block")) => (to, Vec::new()),
        _ => ("proxy", Vec::new()),
    };
    let (bytes, count, at) = (long(&r["bytes"]), long(&r["count"]), now - long(&r["ago"]));
    Hit { app: text("app").into(), host: text("host").to_lowercase(), action: action.into(), servers, bytes, count, at }
}

fn place(host: &str, whole: bool) -> Vec<Piece> {
    match (services::at(host).filter(|_| !whole), rules::net(host)) {
        (Some(s), _) => s.pieces(),
        (None, Some(net)) => vec![piece(Part::Net, net)],
        (None, None) => {
            rules::domain(if whole { host } else { services::site_of(host) }).map(|d| piece(Part::Site, d)).into_iter().collect()
        }
    }
}

fn torn<K: Clone + Eq + Hash>(ways: impl Iterator<Item = (K, String)>) -> HashSet<K> {
    let (mut seen, mut out) = (HashMap::new(), HashSet::new());
    for (k, way) in ways {
        if *seen.entry(k.clone()).or_insert_with(|| way.clone()) != way {
            out.insert(k);
        }
    }
    out
}

fn whats(hits: &[Hit]) -> Vec<Vec<Piece>> {
    let way = |h: &Hit| format!("{}{SEP}{}", h.action, h.servers.iter().map(target_id).collect::<String>());
    let apps = torn(hits.iter().map(|h| (h.app.as_str(), way(h))));
    let web = |h: &Hit| {
        let browser = || BROWSERS.contains(&looks::app(&h.app).text.to_lowercase().as_str());
        !h.host.is_empty() && (h.app.is_empty() || apps.contains(h.app.as_str()) || browser())
    };
    let sites = torn(hits.iter().filter(|h| web(h)).map(|h| (encode(&place(&h.host, false)), way(h))));
    let one = |h: &Hit| {
        if !web(h) {
            return Part::App.read(&h.app).map(|v| piece(Part::App, v)).into_iter().collect();
        }
        let what = place(&h.host, false);
        if sites.contains(&encode(&what)) { place(&h.host, true) } else { what }
    };
    hits.iter().map(one).collect()
}

fn long(v: &Value) -> i64 {
    num(v).unwrap_or(0)
}

fn group(hits: &[Hit]) -> Vec<Flow> {
    let mut out: Vec<Flow> = Vec::new();
    for (h, what) in hits.iter().zip(whats(hits)).filter(|x| !x.1.is_empty()) {
        let own = what[0].part == Part::App;
        let via = if own || h.app.is_empty() { String::new() } else { looks::app(&h.app).text };
        match out.iter_mut().find(|x| x.what == what) {
            Some(x) => {
                x.bytes += h.bytes;
                x.count += h.count;
                if x.via != via {
                    x.via.clear();
                }
            }
            None => {
                let look = if own { looks::app(&h.app) } else { looks::of(&what[0]) };
                out.push(Flow { look, what, via, action: h.action.clone(), servers: h.servers.clone(), bytes: h.bytes, count: h.count });
            }
        }
    }
    out
}

fn merge(old: &[Hit], mut new: Vec<Hit>) -> Vec<Hit> {
    new.sort_by_key(|h| -h.at);
    let mut out: Vec<Hit> = Vec::new();
    for h in new {
        match out.iter_mut().find(|x| x.app == h.app && x.host == h.host) {
            Some(x) => {
                x.bytes += h.bytes;
                x.count += h.count;
            }
            None => out.push(h),
        }
    }
    let mut kept = Vec::new();
    for o in old {
        let Some(i) = out.iter().position(|n| n.app == o.app && n.host == o.host) else {
            kept.push(o.clone());
            continue;
        };
        let n = out.remove(i);
        kept.push(if n.at > o.at + 1 { n } else { Hit { action: o.action.clone(), servers: o.servers.clone(), at: o.at, ..n } });
    }
    out.extend(kept);
    out.truncate(HITS_MAX);
    out
}

pub fn poll(app: &mut App) {
    app.core.request(json!({"cmd": "traffic"}), |app, r| {
        let now = now_s();
        let new = array(r.get("rows")).iter().map(|r| hit(r, &app.routes_now.tags, now)).collect();
        let next = merge(&app.ui.pane.hits, new);
        if next != app.ui.pane.hits {
            app.ui.pane.hits = next;
            app.mark(NAV);
        }
    });
}

fn flow_act(app: &mut App, id: &str, v: &str) {
    let what = decode(before(id, "\u{3}"));
    if let Some(route) = v.strip_prefix("in:") {
        let route = route.to_string();
        app.save_routes(|s| {
            if let Some(r) = s.routes.iter_mut().find(|r| r.id == route) {
                r.what = rules::tidy([std::mem::take(&mut r.what), what].concat());
            }
        });
        return;
    }
    match v {
        "server" => dialogs::whither(app, "server", Vec::new(), move |app, action, servers| send(app, what, &action, servers)),
        "proxy" | "direct" | "block" => send(app, what, v, Vec::new()),
        _ => {}
    }
}

fn send(app: &mut App, what: Vec<Piece>, action: &str, servers: Vec<Target>) {
    let hits = &mut app.ui.pane.hits;
    let all = whats(hits);
    for (h, _) in hits.iter_mut().zip(all).filter(|x| x.1 == what) {
        (h.action, h.servers, h.at) = (action.into(), servers.clone(), now_s());
    }
    let what = rules::tidy(what);
    app.save_routes(|s| {
        let own = |r: &Route| r.what == what && r.except.is_empty() && r.text.trim().is_empty() && r.scope.is_empty();
        let old = s.routes.iter().position(own).map(|i| s.routes.remove(i));
        let fresh = || Route { id: rules::new_id(), icon: rules::icon(&what), what: what.clone(), ..Default::default() };
        let r = Route { action: action.into(), servers, enabled: true, ..old.unwrap_or_else(fresh) };
        s.routes.insert(0, r);
    });
    app.ui.pane_wait.once(CHECK_MS, verify);
}

pub fn flow_menu(app: &App, id: &str) -> Vec<O> {
    let what = decode(before(id, "\u{3}"));
    let now = after(id, "\u{3}");
    let mut out: Vec<O> =
        ["proxy", "direct", "block"].iter().map(|a| opt(*a, looks::action_name(a)).pic(looks::action_pic(a)).on(*a == now)).collect();
    out.push(opt("server", t("Выбрать сервер…", "Choose a server…")).pic(looks::action_pic("server")).on(now == "server"));
    let fits = |r: &&Route| r.enabled && !rules::holds(&r.what, &what);
    let routes: Vec<O> =
        app.settings.routes.iter().filter(fits).take(12).map(|r| opt(format!("in:{}", r.id), looks::name(r)).pic(looks::pic(r))).collect();
    if !routes.is_empty() {
        out.push(line());
        out.push(info(t("Добавить в маршрут", "Add to a route"), ""));
        out.extend(routes);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_come_back() {
        let what = vec![piece(Part::Category, "x@ads"), piece(Part::Net, "fd00::/8"), piece(Part::App, "a b.exe")];
        assert_eq!(decode(&encode(&what)), what);
        assert!(decode("").is_empty() && decode("9x").is_empty());
        let one = ("s1".to_string(), "Test".to_string());
        assert_eq!(target_of(&target_id(&one)), one);
    }

    #[test]
    fn flows_group_by_app_and_by_site_in_browsers() {
        let tags = vec![(vec![("s".to_string(), "Fast".to_string())], "rynet-app0".to_string())];
        let one = |app: &str, host: &str, to: &str, ago: i64| {
            hit(&json!({"app": app, "host": host, "to": to, "bytes": 10, "count": 1, "ago": ago}), &tags, 100)
        };
        let first = merge(
            &[],
            vec![
                one("chrome.exe", "a.example.com", "proxy", 3),
                one("firefox", "b.example.com", "proxy", 2),
                one("steam.exe", "x.steam.net", "rynet-app0", 1),
                one("steam.exe", "y.steam.net", "rynet-app0", 9),
                one("", "www.youtube.com", "direct", 0),
                one("chrome.exe", "1.1.1.1", "block", 5),
            ],
        );
        let seen = |hits: &[Hit]| group(hits).into_iter().map(|f| (f.look.text, f.action, f.bytes, f.via)).collect::<Vec<_>>();
        let row = |text: &str, action: &str, bytes: i64, via: &str| (text.to_string(), action.to_string(), bytes, via.to_string());
        let rest = [
            row("YouTube", "direct", 10, ""),
            row("steam", "server", 20, ""),
            row("example.com", "proxy", 20, ""),
            row("1.1.1.1", "block", 10, "chrome"),
        ];
        assert_eq!(seen(&first), rest);
        let next = merge(&first, vec![one("curl", "z.org", "proxy", 0), one("steam.exe", "x.steam.net", "rynet-app0", 1)]);
        assert_eq!(seen(&next), [vec![row("curl", "proxy", 10, "")], rest.to_vec()].concat());
        let split = merge(&next, vec![one("curl", "mail.ru", "direct", -5), one("", "cloud.mail.ru", "proxy", -5)]);
        assert_eq!(
            seen(&split)[..3],
            [row("mail.ru", "direct", 10, "curl"), row("cloud.mail.ru", "proxy", 10, ""), row("z.org", "proxy", 10, "curl")]
        );
    }

    #[test]
    fn a_new_choice_stays_until_newer_traffic() {
        let one = |to: &str, ago: i64| hit(&json!({"app": "", "host": "a.org", "to": to, "bytes": 10, "count": 1, "ago": ago}), &[], 100);
        let picked = Hit { action: "direct".into(), at: 100, ..one("proxy", 5) };
        assert_eq!(merge(std::slice::from_ref(&picked), vec![one("proxy", 5)])[0].action, "direct");
        assert_eq!(merge(&[picked], vec![one("block", -3), one("proxy", 5)])[0].action, "block");
    }

    #[test]
    fn search_puts_the_closest_first() {
        let all = ["not-ru", "ru-blocked", "ru"];
        assert_eq!(nearest(all.iter(), "ru", 2, |x| x), [&"ru", &"ru-blocked"]);
    }
}
