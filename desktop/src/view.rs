use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::rc::Rc;

use slint::winit_030::{WinitWindowAccessor, winit};
use slint::{
    CloseRequestResponse, Color, ComponentHandle, Image, LogicalSize, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel,
};

use crate::acts;
use crate::app::*;
use crate::list::{self, C, St};
use crate::model::{Ping, Server};
use crate::routes::{self, Pane, View};
use crate::rows::{O, R, joined};
use crate::rt::{self, Alarm};
use crate::theme::{self, Colors, System};
use crate::util::*;
use crate::{art, fmt, home, icons, logs, pages, platform, store};

slint::include_modules!();

static FLAGS: &[(&str, &[u8])] = &include!(concat!(env!("OUT_DIR"), "/flags.rs"));
static SERVICES: &[(&str, &str)] = &include!(concat!(env!("OUT_DIR"), "/services.rs"));
const KEEP_MS: u64 = 30_000;
const LOG_MS: u64 = 700;
const FLOW_MS: u64 = 1500;
const SWEEP_MS: u64 = 400;

pub struct Feed<S, M: Clone + 'static> {
    seen: Vec<S>,
    model: Rc<VecModel<M>>,
    leaving: Range<usize>,
}

impl<S, M: Clone + 'static> Default for Feed<S, M> {
    fn default() -> Self {
        Feed { seen: Vec::new(), model: Rc::default(), leaving: 0..0 }
    }
}

impl<S: PartialEq, M: Clone + 'static> Feed<S, M> {
    fn rc(&self) -> ModelRc<M> {
        self.model.clone().into()
    }

    fn clear(&mut self) {
        self.seen.clear();
        self.leaving = 0..0;
        self.model.set_vec(Vec::new());
    }

    fn settle(&mut self) {
        let gone = std::mem::take(&mut self.leaving);
        for _ in gone.clone() {
            self.model.remove(gone.start);
        }
    }

    fn set(&mut self, next: Vec<S>, same: impl Fn(&S, &S) -> bool, make: impl FnMut(&S, Option<(&S, M)>) -> M) {
        self.fold(next, same, make, None);
    }

    fn fold(
        &mut self,
        next: Vec<S>,
        same: impl Fn(&S, &S) -> bool,
        mut make: impl FnMut(&S, Option<(&S, M)>) -> M,
        leave: Option<fn(&mut M)>,
    ) {
        if self.seen == next {
            return;
        }
        self.settle();
        let (a, b) = (self.seen.len(), next.len());
        let head = self.seen.iter().zip(&next).take_while(|(x, y)| same(x, y)).count();
        let tail = self.seen.iter().rev().zip(next.iter().rev()).take_while(|(x, y)| same(x, y)).count().min(a.min(b) - head);
        if head + tail == 0 {
            self.model.set_vec(next.iter().map(|s| make(s, None)).collect::<Vec<_>>());
            self.seen = next;
            return;
        }
        for (i, j) in (0..head).map(|i| (i, i)).chain((0..tail).map(|k| (a - 1 - k, b - 1 - k))) {
            if self.seen[i] != next[j] {
                let m = make(&next[j], self.model.row_data(i).map(|m| (&self.seen[i], m)));
                self.model.set_row_data(i, m);
            }
        }
        let (old, new) = (&self.seen[head..a - tail], &next[head..b - tail]);
        if leave.is_some() && old.len() == new.len() && new.iter().all(|x| old.iter().any(|y| same(x, y))) {
            for (i, x) in new.iter().enumerate() {
                self.model.set_row_data(head + i, make(x, None));
            }
            self.seen = next;
            return;
        }
        self.leaving = head..a - tail;
        match leave {
            Some(leave) if head + tail == b => {
                for i in self.leaving.clone() {
                    if let Some(mut m) = self.model.row_data(i) {
                        leave(&mut m);
                        self.model.set_row_data(i, m);
                    }
                }
            }
            _ => self.settle(),
        }
        for (j, s) in next.iter().enumerate().take(b - tail).skip(head) {
            self.model.insert(j, make(s, None));
        }
        self.seen = next;
    }
}

#[derive(Default)]
struct Pics {
    scale: f32,
    flags: HashMap<(String, u32), Image>,
}

fn round(img: &mut image::RgbaImage, r: f32, line: f32) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
        let dx = (r - cx).max(cx - (w - r)).max(0.0);
        let dy = (r - cy).max(cy - (h - r)).max(0.0);
        let cover = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
        let away = if dx > 0.0 && dy > 0.0 { r - (dx * dx + dy * dy).sqrt() } else { cx.min(cy).min(w - cx).min(h - cy) };
        let edge = (line - away + 0.5).clamp(0.0, 1.0) * 0.14;
        for c in 0..3 {
            p[c] = (p[c] as f32 * (1.0 - edge)) as u8;
        }
        if dx > 0.0 && dy > 0.0 {
            p[3] = (p[3] as f32 * cover) as u8;
        }
    }
}

fn picture(img: &image::RgbaImage) -> Image {
    Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height()))
}

impl Pics {
    fn flag(&mut self, emoji: &str) -> Image {
        self.sized(emoji, 24)
    }

    fn sized(&mut self, emoji: &str, wide: u32) -> Image {
        if emoji.is_empty() {
            return Image::default();
        }
        let key = (emoji.to_string(), wide);
        if let Some(i) = self.flags.get(&key) {
            return i.clone();
        }
        let code = fmt::country_of(emoji);
        let at = FLAGS.binary_search_by(|(n, _)| (*n).cmp(code.as_str()));
        let made = at.ok().and_then(|i| image::load_from_memory(FLAGS[i].1).ok()).map(|i| {
            let k = self.scale.max(1.0) * wide as f32 / 24.0;
            let mut small = image::imageops::resize(
                &i.to_rgba8(),
                (24.0 * k).round() as u32,
                (18.0 * k).round() as u32,
                image::imageops::FilterType::Triangle,
            );
            round(&mut small, if wide > 24 { 5.4 } else { 3.0 } * k, self.scale.max(1.0));
            picture(&small)
        });
        let made = made.unwrap_or_default();
        self.flags.insert(key, made.clone());
        made
    }
}

fn qr(text: &str) -> Image {
    use qrcodegen::{QrCode, QrCodeEcc};
    let Ok(code) = QrCode::encode_text(text, QrCodeEcc::Low) else { return Image::default() };
    let n = code.size() as u32;
    let k = (480 / n).max(1);
    let img = image::RgbaImage::from_fn(n * k, n * k, |x, y| {
        let v = if code.get_module((x / k) as i32, (y / k) as i32) { 0x14 } else { 0xff };
        image::Rgba([v, v, v, 255])
    });
    picture(&img)
}

fn color(rgb: u32) -> Color {
    Color::from_argb_encoded(0xff00_0000 | rgb)
}

fn opt_of(o: &O) -> Opt {
    Opt {
        id: o.id.as_str().into(),
        text: o.text.as_str().into(),
        sub: o.sub.as_str().into(),
        icon: o.icon.into(),
        kind: o.kind.into(),
        on: o.on,
        off: o.off,
        bad: o.bad,
        color: color(o.color),
    }
}

fn opts_of(list: &[O]) -> ModelRc<Opt> {
    if list.is_empty() { ModelRc::default() } else { Rc::new(VecModel::from(list.iter().map(opt_of).collect::<Vec<_>>())).into() }
}

fn row_of(pics: &mut Pics, r: &R, was: Option<(&R, Row)>) -> Row {
    let old = was.as_ref();
    let opts = match old {
        Some((o, m)) if o.opts.len() == r.opts.len() && o.opts.iter().zip(&r.opts).all(|(a, b)| a.id == b.id && a.kind == b.kind) => {
            for (i, (a, b)) in o.opts.iter().zip(&r.opts).enumerate() {
                if a != b {
                    m.opts.set_row_data(i, opt_of(b));
                }
            }
            m.opts.clone()
        }
        _ => opts_of(&r.opts),
    };
    let flag = match old {
        Some((o, m)) if o.flag == r.flag => m.flag.clone(),
        _ if r.kind == "image" => qr(&r.flag),
        _ if matches!(r.kind, "server" | "entry") => pics.sized(&r.flag, 32),
        _ => pics.flag(&r.flag),
    };
    Row {
        id: r.id.as_str().into(),
        kind: r.kind.into(),
        icon: r.icon.into(),
        flag,
        title: r.title.as_str().into(),
        sub: r.sub.as_str().into(),
        note: r.note.as_str().into(),
        value: r.value.as_str().into(),
        on: r.on,
        off: r.off,
        bad: r.bad,
        tone: r.tone,
        at: r.at,
        of: r.of,
        first: r.first,
        last: r.last,
        gone: false,
        opts,
    }
}

fn cell_of(pics: &mut Pics, c: &C) -> Cell {
    Cell {
        id: c.id.as_str().into(),
        name: c.name.as_str().into(),
        line: c.line.as_str().into(),
        flag: pics.sized(&c.flag, if theme::fluent() { 24 } else { 40 }),
        mini: pics.flag(&c.flag),
        ping: c.ping.as_str().into(),
        tone: c.tone,
        on: c.on,
        off: c.off,
        bad: c.bad,
        waiting: c.waiting,
    }
}

fn strip_of(pics: &mut Pics, s: &St, was: Option<(&St, Strip)>) -> Strip {
    let old = was.filter(|(o, _)| o.cells.len() == s.cells.len() && !s.cells.is_empty());
    let cells = match old {
        Some((o, m)) => {
            for (i, (x, y)) in o.cells.iter().zip(&s.cells).enumerate() {
                if x != y {
                    m.cells.set_row_data(i, cell_of(pics, y));
                }
            }
            m.cells
        }
        None if s.cells.is_empty() => ModelRc::default(),
        None => Rc::new(VecModel::from(s.cells.iter().map(|c| cell_of(pics, c)).collect::<Vec<_>>())).into(),
    };
    Strip { kind: s.kind.into(), title: s.title.as_str().into(), note: s.note.as_str().into(), cells }
}

fn rows_into(feed: &mut Feed<R, Row>, pics: &mut Pics, rows: Vec<R>) {
    feed.set(joined(rows), |a, b| a.kind == b.kind && a.id == b.id, |r, was| row_of(pics, r, was));
}

fn page_into(feed: &mut Feed<R, Row>, pics: &mut Pics, rows: Vec<R>) -> bool {
    feed.fold(joined(rows), |a, b| a.kind == b.kind && a.id == b.id, |r, was| row_of(pics, r, was), Some(|m| m.gone = true));
    !feed.leaving.is_empty()
}

#[derive(Default)]
struct Models {
    strips: Feed<St, Strip>,
    subs: Feed<O, Opt>,
    sections: Feed<O, Opt>,
    tools: Feed<O, Opt>,
    page: Feed<R, Row>,
    menu: Feed<R, Row>,
    routes: Feed<R, Row>,
    tabs: Feed<O, Opt>,
    pane: Feed<R, Row>,
    bar: Feed<R, Row>,
    log: Feed<logs::Line, Line>,
    levels: Feed<O, Opt>,
    dialog: Feed<R, Row>,
    buttons: Feed<O, Opt>,
    pop: Feed<O, Opt>,
}

#[derive(Default)]
pub struct Ui {
    pub win: Option<Main>,
    models: Models,
    pics: Pics,
    stale: u32,
    look: Option<(Colors, i64, String)>,
    pub sys: Option<System>,
    pub split: bool,
    pub compact: bool,
    pub cols: usize,
    pub query: String,
    pub all: bool,
    pub every: BTreeMap<String, Vec<Server>>,
    pub every_waits: usize,
    pub alert_hidden: String,
    pub pane: Pane,
    pub pane_wait: Alarm,
    pub auto_groups: BTreeMap<String, Vec<Server>>,
    pub auto_transports: Vec<String>,
    pub ping_total: usize,
    pub frozen: Option<(String, HashMap<String, Ping>)>,
    stamp: i32,
    order: String,
    page_key: String,
    dialog_key: i32,
    pane_key: i32,
    second: Alarm,
    drop: Alarm,
    log_tick: Alarm,
    flow_tick: Alarm,
    size_tick: Alarm,
    theme_tick: Alarm,
    sweep: Alarm,
    clip: RefCell<Option<arboard::Clipboard>>,
}

impl Ui {
    pub fn copy(&self, text: &str) {
        if let Some(w) = &self.win {
            w.invoke_put_clip(text.into());
            return;
        }
        let mut c = self.clip.borrow_mut();
        if c.is_none() {
            *c = arboard::Clipboard::new().ok();
        }
        if let Some(c) = c.as_mut() {
            let _ = c.set_text(text);
        }
    }

    pub fn clipboard(&self) -> String {
        match &self.win {
            Some(w) => w.invoke_take_clip().trim().to_string(),
            None => String::new(),
        }
    }

    pub fn menu(&mut self, target: &str, items: Vec<O>, x: f32, y: f32, anchored: bool) {
        let Some(w) = &self.win else { return };
        if items.is_empty() {
            return;
        }
        self.models.pop.clear();
        self.models.pop.set(items, |_, _| false, |o, _| opt_of(o));
        let p = w.global::<Pop>();
        p.set_items(self.models.pop.rc());
        p.set_target(target.into());
        p.set_x(x);
        p.set_y(y);
        p.set_w(if anchored { 200.0 } else { 0.0 });
        p.set_open(true);
    }

    fn paint(&mut self, app: &App, w: &Main) {
        let sys = *self.sys.get_or_insert_with(theme::system);
        let c = theme::colors(&app.settings, &sys);
        let look = (c, app.settings.section_radius, app.settings.section_divider.clone());
        if self.look.as_ref() == Some(&look) {
            return;
        }
        let g = w.global::<Theme>();
        g.set_dark(c.dark);
        g.set_bg(color(c.bg));
        g.set_side(color(c.side));
        g.set_card(color(c.card));
        g.set_hover(color(c.hover));
        g.set_sel(color(c.sel));
        g.set_line(color(c.line));
        g.set_text(color(c.text));
        g.set_text2(color(c.text2));
        g.set_text3(color(c.text3));
        g.set_accent(color(c.accent));
        g.set_on_accent(color(c.on_accent));
        g.set_soft(color(c.soft));
        g.set_on_soft(color(c.on_soft));
        g.set_ok(color(c.ok));
        g.set_warn(color(c.warn));
        g.set_bad(color(c.bad));
        g.set_bad_soft(color(c.bad_soft));
        g.set_menu(color(c.menu));
        g.set_lift(color(c.lift));
        let [off, on] = theme::orbs(&c);
        g.set_orb_fill(color(off.fill));
        g.set_orb_line(color(off.line).with_alpha(if c.dark { 0.48 } else { 0.45 }));
        g.set_orb_icon(color(off.icon));
        g.set_orb_fill_on(color(on.fill));
        g.set_orb_line_on(color(on.line));
        g.set_orb_icon_on(color(on.icon));
        g.set_section(if theme::fluent() { 4.0 } else { look.1 as f32 });
        g.set_divider(look.2 != "none");
        w.global::<Palette>().set_color_scheme(if c.dark {
            slint::language::ColorScheme::Dark
        } else {
            slint::language::ColorScheme::Light
        });
        self.look = Some(look);
        self.tint(w);
    }

    #[cfg(windows)]
    fn tint(&self, w: &Main) {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Some((c, ..)) = self.look else { return };
        w.window().with_winit_window(|x| {
            if let Ok(RawWindowHandle::Win32(h)) = x.window_handle().map(|h| h.as_raw()) {
                platform::titlebar(h.hwnd.get(), c.dark, c.bg);
            }
        });
    }

    #[cfg(not(windows))]
    fn tint(&self, w: &Main) {
        let Some((c, ..)) = &self.look else { return };
        let theme = if c.dark { winit::window::Theme::Dark } else { winit::window::Theme::Light };
        w.window().with_winit_window(|x| x.set_theme(Some(theme)));
    }

    fn fill(&mut self, app: &App, w: &Main, bits: u32) {
        let s = w.global::<S>();
        let any = |mask: u32| bits & mask != 0;
        if any(THEME | SETTINGS) {
            self.paint(app, w);
        }
        if any(NAV | SUBS | SETTINGS | ENTRY) {
            let intro = home::intro(app);
            s.set_intro(intro);
            s.set_intro_back(app.adding && !app.subs.is_empty());
            s.set_intro_hwid(!app.hwid_retry.is_empty());
            s.set_nav(app.nav.as_str().into());
            s.set_picking(app.entry_pick);
        }
        s.set_intro_busy(app.busy());
        s.set_busy(app.busy());
        if any(NOTICE) {
            s.set_notice(app.notice.as_str().into());
        }
        let home = any(CONN | SUBS | SERVERS | SETTINGS | PINGS | ENTRY | AUTO | NAV);
        if home {
            home::fill(app, self, &s);
            let watch = app.phase == Phase::On && app.since > 0 && self.home_shown(app);
            match (watch, self.second.active()) {
                (true, false) => self.second.every(1000, tick),
                (false, true) => self.second.stop(),
                _ => {}
            }
        }
        if home || any(STATS) {
            self.clock(app, &s);
            s.set_got(fmt::bytes(app.download).into());
            s.set_sent(fmt::bytes(app.upload).into());
        }
        if home && (self.home_shown(app) || app.nav == "servers") {
            self.servers(app, &s);
        }
        if any(!(STATS | LOG | NOTICE)) {
            self.page(app, &s);
        }
        if any(LOG | NAV | SETTINGS) && app.nav == "log" {
            self.log(app, &s);
        }
        if bits != STATS {
            self.dialog(app, &s);
        }
    }

    fn home_shown(&self, app: &App) -> bool {
        !home::intro(app) && !app.entry_pick && (app.nav == "home" || (self.split && app.nav == "servers"))
    }

    fn clock(&mut self, app: &App, s: &S) {
        if app.phase == Phase::On && app.since > 0 {
            s.set_clock(fmt::uptime(app.since).into());
        }
    }

    pub fn pic(&mut self, flag: &str) -> Image {
        self.pics.flag(flag)
    }

    pub fn cell(&mut self, c: &C) -> Cell {
        cell_of(&mut self.pics, c)
    }

    fn servers(&mut self, app: &App, s: &S) {
        let current = app.current_id();
        if !app.pinging {
            self.frozen = None;
        } else if self.frozen.as_ref().is_none_or(|f| f.0 != current) {
            self.frozen = Some((current, app.pings.clone()));
        }
        let order = format!("{}/{}", app.settings.sort, app.pinging && app.settings.sort == "ping");
        if order != self.order {
            self.stamp += !self.order.is_empty() as i32;
            self.order = order;
            s.set_stamp(self.stamp);
        }
        let mut strips = list::strips(app, self);
        s.set_empty(strips.is_empty());
        if !strips.is_empty() && !self.all && !app.entry_pick {
            strips.push(St { kind: "tail", ..Default::default() });
        }
        let Ui { models, pics, .. } = self;
        models.strips.set(strips, St::same, |x, was| strip_of(pics, x, was));
        let current = if app.entry_pick { app.entry_sub.clone() } else { app.current_id() };
        let all = self.all && !app.entry_pick;
        let subs = app.subs.iter().map(|x| O { on: !all && x.id == current, ..crate::rows::opt(x.id.as_str(), x.name()) }).collect();
        self.models.subs.set(subs, |a, b| a.id == b.id, |o, _| opt_of(o));
        s.set_all(all);
        s.set_tab(if all { -1 } else { app.subs.iter().position(|x| x.id == current).map_or(0, |i| i as i32) });
        s.set_sort(["default", "ping", "name"].iter().position(|k| *k == app.settings.sort).unwrap_or(0) as i32);
        s.set_wide_cells(app.settings.grid == "1x1");
        s.set_list_title(if app.entry_pick { t("Вход цепочки", "Chain entry") } else { t("Серверы", "Servers") }.into());
        let left = app.waiting.len();
        self.ping_total = if app.pinging { self.ping_total.max(left) } else { 0 };
        s.set_pinging(app.pinging);
        s.set_ping_done(if self.ping_total > 0 { (self.ping_total - left) as f32 / self.ping_total as f32 } else { 0.0 });
    }

    fn page(&mut self, app: &App, s: &S) {
        let key = format!("{}/{}", app.nav, app.settings_page);
        if key != self.page_key {
            if self.page_key.starts_with("settings/") && app.nav == "settings" {
                self.models.page.clear();
            }
            self.page_key = key;
            self.sweep.once(SWEEP_MS, sweep);
        }
        let Ui { models, pics, .. } = self;
        let mut leaving = false;
        match app.nav.as_str() {
            "settings" => {
                let list = pages::sections();
                let open = if app.settings_page.is_empty() { "Network" } else { &app.settings_page };
                let sections = list.iter().map(|x| crate::rows::item(x.0, x.1, x.2.clone()).on(x.0 == open)).collect();
                models.sections.set(sections, |a, b| a.id == b.id, |o, _| opt_of(o));
                s.set_section(app.settings_page.as_str().into());
                s.set_page_title(list.iter().find(|x| x.0 == open).map(|x| x.2.clone()).unwrap_or_default().into());
                leaving |= page_into(&mut models.page, pics, pages::rows(app, &self.auto_transports, open));
                rows_into(&mut models.menu, pics, pages::menu(self.compact));
            }
            "routes" => {
                let p = &self.pane;
                leaving |= page_into(&mut models.routes, pics, p.list(app, self.split));
                let tabs = p.tabs(app);
                s.set_tabs_at(tabs.iter().position(|o| o.on).map_or(0, |i| i as i32));
                models.tabs.set(tabs, |a, b| a.id == b.id, |o, _| opt_of(o));
                s.set_pane_open(p.view != View::List);
                s.set_pane_back(routes::has_back(app, p, self.split));
                s.set_pane_long(p.view != View::Route);
                s.set_pane_title(p.title().into());
                s.set_pane_hint(p.hint().into());
                s.set_pane_query(p.query.as_str().into());
                models.tools.set(p.tools(app), |a, b| a.id == b.id, |o, _| opt_of(o));
                rows_into(&mut models.bar, pics, p.bar());
                if p.key != self.pane_key {
                    models.pane.clear();
                    self.pane_key = p.key;
                    s.set_pane_key(p.key);
                }
                leaving |= page_into(&mut models.pane, pics, p.rows(app));
            }
            _ => {}
        }
        if leaving && !self.sweep.active() {
            self.sweep.once(SWEEP_MS, sweep);
        }
    }

    fn mono(&self) {
        if let Some(w) = &self.win {
            w.global::<Theme>().set_mono(platform::mono().into());
        }
    }

    fn log(&mut self, app: &App, s: &S) {
        self.mono();
        let l = &app.log;
        let lines = l.shown.clone();
        s.set_log_empty(lines.is_empty());
        s.set_log_count(if l.total() == 0 { t("Пусто", "Empty") } else { t("Ничего не нашлось", "Nothing found") }.into());
        let bad = |x: &logs::Line| Line {
            time: x.time.as_str().into(),
            level: x.level.as_str().into(),
            text: SharedString::from(if x.tag.is_empty() { x.text.clone() } else { format!("{}: {}", x.tag, x.text) }),
            tone: match x.level.as_str() {
                "ERROR" => 3,
                "WARN" => 2,
                "INFO" => 4,
                _ => 0,
            },
        };
        self.models.log.set(lines, |a, b| a == b, |x, _| bad(x));
        let count = |n: usize| if n > 0 { format!(" · {n}") } else { String::new() };
        let levels = [
            ("", t("Все", "All")),
            ("info", t("Инфо", "Info")),
            ("warn", t("Предупреждения", "Warnings") + &count(l.warnings)),
            ("error", t("Ошибки", "Errors") + &count(l.errors)),
        ];
        let levels = levels.into_iter().map(|(k, n)| crate::rows::opt(k, n).on(l.level == k)).collect();
        self.models.levels.set(levels, |a, b| a.id == b.id, |o, _| opt_of(o));
        s.set_log_paused(l.paused);
        s.set_log_verbose(app.settings.debug_log);
    }

    fn dialog(&mut self, app: &App, s: &S) {
        let Some((key, d)) = app.dialogs.top() else {
            if self.dialog_key != 0 {
                self.dialog_key = 0;
                s.set_dialog(false);
                self.sweep.once(SWEEP_MS, sweep);
            }
            return;
        };
        if key != self.dialog_key {
            self.models.dialog.clear();
            self.models.buttons.clear();
            self.mono();
            if let Some(w) = &self.win {
                w.invoke_rest();
            }
        }
        let h = d.head(app);
        s.set_dialog_title(h.title.into());
        s.set_dialog_sub(h.sub.into());
        s.set_dialog_icon(crate::icons::icon(h.icon).into());
        s.set_dialog_width(h.width as f32);
        s.set_dialog_tall(h.tall);
        s.set_dialog_busy(h.busy);
        let Ui { models, pics, .. } = self;
        if page_into(&mut models.dialog, pics, d.rows(app)) && !self.sweep.active() {
            self.sweep.once(SWEEP_MS, sweep);
        }
        models.buttons.set(d.buttons(app), |a, b| a.id == b.id, |o, _| opt_of(o));
        if key != self.dialog_key {
            self.dialog_key = key;
            s.set_dialog_key(key);
            s.set_dialog(true);
        }
    }

    fn forget(&mut self) {
        if let Some(w) = self.win.take() {
            let _ = w.hide();
        }
        self.models = Models::default();
        self.pics = Pics::default();
        self.look = None;
        self.page_key.clear();
        self.dialog_key = 0;
        self.stale = ALL;
    }
}

fn sweep(app: &mut App) {
    let m = &mut app.ui.models;
    for feed in [&mut m.page, &mut m.routes, &mut m.pane, &mut m.dialog] {
        feed.settle();
    }
    if app.nav != "settings" {
        m.page.clear();
        m.menu.clear();
    }
    if app.nav != "routes" {
        m.routes.clear();
        m.pane.clear();
    }
    if app.nav != "log" {
        m.log.clear();
    }
    if app.dialogs.top().is_none() {
        m.dialog.clear();
        m.buttons.clear();
    }
}

fn tick(app: &mut App) {
    let mut ui = std::mem::take(&mut app.ui);
    if let Some(w) = ui.win.as_ref().filter(|_| app.visible).map(|w| w.clone_strong()) {
        ui.clock(app, &w.global::<S>());
    }
    app.ui = ui;
}

pub fn sync(app: &mut App, bits: u32) {
    if bits & (NAV | CONN | SUBS | ENTRY) != 0 {
        refresh_watchers(app);
    }
    app.ui.stale |= bits;
    if app.ui.stale == 0 || !app.visible {
        return;
    }
    let Some(w) = app.ui.win.as_ref().map(|w| w.clone_strong()) else { return };
    let mut ui = std::mem::take(&mut app.ui);
    let bits = std::mem::take(&mut ui.stale);
    ui.fill(app, &w, bits);
    app.ui = ui;
}

fn refresh_watchers(app: &mut App) {
    let shown = app.visible && app.ui.win.is_some();
    let stats = shown && app.phase == Phase::On && app.ui.home_shown(app);
    app.set_stats(stats);
    let log = shown && app.nav == "log";
    if log && !app.ui.log_tick.active() {
        app.log.poll();
        app.dirty |= LOG;
        app.ui.log_tick.every(LOG_MS, |app| {
            if app.log.poll() {
                app.mark(LOG);
            }
        });
        rt::later(0, |app| app.mark(LOG));
    } else if !log && app.ui.log_tick.active() {
        app.ui.log_tick.stop();
        app.log.forget();
    }
    let flows = shown && app.nav == "routes" && app.ui.pane.view == View::Flows && app.phase == Phase::On;
    if flows && !app.ui.flow_tick.active() {
        routes::poll(app);
        app.ui.flow_tick.every(FLOW_MS, routes::poll);
    } else if !flows {
        app.ui.flow_tick.stop();
    }
}

pub fn backend() -> Result<(), String> {
    let made = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into());
    #[cfg(target_os = "linux")]
    let made = made.with_winit_window_attributes_hook(|a| {
        use winit::platform::wayland::WindowAttributesExtWayland;
        use winit::platform::x11::WindowAttributesExtX11;
        let a = WindowAttributesExtWayland::with_name(a, "rynet", "rynet");
        WindowAttributesExtX11::with_name(a, "rynet", "rynet")
    });
    made.select().map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    order_fonts();
    Ok(())
}

#[cfg(target_os = "linux")]
fn order_fonts() {
    use fontique::GenericFamily::{Emoji, SystemUi};
    use slint::fontique_012::{fontique, shared_collection};
    let mut fonts = shared_collection();
    let mut chain: Vec<_> = fonts.generic_families(SystemUi).collect();
    let emoji = fonts.generic_families(Emoji).next();
    if let Some(emoji) = emoji {
        chain.retain(|x| *x != emoji);
        chain.insert(chain.len().min(1), emoji);
        fonts.set_generic_families(SystemUi, chain.iter().copied());
    }
    std::thread::spawn(move || {
        fonts.family_by_name(platform::mono());
        for id in chain.into_iter().take(2) {
            fonts.family(id);
        }
    });
}

fn override_size() -> Option<(f32, f32)> {
    let v = std::env::var("RYNET_SIZE").ok()?;
    let (w, h) = v.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

fn rescale(app: &App, w: &Main) -> f32 {
    let system = w.window().with_winit_window(|x| x.scale_factor() as f32).unwrap_or(1.0);
    let own = app.settings.ui_scale;
    let k = if own > 0 { system * own as f32 / 100.0 } else { system };
    if (w.window().scale_factor() - k).abs() > 0.001 {
        let _ = w.window().dispatch_event_with_result(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: k });
        if let Some(size) = w.window().with_winit_window(|x| x.inner_size()) {
            let size = slint::PhysicalSize::new(size.width, size.height).to_logical(k);
            let _ = w.window().dispatch_event_with_result(slint::platform::WindowEvent::Resized { size });
        }
    }
    k
}

pub fn scale(app: &mut App) {
    let Some(w) = app.ui.win.as_ref().map(|w| w.clone_strong()) else { return };
    let k = rescale(app, &w);
    if app.ui.pics.scale != k {
        app.ui.pics = Pics { scale: k, ..Default::default() };
        app.ui.models.strips.clear();
        app.ui.page_key.clear();
        app.mark(ALL);
    }
}

fn build(app: &mut App) -> Option<Main> {
    let w = match Main::new() {
        Ok(w) => w,
        Err(e) => {
            eprintln!("window: {e}");
            return None;
        }
    };
    w.global::<L>().set_ru(ru());
    w.global::<Theme>().set_fluent(theme::fluent());
    w.global::<Icons>().set_speed(icons::icon("speed").into());
    if let Some(f) = icons::system() {
        w.global::<Theme>().set_glyphs(f.into());
        w.global::<Icons>().set_system(true);
    }
    if let Some(f) = icons::text() {
        w.global::<Theme>().set_words(f.into());
    }
    w.global::<Art>().on_wave(|phase, size| art::wave(phase as f64, size as f64).into());
    w.global::<Art>().on_letters(|text| {
        let all: Vec<SharedString> = text.chars().map(|c| c.to_string().into()).collect();
        Rc::new(VecModel::from(all)).into()
    });
    w.global::<Art>().on_solid(|glyph| match icons::solid(&glyph) {
        Some((text, own)) => Solid { text: text.into(), own },
        None => Solid { text: glyph, own: false },
    });
    w.global::<Art>().on_service(|key| SERVICES.iter().find(|s| s.0 == key.as_str()).map_or("", |s| s.1).into());
    w.global::<Art>().on_dots(|w, h, full, inset, x, y, core, scale, accent, bg, dark, shown, wave| {
        let rgb = |c: Color| [c.red(), c.green(), c.blue()];
        art::sky(&art::Field { w, h, full, inset, x, y, core, scale, accent: rgb(accent), bg: rgb(bg), dark }, shown, wave)
    });
    let s = w.global::<S>();
    let m = &app.ui.models;
    s.set_strips(m.strips.rc());
    s.set_subs(m.subs.rc());
    s.set_sections(m.sections.rc());
    s.set_pane_tools(m.tools.rc());
    s.set_page(m.page.rc());
    s.set_menu(m.menu.rc());
    s.set_routes(m.routes.rc());
    s.set_tabs(m.tabs.rc());
    s.set_pane(m.pane.rc());
    s.set_bar(m.bar.rc());
    s.set_log(m.log.rc());
    s.set_log_levels(m.levels.rc());
    s.set_dialog_rows(m.dialog.rc());
    s.set_dialog_buttons(m.buttons.rc());
    s.set_query(app.ui.query.as_str().into());
    s.on_act(|id, v| {
        let (id, v) = (id.to_string(), v.to_string());
        rt::with(move |app| acts::act(app, &id, &v));
    });
    s.on_ask(|id, x, y| {
        let id = id.to_string();
        rt::with(move |app| acts::ask(app, &id, x, y));
    });
    app.ui.compact = w.get_compact();
    app.ui.split = w.get_split();
    w.window().on_close_requested(|| {
        rt::with(|app| if app.tray.available { hide(app) } else { crate::quit() });
        CloseRequestResponse::KeepWindowShown
    });
    w.window().on_winit_window_event(|_, e| {
        use winit::event::WindowEvent as E;
        match e {
            E::Focused(on) => {
                let on = *on;
                rt::with(move |app| {
                    app.focused = on;
                    if on {
                        see(app, true);
                    }
                });
            }
            E::Occluded(on) => {
                let on = !*on;
                rt::with(move |app| see(app, on));
            }
            E::Resized(size) => {
                let on = size.width > 0 && size.height > 0;
                rt::with(move |app| {
                    see(app, on);
                    if on {
                        app.ui.size_tick.once(800, remember);
                    }
                });
            }
            E::ScaleFactorChanged { .. } => rt::later(0, scale),
            _ => {}
        }
        slint::winit_030::EventResult::Propagate
    });
    let saved = store::window();
    let (mut width, mut height) = saved.map_or((1100.0, 720.0), |(w, h, _)| (w as f32, h as f32));
    if let Some((a, b)) = override_size() {
        (width, height) = (a, b);
    }
    w.window().set_size(LogicalSize::new(width, height));
    if saved.is_some_and(|x| x.2) && override_size().is_none() {
        w.window().set_maximized(true);
    }
    Some(w)
}

fn see(app: &mut App, on: bool) {
    if app.visible == on || app.ui.win.is_none() {
        return;
    }
    app.visible = on;
    app.mark(NAV);
}

fn remember(app: &mut App) {
    let Some(w) = &app.ui.win else { return };
    if override_size().is_some() || w.window().is_minimized() {
        return;
    }
    let max = w.window().is_maximized();
    let size = w.window().size().to_logical(w.window().scale_factor());
    if size.width >= 300.0 && size.height >= 300.0 {
        let old = store::window();
        let (a, b) = if max { old.map_or((1100, 720), |o| (o.0, o.1)) } else { (size.width.round() as i64, size.height.round() as i64) };
        if old != Some((a, b, max)) {
            store::save_window(a, b, max);
        }
    }
}

pub fn show(app: &mut App) {
    app.ui.drop.stop();
    let fresh = app.ui.win.is_none();
    if fresh {
        app.ui.win = build(app);
        app.ui.stale = ALL;
    }
    let Some(w) = app.ui.win.as_ref().map(|w| w.clone_strong()) else { return };
    app.visible = true;
    app.ui.pics.scale = w.window().scale_factor();
    sync(app, NAV);
    let _ = w.show();
    w.window().set_minimized(false);
    w.window().with_winit_window(|x| x.focus_window());
    app.ui.tint(&w);
    rt::later(0, scale);
    let every = if platform::WINDOWS { 15_000 } else { 4_000 };
    app.ui.theme_tick.every(every, |_| recheck_theme());
}

pub fn recheck_theme() {
    rt::spawn(theme::system, |app, sys| {
        if app.ui.sys != Some(sys) {
            app.ui.sys = Some(sys);
            app.mark(THEME);
        }
    });
}

pub fn hide(app: &mut App) {
    let Some(w) = app.ui.win.as_ref().map(|w| w.clone_strong()) else { return };
    let _ = w.hide();
    app.visible = false;
    app.focused = false;
    app.mark(NAV);
    app.ui.theme_tick.stop();
    app.ui.second.stop();
    app.ui.drop.once(KEEP_MS, |app| {
        app.ui.forget();
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        unsafe {
            libc::malloc_trim(0);
        }
    });
}
