use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use slint::winit_030::{WinitWindowAccessor, winit};
use slint::{
    CloseRequestResponse, Color, ComponentHandle, Image, LogicalSize, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel,
};

use crate::acts;
use crate::app::*;
use crate::list::{self, C, St};
use crate::model::{HOME_BGS, Ping};
use crate::routes::{self, Pane, View};
use crate::rows::{O, R, joined};
use crate::rt::{self, Alarm};
use crate::theme::{self, Colors, System};
use crate::util::*;
use crate::{art, fmt, home, icons, logs, pages, platform, store};

slint::include_modules!();

static FLAGS: &[(&str, &[u8])] = &include!(concat!(env!("OUT_DIR"), "/flags.rs"));
static SERVICES: &[(&str, &str)] = &include!(concat!(env!("OUT_DIR"), "/services.rs"));
pub const KEEP_MS: u64 = 30_000;
const LOG_MS: u64 = 700;
const FLOW_MS: u64 = 1500;
const USAGE_MS: u64 = 2000;
const SWEEP_MS: u64 = 400;
const CUT_MS: u64 = 100;
const WAY: &str = "\u{3}";
const HOLDS: [&str; 11] = ["field", "area", "secret", "check", "radio", "seg", "pick", "tiles", "grounds", "hue", "swatches"];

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
    pub fn rc(&self) -> ModelRc<M> {
        self.model.clone().into()
    }

    pub fn clear(&mut self) {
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

    pub fn set(&mut self, next: Vec<S>, same: impl Fn(&S, &S) -> bool, make: impl FnMut(&S, Option<(&S, M)>) -> M) {
        self.fold(next, same, make, None);
    }

    pub fn turn(&mut self, next: Vec<S>, same: impl Fn(&S, &S) -> bool, mut make: impl FnMut(&S) -> M) {
        if self.seen.len() != next.len() || !next.iter().all(|x| self.seen.iter().any(|y| same(x, y))) {
            return self.set(next, same, |x, _| make(x));
        }
        for (i, x) in next.iter().enumerate().filter(|(i, x)| self.seen[*i] != **x) {
            self.model.set_row_data(i, make(x));
        }
        self.seen = next;
    }

    fn fold(
        &mut self,
        next: Vec<S>,
        same: impl Fn(&S, &S) -> bool,
        mut make: impl FnMut(&S, Option<(&S, M)>) -> M,
        leave: Option<(fn(&mut M), fn(&mut M, Option<M>, i32))>,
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
                let mut m = make(x, None);
                if let (Some((_, hop)), Some(was)) = (leave, old.iter().position(|y| same(x, y))) {
                    hop(&mut m, self.model.row_data(head + i), was as i32 - i as i32);
                }
                self.model.set_row_data(head + i, m);
            }
            self.seen = next;
            return;
        }
        self.leaving = head..a - tail;
        match leave {
            Some((leave, _)) if head + tail == b => {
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

impl Feed<R, Row> {
    fn shuffle(&mut self, next: Vec<R>, mut make: impl FnMut(&R, Option<(&R, Row)>) -> Row) {
        if self.seen == next {
            return;
        }
        self.settle();
        let same = |a: &R, b: &R| a.kind == b.kind && before(&a.id, WAY) == before(&b.id, WAY);
        let from: Vec<Option<usize>> = next.iter().map(|x| self.seen.iter().position(|y| same(x, y))).collect();
        let glide = from.iter().flatten().count() > 1;
        let left: Vec<usize> = (0..self.seen.len()).filter(|i| from.contains(&Some(*i))).collect();
        let kept: Vec<usize> = from.iter().flatten().copied().collect();
        let moves: Vec<i32> = kept.iter().enumerate().map(|(i, was)| left.binary_search(was).unwrap_or(i) as i32 - i as i32).collect();
        let (up, down) = (moves.iter().max().copied().unwrap_or(0), moves.iter().min().copied().unwrap_or(0));
        let climber = moves.iter().position(|m| up > 0 && up >= -down && *m == up).map(|i| kept[i]);
        let old: Vec<Row> = self.model.iter().collect();
        while self.model.row_count() > next.len() {
            self.model.remove(self.model.row_count() - 1);
        }
        for (i, x) in next.iter().enumerate() {
            let turn = old.get(i).map_or(0, |m| m.turn);
            let mut m = match from[i].filter(|_| from[i] == Some(i)) {
                Some(_) if self.seen[i] == *x => continue,
                Some(_) => make(x, Some((&self.seen[i], old[i].clone()))),
                None => make(x, None),
            };
            (m.turn, m.hop, m.up) = (turn, 0, false);
            if x.kind == "flow" && glide && from[i] != Some(i) {
                m.turn += 1;
                m.fresh = from[i].is_none();
                m.hop = from[i].map_or(0, |was| was as i32 - i as i32);
                m.up = from[i].is_some() && from[i] == climber;
            }
            if i < self.model.row_count() { self.model.set_row_data(i, m) } else { self.model.push(m) }
        }
        self.seen = next;
    }
}

#[derive(Default)]
pub struct Pics {
    pub scale: f32,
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

pub fn flag_file(emoji: &str) -> Option<&'static [u8]> {
    let code = fmt::country_of(emoji);
    FLAGS.binary_search_by(|(n, _)| (*n).cmp(code.as_str())).ok().map(|i| FLAGS[i].1)
}

impl Pics {
    pub fn flag(&mut self, emoji: &str) -> Image {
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
        let made = flag_file(emoji).and_then(|f| image::load_from_memory(f).ok()).map(|i| {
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

pub fn color(rgb: u32) -> Color {
    Color::from_argb_encoded(0xff00_0000 | rgb)
}

pub fn opt_of(o: &O) -> Opt {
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
        fill: o.fill,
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
        _ if matches!(r.kind, "server" | "entry") && !theme::fluent() => pics.sized(&r.flag, 32),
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
        nest: r.nest,
        open: r.open,
        gone: false,
        hop: 0,
        turn: 0,
        up: false,
        fresh: false,
        opts,
    }
}

pub fn cell_of(pics: &mut Pics, c: &C) -> Cell {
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

pub fn strip_of(pics: &mut Pics, s: &St, was: Option<(&St, Strip)>) -> Strip {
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

fn hop(m: &mut Row, was: Option<Row>, by: i32) {
    if m.kind == "entry" && by.abs() == 1 {
        m.hop = by;
        m.turn = was.map_or(0, |w| w.turn) + 1;
    }
}

fn page_into(feed: &mut Feed<R, Row>, pics: &mut Pics, rows: Vec<R>) -> bool {
    feed.fold(joined(rows), |a, b| a.kind == b.kind && a.id == b.id, |r, was| row_of(pics, r, was), Some((|m| m.gone = true, hop)));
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
    pub brief: bool,
    wide: bool,
    pub query: String,
    pub all: bool,
    pub arranging: bool,
    pub every_waits: usize,
    pub alert_hidden: String,
    pub pane: Pane,
    pub pane_wait: Alarm,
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
    usage_tick: Alarm,
    size_tick: Alarm,
    theme_tick: Alarm,
    sweep: Alarm,
    cut: Alarm,
    clip: RefCell<Option<arboard::Clipboard>>,
    #[cfg(target_os = "macos")]
    pub native: crate::native::State,
}

#[cfg(target_os = "macos")]
pub fn service(key: &'static str) -> &'static str {
    SERVICES.iter().find(|s| s.0 == key).map_or(key, |s| s.1)
}

pub fn dye(c: &Colors, g: &Theme, p: &Palette) {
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
    let [off, on] = theme::orbs(c);
    g.set_orb_fill(color(off.fill));
    g.set_orb_line(color(off.line).with_alpha(if c.dark { 0.48 } else { 0.45 }));
    g.set_orb_icon(color(off.icon));
    g.set_orb_fill_on(color(on.fill));
    g.set_orb_line_on(color(on.line));
    g.set_orb_icon_on(color(on.icon));
    p.set_color_scheme(if c.dark { slint::language::ColorScheme::Dark } else { slint::language::ColorScheme::Light });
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
            None if cfg!(target_os = "macos") => {
                let mut c = self.clip.borrow_mut();
                if c.is_none() {
                    *c = arboard::Clipboard::new().ok();
                }
                c.as_mut().and_then(|c| c.get_text().ok()).unwrap_or_default().trim().to_string()
            }
            None => String::new(),
        }
    }

    fn drawn(&self) -> bool {
        #[cfg(target_os = "macos")]
        if self.native.open {
            return true;
        }
        self.win.is_some()
    }

    pub fn rest(&self) {
        if let Some(w) = &self.win {
            w.invoke_rest();
        }
    }

    pub fn leave(&self) {
        if let Some(w) = &self.win {
            w.invoke_leave();
        }
    }

    pub fn held(&self) -> bool {
        self.win.as_ref().is_some_and(|w| w.global::<Pop>().get_open() || w.global::<S>().get_pane_moving())
    }

    pub fn narrow(&self) -> bool {
        self.win.as_ref().is_some_and(Main::get_narrow)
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
        p.set_over(false);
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
        if self.look.is_some() {
            g.set_cut(true);
            self.cut.once(CUT_MS, |app| app.ui.uncut());
        }
        dye(&c, &g, &w.global::<Palette>());
        g.set_section(if theme::fluent() { 4.0 } else { look.1 as f32 });
        g.set_divider(look.2 != "none");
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
        w.window().with_winit_window(|x| {
            x.set_theme(Some(theme));
            #[cfg(target_os = "macos")]
            {
                use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
                if let Ok(RawWindowHandle::AppKit(h)) = x.window_handle().map(|h| h.as_raw()) {
                    platform::titlebar(h.ns_view.as_ptr(), c.bg);
                }
            }
        });
    }

    fn fill(&mut self, app: &App, w: &Main, bits: u32) {
        let s = w.global::<S>();
        let any = |mask: u32| bits & mask != 0;
        if any(THEME | SETTINGS) {
            self.paint(app, w);
            s.set_ground(HOME_BGS.iter().position(|k| *k == app.settings.home_bg).unwrap_or(0) as i32);
        }
        if any(NAV | SUBS | SETTINGS | ENTRY) {
            let intro = home::intro(app);
            s.set_intro(intro);
            s.set_intro_back(app.adding && !app.subs.is_empty());
            s.set_intro_hwid(!app.hwid_retry.is_empty());
            s.set_intro_link(app.intro_link.as_str().into());
            s.set_intro_error(app.add_error.as_str().into());
            s.set_nav(app.nav.as_str().into());
            s.set_picking(app.entry_pick);
        }
        s.set_intro_busy(app.busy());
        s.set_busy(app.busy());
        s.set_arranging(self.arranging && app.subs.len() > 1);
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

    pub fn lend(&self, s: &S) {
        s.set_strips(self.models.strips.rc());
        s.set_subs(self.models.subs.rc());
    }

    pub fn line(&self) -> f32 {
        match (theme::fluent(), self.wide) {
            (true, false) => 48.0,
            (true, true) => 56.0,
            (false, false) => 58.0,
            (false, true) => 66.0,
        }
    }

    pub fn tall(&self, upto: impl Fn(&St) -> bool) -> f32 {
        let cells = self.line();
        let one = |s: &St| match s.kind {
            "head" => if s.note.is_empty() { 38.0 } else { 56.0 },
            "note" => 34.0,
            "tail" => 0.0,
            _ => cells,
        };
        self.models.strips.seen.iter().take_while(|s| !upto(s)).map(one).sum()
    }

    pub fn clock(&mut self, app: &App, s: &S) {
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

    pub fn servers(&mut self, app: &App, s: &S) {
        let current = app.listed();
        if !app.pinging {
            self.frozen = None;
        } else if self.frozen.as_ref().is_none_or(|f| f.0 != current) {
            self.frozen = Some((current.clone(), app.pings_of(&current).clone()));
        }
        let order = format!("{}/{}", app.settings.sort, app.pinging && app.settings.sort == "ping");
        if order != self.order {
            self.stamp += !self.order.is_empty() as i32;
            self.order = order;
            s.set_stamp(self.stamp);
        }
        let mut strips = list::strips(app, self);
        if self.brief && strips.iter().filter(|x| x.kind == "head").count() == 1 {
            strips.retain(|x| x.kind != "head" || !x.note.is_empty());
        }
        let reading = if app.peeked() { !app.every.contains_key(&app.peek) } else { app.reading && !app.entry_pick };
        s.set_empty(strips.is_empty() && !reading);
        if !strips.is_empty() && (!self.all || app.entry_pick) {
            strips.push(St { kind: "tail", ..Default::default() });
        }
        let Ui { models, pics, .. } = self;
        models.strips.set(strips, St::same, |x, was| strip_of(pics, x, was));
        let all = self.all && !app.entry_pick;
        let subs = app.subs.iter().map(|x| O { on: !all && x.id == current, ..crate::rows::opt(x.id.as_str(), x.name()) }).collect();
        self.models.subs.turn(subs, |a, b| a.id == b.id, opt_of);
        s.set_all(all);
        s.set_shown(if all { "" } else { current.as_str() }.into());
        s.set_tab(if all { -1 } else { app.subs.iter().position(|x| x.id == current).map_or(0, |i| i as i32) });
        s.set_sort(["default", "ping", "name"].iter().position(|k| *k == app.settings.sort).unwrap_or(0) as i32);
        self.wide = app.settings.grid == "1x1";
        s.set_wide_cells(self.wide);
        s.set_list_title(if app.entry_pick { t("Вход цепочки", "Chain entry") } else { t("Серверы", "Servers") }.into());
        let left = app.waiting.len();
        self.ping_total = if app.pinging { self.ping_total.max(left) } else { 0 };
        s.set_pinging(app.pinging);
        s.set_ping_done(if self.ping_total > 0 { (self.ping_total - left) as f32 / self.ping_total as f32 } else { 0.0 });
    }

    fn page(&mut self, app: &App, s: &S) {
        let key = format!("{}/{}", app.nav, app.settings_page);
        if key != self.page_key {
            if let Some(was) = self.page_key.strip_prefix("settings/").filter(|_| app.nav == "settings") {
                self.models.page.clear();
                s.set_page_way((pages::depth(&app.settings_page) - pages::depth(was)).signum());
            }
            s.set_page_trail(opts_of(&pages::trail(app, &app.settings_page)));
            self.page_key = key;
            self.sweep.once(SWEEP_MS, sweep);
        }
        let Ui { models, pics, .. } = self;
        let mut leaving = false;
        match app.nav.as_str() {
            "settings" => {
                let list = pages::sections();
                let open = if app.settings_page.is_empty() { "Network" } else { &app.settings_page };
                let lit = pages::root(open);
                let sections = list.iter().map(|x| crate::rows::item(x.0, x.1, x.2.clone()).on(x.0 == lit)).collect();
                models.sections.set(sections, |a, b| a.id == b.id, |o, _| opt_of(o));
                s.set_page_deep(lit != open);
                s.set_section(app.settings_page.as_str().into());
                s.set_page_title(pages::title(app, open).into());
                leaving |= page_into(&mut models.page, pics, pages::rows(app, &app.auto_transports, open));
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
                rows_into(&mut models.bar, pics, p.bar());
                if p.key != self.pane_key {
                    models.pane.clear();
                    models.tools.clear();
                    self.pane_key = p.key;
                    s.set_pane_key(p.key);
                }
                models.tools.set(p.tools(app), |a, b| a.id == b.id, |o, _| opt_of(o));
                if p.view == View::Flows {
                    models.pane.shuffle(joined(p.rows(app)), |r, was| row_of(pics, r, was));
                } else {
                    leaving |= page_into(&mut models.pane, pics, p.rows(app));
                }
            }
            _ => {}
        }
        if leaving && !self.sweep.active() {
            self.sweep.once(SWEEP_MS, sweep);
        }
    }

    fn uncut(&self) {
        if let Some(w) = &self.win {
            w.global::<Theme>().set_cut(false);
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
        let none = match l.level.as_str() {
            _ if l.total() == 0 => t("Записей пока нет", "No log entries yet"),
            "error" if l.errors == 0 => t("Ошибок нет", "No errors"),
            _ => t("Ничего не найдено", "Nothing found"),
        };
        s.set_log_count(none.into());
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
    }

    fn dialog(&mut self, app: &App, s: &S) {
        let Some((key, d)) = app.dialogs.top() else {
            if self.dialog_key != 0 {
                self.dialog_key = 0;
                s.set_dialog(false);
                if let Some(w) = &self.win {
                    w.invoke_back();
                }
                self.sweep.once(SWEEP_MS, sweep);
            }
            return;
        };
        if key != self.dialog_key {
            self.models.dialog.clear();
            self.models.buttons.clear();
            self.mono();
        }
        let h = d.head(app);
        if key != self.dialog_key || h.title != s.get_dialog_title().as_str() {
            s.set_dialog_key(s.get_dialog_key() + 1);
        }
        s.set_dialog_title(h.title.into());
        s.set_dialog_sub(h.sub.into());
        s.set_dialog_icon(crate::icons::icon(h.icon).into());
        s.set_dialog_width(h.width as f32);
        s.set_dialog_tall(h.tall);
        s.set_dialog_busy(h.busy);
        let Ui { models, pics, .. } = self;
        let rows = d.rows(app);
        s.set_dialog_holds(rows.iter().any(|r| HOLDS.contains(&r.kind)));
        if page_into(&mut models.dialog, pics, rows) && !self.sweep.active() {
            self.sweep.once(SWEEP_MS, sweep);
        }
        models.buttons.set(d.buttons(app), |a, b| a.id == b.id, |o, _| opt_of(o));
        if key != self.dialog_key {
            self.dialog_key = key;
            s.set_dialog(true);
            self.rest();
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
    #[cfg(target_os = "macos")]
    if app.mini.open && !(app.visible && app.ui.native.open) {
        crate::native::sync(app, bits);
    }
    crate::mini::sync(app, bits);
    app.ui.stale |= bits;
    if app.ui.stale == 0 || !app.visible {
        return;
    }
    #[cfg(target_os = "macos")]
    if app.ui.native.open {
        let bits = std::mem::take(&mut app.ui.stale);
        return crate::native::sync(app, bits);
    }
    let Some(w) = app.ui.win.as_ref().map(|w| w.clone_strong()) else { return };
    let mut ui = std::mem::take(&mut app.ui);
    let bits = std::mem::take(&mut ui.stale);
    ui.fill(app, &w, bits);
    app.ui = ui;
}

pub fn refresh_watchers(app: &mut App) {
    let shown = app.visible && app.ui.drawn();
    #[cfg(target_os = "macos")]
    let settings = app.nav == "settings" || crate::native::prefs_open(app);
    #[cfg(not(target_os = "macos"))]
    let settings = app.nav == "settings";
    let stats = app.mini.open || shown && app.ui.home_shown(app);
    app.set_stats(stats && app.phase == Phase::On);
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
    let usage = shown && settings && app.settings_page == "Diag" && app.phase == Phase::On;
    if usage && !app.ui.usage_tick.active() {
        pages::poll_usage(app);
        app.ui.usage_tick.every(USAGE_MS, pages::poll_usage);
    } else if !usage && app.ui.usage_tick.active() {
        app.ui.usage_tick.stop();
        app.usage = None;
    }
    if flows && !app.ui.flow_tick.active() {
        routes::poll(app);
        app.ui.flow_tick.every(FLOW_MS, routes::poll);
    } else if !flows {
        app.ui.flow_tick.stop();
    }
}

#[cfg(target_os = "linux")]
pub fn backend() -> Result<(), String> {
    use winit::platform::wayland::WindowAttributesExtWayland;
    use winit::platform::x11::WindowAttributesExtX11;
    let made = i_slint_backend_winit::Backend::builder().with_renderer_name("software").with_window_attributes_hook(|a| {
        let a = WindowAttributesExtWayland::with_name(a, "rynet", "rynet");
        crate::mini::attributes(WindowAttributesExtX11::with_name(a, "rynet", "rynet"))
    });
    let made = made.build().map_err(|e| e.to_string())?;
    slint::platform::set_platform(Box::new(crate::layer::Shell(made))).map_err(|e| e.to_string())?;
    order_fonts();
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn backend() -> Result<(), String> {
    let made = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into());
    made.with_winit_window_attributes_hook(crate::mini::attributes).select().map_err(|e| e.to_string())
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

pub fn own_scale(app: &App) -> Option<f32> {
    let own = app.settings.ui_scale;
    (own > 0).then(|| own as f32 / 100.0)
}

pub fn rescale(app: &App, w: &slint::Window) -> f32 {
    let system = || w.with_winit_window(|x| x.scale_factor() as f32).unwrap_or(1.0);
    let k = own_scale(app).unwrap_or_else(system);
    if (w.scale_factor() - k).abs() > 0.001 {
        let _ = w.dispatch_event_with_result(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: k });
        if let Some(size) = w.with_winit_window(|x| x.inner_size()) {
            let size = slint::PhysicalSize::new(size.width, size.height).to_logical(k);
            let _ = w.dispatch_event_with_result(slint::platform::WindowEvent::Resized { size });
        }
    }
    k
}

pub fn scale(app: &mut App) {
    let Some(w) = app.ui.win.as_ref().map(|w| w.clone_strong()) else { return };
    let k = rescale(app, w.window());
    w.global::<Theme>().set_hair(1f32.max(1.0 / k));
    if app.ui.pics.scale != k {
        app.ui.pics = Pics { scale: k, ..Default::default() };
        app.ui.models.strips.clear();
        app.ui.page_key.clear();
        app.mark(ALL);
    }
}

pub fn dress(g: &Theme, i: &Icons) {
    let font = icons::system();
    g.set_fluent(theme::fluent());
    g.set_glyphs(font.unwrap_or("ryNet Icons").into());
    g.set_words(icons::text().unwrap_or_default().into());
    i.set_system(font.is_some());
    i.set_speed(icons::icon("speed").into());
}

pub fn restyle(app: &mut App) {
    if !theme::restyle(&app.settings) {
        return;
    }
    #[cfg(target_os = "macos")]
    if theme::native() || app.ui.native.open {
        return rt::later(0, |app| {
            if app.ui.native.open {
                crate::native::close(app);
                app.nav = "settings".into();
            } else {
                app.ui.forget();
            }
            show(app);
        });
    }
    let Some(w) = &app.ui.win else { return };
    dress(&w.global::<Theme>(), &w.global::<Icons>());
    app.ui.pics = Pics { scale: app.ui.pics.scale, ..Default::default() };
    app.ui.look = None;
    app.ui.models.strips.clear();
    app.ui.page_key.clear();
    app.mark(ALL);
}

pub fn draw(a: &Art) {
    a.on_wave(|phase, size| art::wave(phase as f64, size as f64).into());
    a.on_letters(|text| {
        let all: Vec<SharedString> = text.chars().map(|c| c.to_string().into()).collect();
        Rc::new(VecModel::from(all)).into()
    });
    a.on_solid(|glyph| match icons::solid(&glyph) {
        Some((text, own)) => Solid { text: text.into(), own },
        None => Solid { text: glyph, own: false },
    });
    a.on_service(|key| match key.len() > 20 && key.starts_with(['M', 'm']) {
        true => key,
        false => SERVICES.iter().find(|s| s.0 == key.as_str()).map_or("", |s| s.1).into(),
    });
    a.on_dots(|w, h, full, inset, x, y, core, scale, accent, bg, dark, shown, wave| {
        let rgb = |c: Color| [c.red(), c.green(), c.blue()];
        art::sky(&art::Field { w, h, full, inset, x, y, core, scale, accent: rgb(accent), bg: rgb(bg), dark }, shown, wave)
    });
    a.on_haze(|w, h, full, inset, x, y, scale, accent, bg, dark| {
        let rgb = |c: Color| [c.red(), c.green(), c.blue()];
        art::haze(&art::Field { w, h, full, inset, x, y, core: 0.0, scale, accent: rgb(accent), bg: rgb(bg), dark })
    });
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
    theme::restyle(&app.settings);
    dress(&w.global::<Theme>(), &w.global::<Icons>());
    draw(&w.global::<Art>());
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
    let (width, height) = override_size().unwrap_or_else(|| saved.map_or((1100.0, 720.0), |(w, h, _)| (w as f32, h as f32)));
    let size = LogicalSize::new(width, height);
    match own_scale(app).filter(|_| override_size().is_none()) {
        Some(k) => w.window().set_size(size.to_physical(k)),
        None => w.window().set_size(size),
    }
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
    if on {
        recheck_theme();
        poll_theme(app);
    } else {
        app.ui.theme_tick.stop();
        app.ui.second.stop();
    }
}

fn poll_theme(app: &mut App) {
    let every = if cfg!(target_os = "linux") { 4_000 } else { 15_000 };
    app.ui.theme_tick.every(every, |_| recheck_theme());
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
    #[cfg(target_os = "macos")]
    {
        theme::restyle(&app.settings);
        if theme::native() && crate::native::show(app) {
            return;
        }
    }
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
    let _ = slint::spawn_local(async move {
        if w.window().winit_window().await.is_ok() {
            rt::with(move |app| {
                scale(app);
                if cfg!(target_os = "macos") {
                    app.ui.tint(&w);
                }
            });
        }
    });
    poll_theme(app);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_order_only_rewrites_the_rows() {
        let mut feed = Feed::<(u8, bool), (u8, bool)>::default();
        let mut turn = |next: &[(u8, bool)]| {
            feed.turn(next.to_vec(), |a, b| a.0 == b.0, |x| *x);
            feed.model.iter().collect::<Vec<_>>()
        };
        let orders: [&[(u8, bool)]; 4] = [&[(1, true), (2, false), (3, false)], &[(2, false), (3, false), (1, true)], &[(4, true)], &[]];
        for next in orders {
            assert_eq!(turn(next), next);
        }
    }
}
