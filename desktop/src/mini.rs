use std::cell::Cell;
use std::time::{Duration, Instant};

use slint::winit_030::{WinitWindowAccessor, winit};
use slint::{ComponentHandle, LogicalSize};

use crate::app::*;
use crate::home;
use crate::list::SEP;
use crate::rt::{self, Alarm};
use crate::theme::{self, Colors};
use crate::util::*;
use crate::view::{self, Art, L, Mini, Palette, S, Theme, Ui};
use crate::{acts, fmt};

const WIDE: f32 = 344.0;
const ROWS: f32 = 300.0;
const EMPTY: f32 = 72.0;
const FACTS: f32 = 26.0;
const GUARD: Duration = Duration::from_millis(300);

thread_local! {
    static MAKING: Cell<bool> = const { Cell::new(false) };
}

#[derive(Default)]
pub struct State {
    win: Option<Mini>,
    pub ui: Ui,
    pub open: bool,
    lit: bool,
    kept: f32,
    at: (i32, i32),
    acted: Option<Instant>,
    look: Option<(Colors, i64, bool)>,
    stale: u32,
    second: Alarm,
    drop: Alarm,
    #[cfg(target_os = "linux")]
    sheet: Option<std::rc::Rc<crate::layer::Sheet>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

pub fn side(at: (i32, i32), room: [i32; 4]) -> Side {
    let [l, t, r, b] = room;
    let all = [(at.1 - t, Side::Top), (b - at.1, Side::Bottom), (at.0 - l, Side::Left), (r - at.0, Side::Right)];
    all.into_iter().min_by_key(|x| x.0).map_or(Side::Top, |x| x.1)
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn spot(at: (i32, i32), room: [i32; 4], size: (i32, i32), gap: i32) -> (i32, i32) {
    let [l, t, r, b] = room;
    let (right, low) = (r - size.0 - gap, b - size.1 - gap);
    let (x, y) = match side(at, room) {
        Side::Top => (at.0 - size.0 / 2, t + gap),
        Side::Bottom => (at.0 - size.0 / 2, low),
        Side::Left => (l + gap, at.1 - size.1 / 2),
        Side::Right => (right, at.1 - size.1 / 2),
    };
    (x.clamp(l + gap, right.max(l + gap)), y.clamp(t + gap, low.max(t + gap)))
}

pub fn attributes(a: winit::window::WindowAttributes) -> winit::window::WindowAttributes {
    if !MAKING.with(Cell::get) {
        return a;
    }
    #[cfg(windows)]
    let a = {
        use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows};
        a.with_skip_taskbar(true).with_undecorated_shadow(true).with_corner_preference(CornerPreference::Round)
    };
    #[cfg(target_os = "linux")]
    let a = {
        use winit::platform::x11::{WindowAttributesExtX11, WindowType};
        a.with_x11_window_type(vec![WindowType::Utility])
    };
    a.with_decorations(false).with_resizable(false)
}

pub fn peek(app: &mut App, x: i32, y: i32) {
    let fresh = app.mini.acted.is_none_or(|t| t.elapsed() > GUARD);
    if app.mini.open {
        if fresh {
            hide(app);
        }
        return;
    }
    if !fresh {
        return;
    }
    app.mini.at = (x, y);
    if app.subs.is_empty() || app.dialogs.is_open() || !show(app) {
        app.show_window();
    }
}

#[cfg(target_os = "macos")]
fn show(app: &mut App) -> bool {
    leave_entry(app);
    if !crate::native::peek(app) {
        rv_tray::menu();
        return true;
    }
    view::refresh_watchers(app);
    true
}

fn leave_entry(app: &mut App) {
    if app.entry_pick {
        let nav = app.nav.clone();
        app.set_nav(&nav);
    }
}

fn build(app: &mut App) -> Option<Mini> {
    #[cfg(target_os = "linux")]
    if crate::layer::wayland() {
        app.mini.sheet = Some(crate::layer::prepare());
    }
    MAKING.with(|m| m.set(true));
    let made = Mini::new();
    MAKING.with(|m| m.set(false));
    let w = made.inspect_err(|e| eprintln!("window: {e}")).ok()?;
    w.global::<L>().set_ru(ru());
    view::draw(&w.global::<Art>());
    app.mini.ui = Ui::default();
    app.mini.ui.cols = 1;
    app.mini.ui.split = true;
    app.mini.ui.brief = true;
    app.mini.look = None;
    let s = w.global::<S>();
    app.mini.ui.lend(&s);
    s.on_act(|id, v| {
        let (id, v) = (id.to_string(), v.to_string());
        rt::with(move |app| act(app, &id, &v));
    });
    if !floats(app) {
        w.window().on_close_requested(|| {
            rt::with(hide);
            slint::CloseRequestResponse::KeepWindowShown
        });
        w.window().on_winit_window_event(|_, e| {
            use winit::event::WindowEvent as E;
            match e {
                E::Focused(true) => rt::with(|app| app.mini.lit = true),
                E::Focused(false) => rt::with(|app| if app.mini.lit { hide(app) }),
                E::Resized(_) => rt::with(settle),
                E::ScaleFactorChanged { .. } => rt::later(0, fit),
                _ => {}
            }
            slint::winit_030::EventResult::Propagate
        });
    }
    Some(w)
}

fn window(whole: f32, cell: f32) -> f32 {
    let part = ((ROWS / cell).floor() + 0.5) * cell;
    if whole < part + cell { whole } else { part }
}

fn floats(app: &App) -> bool {
    #[cfg(target_os = "linux")]
    {
        app.mini.sheet.is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        false
    }
}

pub fn act(app: &mut App, id: &str, v: &str) {
    match id {
        "win:rest" => {
            if let Some(w) = &app.mini.win {
                w.invoke_rest();
            }
        }
        "mini:close" => hide(app),
        "mini:fit" => rt::later(0, fit),
        "mini:quit" => crate::quit(),
        "mini:open" => {
            hide(app);
            app.show_window();
        }
        "mini:settings" | "home:port" => {
            hide(app);
            app.show_window();
            acts::act(app, if id == "home:port" { id } else { "nav:settings" }, v);
        }
        "srv:pick" => pick(app, v),
        _ => acts::act(app, id, v),
    }
    if app.mini.open && app.dialogs.is_open() {
        hide(app);
        app.show_window();
    }
}

fn pick(app: &mut App, id: &str) {
    if let Some((sub, remarks)) = id.split_once(SEP) {
        app.connect_to(sub, remarks);
        return;
    }
    acts::act(app, "srv:pick", id);
    if !matches!(app.phase, Phase::On | Phase::Wait) && !app.dialogs.is_open() {
        app.connect();
    }
}

#[cfg(not(target_os = "macos"))]
fn show(app: &mut App) -> bool {
    app.mini.drop.stop();
    leave_entry(app);
    theme::restyle(&app.settings);
    if app.mini.win.is_none() {
        app.mini.win = build(app);
    }
    let Some(w) = app.mini.win.as_ref().map(|w| w.clone_strong()) else { return false };
    app.mini.stale = ALL;
    app.mini.open = true;
    app.mini.lit = false;
    app.mini.kept = 0.0;
    app.mini.acted = Some(Instant::now());
    let floats = floats(app);
    #[cfg(target_os = "linux")]
    if let Some(s) = &app.mini.sheet {
        s.aim(view::own_scale(app), app.mini.at);
    }
    w.set_floats(floats);
    w.set_shown(false);
    w.set_round(if !floats { 0.0 } else if theme::fluent() { 8.0 } else { 20.0 });
    view::dress(&w.global::<Theme>(), &w.global::<view::Icons>());
    sync(app, ALL);
    let (above, whole, cell) = (app.mini.ui.tall(|s: &crate::list::St| s.cells.iter().any(|c| c.on)), app.mini.ui.tall(|_| false), app.mini.ui.line());
    let view = window(whole, cell);
    w.invoke_aim(if above + cell > view && above < whole { (above - cell).min(whole - view) } else { 0.0 });
    if !floats {
        settle(app);
    }
    if let Err(e) = w.show() {
        eprintln!("mini: {e}");
        gone(app);
        app.mini.win = None;
        return false;
    }
    if !floats {
        w.window().with_winit_window(|x| x.focus_window());
        let _ = slint::spawn_local(async move {
            if w.window().winit_window().await.is_ok() {
                rt::with(fit);
            }
        });
    }
    view::refresh_watchers(app);
    view::recheck_theme();
    true
}

pub fn gone(app: &mut App) {
    app.mini.open = false;
    app.mini.lit = false;
    app.mini.second.stop();
    app.mini.acted = Some(Instant::now());
    view::refresh_watchers(app);
}

pub fn hide(app: &mut App) {
    if !app.mini.open {
        return;
    }
    gone(app);
    #[cfg(target_os = "macos")]
    crate::native::unpeek();
    if let Some(w) = &app.mini.win {
        let _ = w.hide();
    }
    app.mini.drop.once(view::KEEP_MS, |app| {
        app.mini.win = None;
        app.mini.ui = Ui::default();
        #[cfg(target_os = "linux")]
        {
            app.mini.sheet = None;
            #[cfg(target_env = "gnu")]
            unsafe {
                libc::malloc_trim(0);
            }
        }
    });
}

#[cfg(target_os = "linux")]
pub fn shown() {
    rt::with(|app| {
        if let Some(w) = &app.mini.win {
            w.set_shown(true);
        }
    });
}

#[cfg(target_os = "linux")]
pub fn fits(most: f32) {
    rt::with(move |app| {
        if let Some(w) = &app.mini.win {
            w.set_most(most);
        }
    });
}

#[cfg(target_os = "linux")]
pub fn left() {
    rt::with(hide);
}

#[cfg(target_os = "linux")]
pub fn rises(side: Side) {
    rt::with(move |app| {
        if let Some(w) = &app.mini.win {
            w.set_rise(if side == Side::Bottom { -1 } else { 1 });
        }
    });
}

fn fit(app: &mut App) {
    let Some(w) = app.mini.win.as_ref().filter(|_| app.mini.open).map(|w| w.clone_strong()) else { return };
    let k = if floats(app) { w.window().scale_factor() } else { view::rescale(app, w.window()) };
    w.global::<Theme>().set_hair(1f32.max(1.0 / k));
    if !floats(app) {
        place(app, true);
    }
}

fn settle(app: &mut App) {
    place(app, false);
}

fn place(app: &mut App, resize: bool) {
    let Some(w) = app.mini.win.as_ref().filter(|_| app.mini.open) else { return };
    let k = w.window().scale_factor();
    let Some((at, room)) = room(app.mini.at) else { return };
    let gap = (if cfg!(windows) { 12.0 } else { 8.0 } * k) as i32;
    w.set_most((room[3] - room[1] - 2 * gap) as f32 / k);
    let size = LogicalSize::new(WIDE, w.get_tall()).to_physical(k);
    if resize {
        w.window().set_size(size);
    }
    let (x, y) = spot(at, room, (size.width as i32, size.height as i32), gap);
    w.window().set_position(slint::PhysicalPosition::new(x, y));
}

#[cfg(windows)]
fn room(at: (i32, i32)) -> Option<((i32, i32), [i32; 4])> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
    unsafe {
        let mut i: MONITORINFO = std::mem::zeroed();
        i.cbSize = size_of::<MONITORINFO>() as u32;
        let m = MonitorFromPoint(POINT { x: at.0, y: at.1 }, MONITOR_DEFAULTTONEAREST);
        (GetMonitorInfoW(m, &mut i) != 0).then_some((at, [i.rcWork.left, i.rcWork.top, i.rcWork.right, i.rcWork.bottom]))
    }
}

#[cfg(target_os = "linux")]
fn room(at: (i32, i32)) -> Option<((i32, i32), [i32; 4])> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    let (c, n) = x11rb::connect(None).ok()?;
    let root = &c.setup().roots[n];
    let at = if at == (0, 0) {
        let p = c.query_pointer(root.root).ok()?.reply().ok()?;
        (p.root_x as i32, p.root_y as i32)
    } else {
        at
    };
    let whole = [0, 0, root.width_in_pixels as i32, root.height_in_pixels as i32];
    let read = || {
        let name = c.intern_atom(true, b"_NET_WORKAREA").ok()?.reply().ok()?.atom;
        let got = c.get_property(false, root.root, name, AtomEnum::CARDINAL, 0, 4).ok()?.reply().ok()?;
        let v: Vec<i32> = got.value32()?.map(|x| x as i32).collect();
        (v.len() == 4).then(|| [v[0], v[1], v[0] + v[2], v[1] + v[3]])
    };
    let work = read().unwrap_or(whole);
    let screen = || {
        let all = x11rb::protocol::randr::ConnectionExt::randr_get_monitors(&c, root.root, true).ok()?.reply().ok()?.monitors;
        let all = all.iter().map(|m| [m.x as i32, m.y as i32, m.x as i32 + m.width as i32, m.y as i32 + m.height as i32]);
        all.into_iter().find(|m| (m[0]..m[2]).contains(&at.0) && (m[1]..m[3]).contains(&at.1))
    };
    let one = screen().unwrap_or(whole);
    Some((at, [work[0].max(one[0]), work[1].max(one[1]), work[2].min(one[2]), work[3].min(one[3])]))
}

#[cfg(target_os = "macos")]
fn room(_: (i32, i32)) -> Option<((i32, i32), [i32; 4])> {
    None
}

fn tick(app: &mut App) {
    let mut ui = std::mem::take(&mut app.mini.ui);
    if let Some(w) = &app.mini.win {
        ui.clock(app, &w.global::<S>());
    }
    app.mini.ui = ui;
}

pub fn sync(app: &mut App, bits: u32) {
    app.mini.stale |= bits;
    if !app.mini.open || app.mini.stale == 0 {
        return;
    }
    let bits = std::mem::take(&mut app.mini.stale);
    let Some(w) = app.mini.win.as_ref().map(|w| w.clone_strong()) else { return };
    let mut ui = std::mem::take(&mut app.mini.ui);
    fill(app, &mut ui, &w, bits);
    app.mini.ui = ui;
}

fn fill(app: &mut App, ui: &mut Ui, w: &Mini, bits: u32) {
    let s = w.global::<S>();
    let any = |mask: u32| bits & mask != 0;
    if any(THEME | SETTINGS) {
        let c = theme::colors(&app.settings, app.ui.sys.get_or_insert_with(theme::system));
        let look = (c, app.settings.section_radius, app.settings.section_divider != "none");
        if app.mini.look != Some(look) {
            app.mini.look = Some(look);
            let g = w.global::<Theme>();
            view::dye(&c, &g, &w.global::<Palette>());
            g.set_section(if theme::fluent() { 4.0 } else { look.1 as f32 });
            g.set_divider(look.2);
        }
        s.set_ground(crate::model::HOME_BGS.iter().position(|k| *k == app.settings.home_bg).unwrap_or(0) as i32);
    }
    if any(NOTICE) {
        s.set_notice(app.notice.as_str().into());
    }
    if any(CONN | SUBS | SERVERS | SETTINGS | PINGS | ENTRY | AUTO) {
        home::fill(app, ui, &s);
        if home::named(app) {
            s.set_place(s.get_card().name);
        } else {
            s.set_card(Default::default());
        }
        ui.servers(app, &s);
        let tall = ui.tall(|_| false);
        let facts = app.sub(&app.listed()).map(|x| app.sub_left(x).join(" · ")).unwrap_or_default();
        let line = if facts.is_empty() { 0.0 } else { FACTS };
        app.mini.kept = app.mini.kept.max(line + if s.get_empty() { EMPTY } else { window(tall, ui.line()) });
        w.set_list_tall(app.mini.kept - line);
        w.set_facts(facts.into());
        match (app.phase == Phase::On && app.since > 0, app.mini.second.active()) {
            (true, false) => app.mini.second.every(1000, tick),
            (false, true) => app.mini.second.stop(),
            _ => {}
        }
        ui.clock(app, &s);
    }
    if any(STATS | CONN) {
        s.set_got(fmt::bytes(app.download).into());
        s.set_sent(fmt::bytes(app.upload).into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_opens_next_to_the_panel() {
        let size = (344, 560);
        assert_eq!(spot((1700, 1060), [0, 0, 1920, 1040], size, 12), (1528, 468));
        assert_eq!(spot((1910, 1060), [0, 0, 1920, 1040], size, 12), (1564, 468));
        assert_eq!(spot((1500, 15), [0, 30, 1920, 1080], size, 8), (1328, 38));
        assert_eq!(spot((20, 900), [48, 0, 1920, 1080], size, 8), (56, 512));
        assert_eq!(side((-1500, 1060), [-1920, 0, 0, 1040]), Side::Bottom);
    }
}
