use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::OnceLock;

use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use serde_json::{Map, Value, json};

use crate::app::*;
use crate::list::{self, C, St};
use crate::routes::View;
use crate::rows::{O, R};
use crate::util::*;
use crate::view::Ui;
use crate::{acts, art, home, mini, pages, platform, rt, theme, view};

const LIB: &str = "Frameworks/libryNetMac.dylib";
const OLDEST: u32 = 14;

type Act = extern "C" fn(*const c_char, *const c_char);
type Ask = extern "C" fn(*const c_char) -> *mut c_char;
type Free = extern "C" fn(*mut c_char);
type Sky = extern "C" fn(*const [f32; 10], u32, u32, u32, u32, u32, *mut u8);
type Orbs = extern "C" fn(u32, bool, *mut [u32; 6]);
type Flag = extern "C" fn(*const c_char, *mut usize) -> *const u8;

struct Lib {
    start: unsafe extern "C" fn(Act, Ask, Free, Sky, Orbs, Flag),
    push: unsafe extern "C" fn(*const c_char),
    show: unsafe extern "C" fn(),
    close: unsafe extern "C" fn(),
    notify: unsafe extern "C" fn(*const c_char, *const c_char) -> bool,
    admin: unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_char,
    login: unsafe extern "C" fn(bool) -> i32,
    mini: unsafe extern "C" fn(*const c_void),
    setup: unsafe extern "C" fn(),
}

#[derive(Default)]
pub struct State {
    sent: HashMap<&'static str, Value>,
    strips: Option<Vec<St>>,
    pub open: bool,
    prefs: bool,
    split: bool,
    was: String,
}

fn file() -> Option<PathBuf> {
    let f = std::env::current_exe().ok()?.parent()?.parent()?.join(LIB);
    f.exists().then_some(f)
}

pub fn available() -> bool {
    static FINE: OnceLock<bool> = OnceLock::new();
    *FINE.get_or_init(|| {
        let version = platform::out("sysctl", &["-n", "kern.osproductversion"]).unwrap_or_default();
        before(&version, ".").trim().parse::<u32>().is_ok_and(|v| v >= OLDEST) && file().is_some()
    })
}

fn lib() -> Option<&'static Lib> {
    static LOADED: OnceLock<Option<Lib>> = OnceLock::new();
    LOADED
        .get_or_init(|| unsafe {
            let path = CString::new(file()?.to_string_lossy().as_bytes()).ok()?;
            let at = libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if at.is_null() {
                eprintln!("{}", CStr::from_ptr(libc::dlerror()).to_string_lossy());
                return None;
            }
            let find = |name: &CStr| Some(libc::dlsym(at, name.as_ptr())).filter(|f| !f.is_null());
            let lib = Lib {
                start: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(Act, Ask, Free, Sky, Orbs, Flag)>(find(c"rynet_start")?),
                push: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_char)>(find(c"rynet_push")?),
                show: std::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(find(c"rynet_show")?),
                close: std::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(find(c"rynet_close")?),
                notify: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_char, *const c_char) -> bool>(find(
                    c"rynet_notify",
                )?),
                admin: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_char>(find(
                    c"rynet_admin",
                )?),
                login: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(bool) -> i32>(find(c"rynet_login")?),
                mini: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_void)>(find(c"rynet_mini")?),
                setup: std::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(find(c"rynet_setup")?),
            };
            (lib.start)(act, ask, free, sky, orbs, flag);
            Some(lib)
        })
        .as_ref()
}

fn text(s: *const c_char) -> String {
    if s.is_null() { String::new() } else { unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned() }
}

extern "C" fn act(id: *const c_char, v: *const c_char) {
    let (id, v) = (text(id), text(v));
    rt::with(move |app| match id.as_str() {
        "mac:seen" => {
            app.visible = v == "1";
            app.mark(NAV);
        }
        "mac:split" => {
            app.ui.native.split = v == "1";
            app.mark(NAV);
        }
        "mac:focus" => app.focused = v == "1",
        "mac:prefs" => {
            app.ui.native.prefs = v == "1";
            app.mark(NAV | SETTINGS);
        }
        "mac:closed" => {
            app.ui.native.open = false;
            app.visible = false;
            app.focused = false;
            app.mark(NAV);
        }
        "mac:show" => app.show_window(),
        "mac:quit" => crate::quit(),
        "mac:mini" => mini::gone(app),
        _ if app.mini.open => mini::act(app, &id, &v),
        _ => acts::act(app, &id, &v),
    });
}

extern "C" fn ask(id: *const c_char) -> *mut c_char {
    let id = text(id);
    let got: Rc<RefCell<Value>> = Rc::default();
    let to = got.clone();
    rt::with(move |app| *to.borrow_mut() = acts::items(app, &id).iter().map(opt).collect());
    let out = got.borrow().to_string();
    CString::new(out).unwrap_or_default().into_raw()
}

extern "C" fn free(s: *mut c_char) {
    if !s.is_null() {
        drop(unsafe { CString::from_raw(s) });
    }
}

extern "C" fn sky(at: *const [f32; 10], wide: u32, high: u32, accent: u32, bg: u32, look: u32, out: *mut u8) {
    let [w, h, full, inset, x, y, core, scale, shown, wave] = unsafe { *at };
    let out = unsafe { std::slice::from_raw_parts_mut(out, wide as usize * high as usize * 4) };
    let rgb = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8];
    let f = art::Field { w, h, full, inset, x, y, core, scale, accent: rgb(accent), bg: rgb(bg), dark: look & 1 > 0 };
    if look & 2 > 0 { art::mist(&f, wide as usize, out) } else { art::paint(&f, shown, wave, wide as usize, out) }
}

extern "C" fn orbs(accent: u32, dark: bool, out: *mut [u32; 6]) {
    let [off, on] = theme::orbs(&theme::Colors { accent, dark, ..Default::default() });
    unsafe { *out = [off.fill, off.line, off.icon, on.fill, on.line, on.icon] };
}

extern "C" fn flag(emoji: *const c_char, size: *mut usize) -> *const u8 {
    let Some(file) = view::flag_file(&text(emoji)) else { return std::ptr::null() };
    unsafe { *size = file.len() };
    file.as_ptr()
}

fn pack<const N: usize>(all: [(&str, Value); N]) -> Value {
    let full = |v: &Value| match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(_) => true,
    };
    all.into_iter().filter(|x| full(&x.1)).map(|(k, v)| (k.to_string(), v)).collect::<Map<_, _>>().into()
}

fn opt(o: &O) -> Value {
    pack([
        ("id", json!(o.id)),
        ("text", json!(o.text)),
        ("sub", json!(o.sub)),
        ("icon", json!(glyph(o.icon, if o.kind == "pic" { &o.sub } else { &o.text }))),
        ("kind", json!(o.kind)),
        ("on", json!(o.on)),
        ("off", json!(o.off)),
        ("bad", json!(o.bad)),
        ("color", json!(o.color)),
        ("fill", json!(o.fill)),
    ])
}

fn opts(list: &[O]) -> Value {
    list.iter().map(opt).collect()
}

fn glyph(icon: &'static str, name: &str) -> String {
    if icon == crate::icons::icon("apps") {
        format!("app:{}", platform::bundle(name).map_or(String::new(), |b| b.1))
    } else {
        view::service(icon).into()
    }
}

fn row(r: &R) -> Value {
    pack([
        ("id", json!(r.id)),
        ("kind", json!(r.kind)),
        ("icon", json!(glyph(r.icon, &r.title))),
        ("flag", json!(r.flag)),
        ("title", json!(r.title)),
        ("sub", json!(r.sub)),
        ("note", json!(r.note)),
        ("value", json!(r.value)),
        ("on", json!(r.on)),
        ("off", json!(r.off)),
        ("bad", json!(r.bad)),
        ("tone", json!(r.tone)),
        ("at", json!(r.at)),
        ("of", json!(r.of)),
        ("nest", json!(r.nest)),
        ("opts", opts(&r.opts)),
    ])
}

fn rows(list: &[R]) -> Value {
    list.iter().map(row).collect()
}

fn cell(c: &C) -> Value {
    pack([
        ("id", json!(c.id)),
        ("name", json!(c.name)),
        ("line", json!(c.line)),
        ("flag", json!(c.flag)),
        ("ping", json!(c.ping)),
        ("tone", json!(c.tone)),
        ("on", json!(c.on)),
        ("off", json!(c.off)),
        ("bad", json!(c.bad)),
        ("waiting", json!(c.waiting)),
    ])
}

fn strip(s: &St) -> Value {
    pack([("kind", json!(s.kind)), ("title", json!(s.title)), ("note", json!(s.note)), ("cells", s.cells.iter().map(cell).collect())])
}

fn shell(app: &App, ui: &Ui) -> Value {
    let all = ui.all && !app.entry_pick;
    let current = app.listed();
    pack([
        ("ru", json!(ru())),
        ("nav", json!(app.nav)),
        ("theme", json!(app.settings.theme)),
        ("intro", json!(home::intro(app))),
        ("introBack", json!(app.adding && !app.subs.is_empty())),
        ("introHwid", json!(!app.hwid_retry.is_empty())),
        ("introLink", json!(app.intro_link)),
        ("introError", json!(app.add_error)),
        ("busy", json!(app.busy())),
        ("notice", json!(app.notice)),
        ("picking", json!(app.entry_pick)),
        ("arranging", json!(app.ui.arranging && app.subs.len() > 1)),
        ("all", json!(all)),
        ("shown", json!(if all { "" } else { &current })),
        ("subs", app.subs.iter().map(|x| opt(&crate::rows::opt(x.id.as_str(), x.name()))).collect()),
    ])
}

fn front(app: &App, ui: &Ui) -> Value {
    let x = home::shot(app, ui, ui.native.split);
    pack([
        ("status", json!(x.status)),
        ("title", json!(x.title)),
        ("place", json!(x.place)),
        ("named", json!(home::named(app))),
        ("why", json!(x.why)),
        ("details", json!(x.details)),
        ("portBusy", json!(x.port_busy)),
        ("blocked", json!(app.blocked)),
        ("down", json!(x.down)),
        ("since", json!(if app.phase == Phase::On { app.since } else { 0 })),
        ("ip", json!(app.exit_ip)),
        ("ipFlag", json!(app.exit_flag)),
        ("proxy", json!(app.settings.conn_mode == "proxy")),
        ("ground", json!(app.settings.home_bg)),
        ("alert", json!(x.alert)),
        ("alertLists", json!(app.lists.missing)),
        ("alertBusy", json!(app.lists.busy)),
        ("auto", json!(app.settings.auto_select)),
        ("card", cell(&x.card)),
        ("chain", if app.settings.chain { cell(&x.chain) } else { Value::Null }),
    ])
}

fn lists(old: Option<&[St]>, new: &[St]) -> Option<(&'static str, Value)> {
    let ids = |s: &St| s.cells.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
    let like = |(a, b): (&St, &St)| (a.kind, &a.title, &a.note) == (b.kind, &b.title, &b.note) && ids(a) == ids(b);
    let Some(old) = old.filter(|old| old.len() == new.len() && old.iter().zip(new).all(like)) else {
        return Some(("strips", json!({"all": new.iter().map(strip).collect::<Value>()})));
    };
    let pairs = old.iter().zip(new).flat_map(|(a, b)| a.cells.iter().zip(&b.cells));
    let fresh: Vec<Value> = pairs.filter(|(a, b)| a != b).map(|(_, b)| cell(b)).collect();
    (!fresh.is_empty()).then(|| ("cells", json!({"all": fresh})))
}

fn servers(app: &App, ui: &Ui, strips: &[St]) -> Value {
    let sub = app.sub(&app.listed()).filter(|_| !ui.all);
    let reading = if app.peeked() { !app.every.contains_key(&app.peek) } else { app.reading && !app.entry_pick };
    pack([
        ("empty", json!(strips.is_empty() && !reading)),
        ("title", json!(if app.entry_pick { t("Вход цепочки", "Chain entry") } else { t("Серверы", "Servers") })),
        ("facts", json!(sub.map(|s| app.sub_facts(s)).unwrap_or_default())),
        ("left", json!(sub.map(|s| app.sub_left(s).join(" · ")).unwrap_or_default())),
        ("sort", json!(app.settings.sort)),
        ("wide", json!(app.settings.grid == "1x1")),
        ("chain", json!(app.settings.chain)),
    ])
}

fn ways(app: &App, ui: &Ui) -> Value {
    let p = &ui.pane;
    pack([
        ("tabs", opts(&p.tabs(app))),
        ("rows", rows(&p.list(app, true))),
        ("open", json!(p.view != View::List)),
        ("back", json!(matches!(p.view, View::What | View::Except))),
        ("key", json!(p.key)),
        ("title", json!(p.title())),
        ("hint", json!(p.hint())),
        ("query", json!(p.query)),
        ("tools", opts(&p.tools(app))),
        ("pane", rows(&p.rows(app))),
        ("bar", rows(&p.bar())),
    ])
}

fn log(app: &App) -> Value {
    let l = &app.log;
    let line = |x: &crate::logs::Line| {
        let text = if x.tag.is_empty() { x.text.clone() } else { format!("{}: {}", x.tag, x.text) };
        pack([("time", json!(x.time)), ("level", json!(x.level)), ("text", json!(text))])
    };
    let none = match l.level.as_str() {
        _ if l.total() == 0 => t("Записей пока нет", "No log entries yet"),
        "error" if l.errors == 0 => t("Ошибок нет", "No errors"),
        _ => t("Ничего не найдено", "Nothing found"),
    };
    pack([
        ("lines", l.shown.iter().map(line).collect()),
        ("none", json!(none)),
        ("level", json!(l.level)),
        ("warnings", json!(l.warnings)),
        ("errors", json!(l.errors)),
        ("paused", json!(l.paused)),
    ])
}

fn prefs(app: &App) -> Value {
    let page = if app.settings_page.is_empty() { "Network" } else { &app.settings_page };
    let root = pages::root(page);
    let sections = pages::sections().into_iter().map(|x| opt(&crate::rows::item(x.0, x.1, x.2).on(x.0 == root)));
    pack([
        ("sections", sections.collect()),
        ("page", json!(page)),
        ("title", json!(pages::title(app, page))),
        ("up", json!(pages::parent(page))),
        ("rows", rows(&pages::rows(app, &app.auto_transports, page))),
    ])
}

fn dialog(app: &App) -> Value {
    let Some((key, d)) = app.dialogs.top() else { return json!({}) };
    let h = d.head(app);
    pack([
        ("key", json!(key)),
        ("title", json!(h.title)),
        ("sub", json!(h.sub)),
        ("icon", json!(crate::icons::icon(h.icon))),
        ("width", json!(h.width)),
        ("tall", json!(h.tall)),
        ("busy", json!(h.busy)),
        ("rows", rows(&d.rows(app))),
        ("buttons", opts(&d.buttons(app))),
    ])
}

fn send(app: &mut App, all: Vec<(&'static str, Value)>) {
    let Some(lib) = lib() else { return };
    let sent = &mut app.ui.native.sent;
    let mut news = Map::new();
    for (k, v) in all.into_iter().filter(|x| x.1 != Value::Null) {
        if sent.get(k) != Some(&v) {
            sent.insert(k, v.clone());
            news.insert(k.to_string(), v);
        }
    }
    if !news.is_empty()
        && let Ok(text) = CString::new(Value::Object(news).to_string())
    {
        unsafe { (lib.push)(text.as_ptr()) };
    }
}

pub fn sync(app: &mut App, bits: u32) {
    let (open, peek) = (app.ui.native.open, app.mini.open);
    if !open && !peek {
        return;
    }
    if open && app.nav == "settings" {
        app.nav = std::mem::take(&mut app.ui.native.was);
        if app.nav.is_empty() {
            app.nav = "home".into();
        }
        app.ui.native.prefs = true;
        app.ui.native.sent.remove("open");
        send(app, vec![("open", json!("settings"))]);
    }
    if open {
        app.ui.native.was = app.nav.clone();
    }
    let mut ui = std::mem::take(if open { &mut app.ui } else { &mut app.mini.ui });
    if !app.pinging {
        (ui.frozen, ui.ping_total) = (None, 0);
    } else {
        ui.ping_total = ui.ping_total.max(app.waiting.len());
        let current = app.listed();
        if ui.frozen.as_ref().is_none_or(|f| f.0 != current) {
            ui.frozen = Some((current.clone(), app.pings_of(&current).clone()));
        }
    }
    ui.cols = 1;
    let now = &*app;
    let (mut out, mut shown) = (Vec::new(), None);
    if bits != STATS {
        out.push(("shell", shell(now, &ui)));
        out.push(("dialog", dialog(now)));
        out.push(("home", front(now, &ui)));
        if peek || now.nav == "servers" || now.entry_pick || ui.native.split && now.nav == "home" {
            let strips = list::strips(now, &ui);
            out.push(("servers", servers(now, &ui, &strips)));
            out.push(("ping", json!({"on": now.pinging, "left": now.waiting.len(), "total": ui.ping_total})));
            shown = Some(strips);
        }
        if open && now.nav == "routes" {
            out.push(("routes", ways(now, &ui)));
        }
        if open && ui.native.prefs {
            out.push(("settings", prefs(now)));
        }
    }
    if open && now.nav == "log" && bits & (LOG | NAV) != 0 {
        out.push(("log", log(now)));
    }
    if now.phase == Phase::On {
        out.push(("stats", json!({"down": now.download, "up": now.upload})));
    }
    *(if open { &mut app.ui } else { &mut app.mini.ui }) = ui;
    if let Some(strips) = shown {
        if let Some((k, v)) = lists(app.ui.native.strips.as_deref(), &strips) {
            app.ui.native.sent.remove(k);
            out.push((k, v));
        }
        app.ui.native.strips = Some(strips);
    }
    send(app, out);
}

pub fn peek(app: &mut App) -> bool {
    let (Some(lib), at) = (available().then(lib).flatten(), rv_tray::anchor()) else { return false };
    if at.is_null() {
        return false;
    }
    if !app.ui.native.open {
        app.ui.native.sent.clear();
        app.ui.native.strips = None;
    }
    app.mini.open = true;
    app.mini.ui.native.split = true;
    sync(app, ALL);
    unsafe { (lib.mini)(at) };
    true
}

pub fn unpeek() {
    if let Some(lib) = lib() {
        unsafe { (lib.mini)(std::ptr::null()) };
    }
}

pub fn notify(title: &str, text: &str) -> bool {
    let (Some(lib), Ok(title), Ok(text)) = (available().then(lib).flatten(), CString::new(title), CString::new(text)) else {
        return false;
    };
    unsafe { (lib.notify)(title.as_ptr(), text.as_ptr()) }
}

pub fn admin(script: &str, prompt: &str) -> Option<Result<(), String>> {
    let lib = available().then(lib).flatten()?;
    let (script, prompt) = (CString::new(script).ok()?, CString::new(prompt).ok()?);
    unsafe {
        let said = (lib.admin)(script.as_ptr(), prompt.as_ptr());
        if said.is_null() {
            return Some(Ok(()));
        }
        let text = CStr::from_ptr(said).to_string_lossy().into_owned();
        libc::free(said.cast());
        Some(Err(text))
    }
}

pub fn login(on: bool) -> Option<Result<(), String>> {
    let lib = available().then(lib).flatten()?;
    match unsafe { (lib.login)(on) } {
        0 => Some(Ok(())),
        2 => Some(Err(t("Разрешите ryNet в «Объектах входа»", "Allow ryNet in Login Items"))),
        _ => None,
    }
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSApplicationDidFinishLaunchingNotification: *const AnyObject;
}

fn at_login() -> bool {
    let code = |s: &[u8; 4]| u32::from_be_bytes(*s);
    unsafe {
        let events: *mut AnyObject = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        let event: *mut AnyObject = msg_send![events, currentAppleEvent];
        if event.is_null() {
            return false;
        }
        let (id, why): (u32, *mut AnyObject) = (msg_send![event, eventID], msg_send![event, paramDescriptorForKeyword: code(b"prdt")]);
        if id != code(b"oapp") || why.is_null() {
            return false;
        }
        let why: u32 = msg_send![why, enumCodeValue];
        why == code(b"lgit")
    }
}

pub fn launched(run: fn(&mut App, bool)) {
    let told = RcBlock::new(move |_: *mut AnyObject| {
        let login = at_login();
        rt::with(move |app| run(app, login));
    });
    let (any, none) = (std::ptr::null_mut::<AnyObject>(), std::ptr::null_mut::<AnyObject>());
    unsafe {
        let center: *mut AnyObject = msg_send![class!(NSNotificationCenter), defaultCenter];
        let _: *mut AnyObject = msg_send![
            center,
            addObserverForName: NSApplicationDidFinishLaunchingNotification,
            object: any,
            queue: none,
            usingBlock: &*told
        ];
    }
}

pub fn setup() -> bool {
    let sealed = || {
        let exe = CString::new(std::env::current_exe().ok()?.to_string_lossy().as_bytes()).ok()?;
        let mut disk: libc::statfs = unsafe { std::mem::zeroed() };
        Some(unsafe { libc::statfs(exe.as_ptr(), &mut disk) } == 0 && disk.f_flags & libc::MNT_RDONLY as u32 != 0)
    };
    if sealed() != Some(true) || !available() {
        return false;
    }
    let Some(lib) = lib() else { return false };
    unsafe { (lib.setup)() };
    true
}

pub fn prefs_open(app: &App) -> bool {
    app.ui.native.open && app.ui.native.prefs
}

pub fn show(app: &mut App) -> bool {
    let Some(lib) = lib() else {
        theme::plain();
        return false;
    };
    if !std::mem::replace(&mut app.ui.native.open, true) {
        app.ui.native.sent.clear();
        app.ui.native.strips = None;
        app.ui.split = false;
        if let Ok(at) = std::env::var("RYNET_OPEN") {
            at.split(';').map(|x| x.split_once('=').unwrap_or((x, ""))).for_each(|(id, v)| acts::act(app, id, v));
        }
    }
    app.visible = true;
    sync(app, ALL);
    unsafe { (lib.show)() };
    app.mark(NAV);
    true
}

pub fn close(app: &mut App) {
    if std::mem::take(&mut app.ui.native.open)
        && let Some(lib) = lib()
    {
        unsafe { (lib.close)() };
    }
}
