use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;

#[cfg(windows)]
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Timer, TimerMode};

use crate::model::Settings;
use crate::theme;
use crate::util::*;
use crate::view::{self, Art, Icons, L, Palette, S, Setup, Theme};

const TICK: Duration = Duration::from_millis(100);
const LAST: Duration = Duration::from_millis(900);

#[derive(Default)]
struct State {
    package: String,
    notes: PathBuf,
    machine: bool,
    child: RefCell<Option<Child>>,
    timer: Timer,
    fine: Cell<bool>,
}

fn standard(all: bool) -> String {
    let base = std::env::var(if all { "ProgramFiles" } else { "LOCALAPPDATA" }).unwrap_or_default();
    format!("{base}{}\\ryNet", if all { "" } else { "\\Programs" })
}

#[cfg(windows)]
fn before() -> Option<(String, bool)> {
    use crate::platform::reg;
    let folder = |x: Option<String>| x.filter(|p| !p.is_empty());
    let (key, name) = (crate::update::INNO, "Inno Setup: App Path");
    folder(reg::text(key, name)).map(|p| (p, false)).or_else(|| folder(reg::machine_text(key, name)).map(|p| (p, true)))
}

#[cfg(not(windows))]
fn before() -> Option<(String, bool)> {
    std::env::var("RYNET_OLD").ok().map(|p| (p, false))
}

#[cfg(windows)]
fn choose() -> Option<String> {
    use crate::platform::{narrow, wide};
    use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
    use windows_sys::Win32::UI::Shell::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let title = wide(&t("Куда установить ryNet", "Where to install ryNet"));
    unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut ask: BROWSEINFOW = std::mem::zeroed();
        ask.hwndOwner = GetForegroundWindow();
        ask.lpszTitle = title.as_ptr();
        ask.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
        let got = SHBrowseForFolderW(&ask);
        if got.is_null() {
            return None;
        }
        let mut path = [0u16; 260];
        let fine = SHGetPathFromIDListW(got, path.as_mut_ptr()) != 0;
        CoTaskMemFree(got.cast());
        fine.then(|| narrow(&path))
    }
}

#[cfg(not(windows))]
fn choose() -> Option<String> {
    None
}

fn paint(w: &Setup) {
    let look = Settings::default();
    theme::restyle(&look);
    let c = theme::colors(&look, &theme::system());
    w.global::<L>().set_ru(ru());
    view::draw(&w.global::<Art>());
    let g = w.global::<Theme>();
    view::dye(&c, &g, &w.global::<Palette>());
    view::dress(&g, &w.global::<Icons>());
    g.set_section(4.0);
    #[cfg(windows)]
    {
        let w = w.as_weak();
        let _ = slint::spawn_local(async move {
            use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let Some(w) = w.upgrade() else { return };
            let Ok(x) = w.window().winit_window().await else { return };
            if let Ok(RawWindowHandle::Win32(h)) = x.window_handle().map(|h| h.as_raw()) {
                crate::platform::titlebar(h.hwnd.get(), c.dark, c.bg);
            }
        });
    }
}

impl State {
    fn command(&self, w: &Setup) -> Command {
        let mut run = Command::new(&self.package);
        run.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", if ru() { "/LANG=ru" } else { "/LANG=en" }]);
        run.arg(if w.get_for_all() { "/ALLUSERS" } else { "/CURRENTUSER" });
        run.arg(format!("/NOTES={}", self.notes.display()));
        if !w.get_old() {
            run.arg(format!("/DIR={}", w.get_folder())).arg(if w.get_icon_too() { "/TASKS=desktopicon" } else { "/TASKS=" });
        }
        run
    }

    fn done(&self) -> Option<i32> {
        let mut child = self.child.borrow_mut();
        match child.as_mut()?.try_wait() {
            Ok(None) => None,
            Ok(Some(code)) => Some(code.code().unwrap_or(-1)),
            Err(_) => Some(-1),
        }
    }
}

fn part(notes: &Path) -> f32 {
    let said = std::fs::read_to_string(notes).unwrap_or_default();
    first(&said).parse::<f32>().unwrap_or(0.0) / 100.0
}

fn first(s: &str) -> &str {
    s.trim_start_matches('\u{feff}').lines().next().unwrap_or("").trim()
}

fn fail(w: &Setup, code: i32) {
    let text = t("Не удалось установить. Код ошибки: %1", "Couldn't install. Error code: %1").replace("%1", &code.to_string());
    w.set_trouble(text.into());
    w.global::<S>().set_status(0);
}

fn go(w: &Setup, state: &'static State) {
    let s = w.global::<S>();
    if s.get_status() > 0 {
        return;
    }
    w.set_trouble("".into());
    w.set_part(0.0);
    let _ = std::fs::remove_file(&state.notes);
    match state.command(w).spawn() {
        Ok(child) => *state.child.borrow_mut() = Some(child),
        Err(e) => return fail(w, e.raw_os_error().unwrap_or(-1)),
    }
    s.set_status(1);
    let w = w.as_weak();
    state.timer.start(TimerMode::Repeated, TICK, move || {
        let Some(w) = w.upgrade() else { return };
        w.set_part(part(&state.notes));
        let Some(code) = state.done() else { return };
        state.timer.stop();
        if code != 0 {
            return fail(&w, code);
        }
        w.set_part(1.0);
        w.global::<S>().set_status(2);
        state.fine.set(true);
        Timer::single_shot(LAST, || {
            let _ = slint::quit_event_loop();
        });
    });
}

pub fn run(args: &[String]) -> i32 {
    let Some(package) = args.first() else { return 2 };
    let notes = args.get(1).map_or_else(|| std::env::temp_dir().join("rynet-setup.txt"), PathBuf::from);
    let old = before();
    let machine = old.as_ref().is_some_and(|x| x.1) || args.iter().any(|a| a == "--all");
    let state: &'static State = Box::leak(Box::new(State { package: package.clone(), notes, machine, ..Default::default() }));
    let Ok(w) = Setup::new() else { return 2 };
    paint(&w);
    w.set_version(env!("CARGO_PKG_VERSION").into());
    w.set_old(old.is_some());
    w.set_for_all(state.machine);
    w.set_folder(old.map_or_else(|| standard(machine), |x| x.0).into());
    let own = std::rc::Rc::new(Cell::new(false));
    let (a, b, c, d) = (w.as_weak(), w.as_weak(), w.as_weak(), w.as_weak());
    w.global::<S>().on_act(move |id, _| {
        if id == "home:toggle"
            && let Some(w) = a.upgrade()
        {
            go(&w, state);
        }
    });
    w.on_go(move || {
        if let Some(w) = b.upgrade() {
            go(&w, state);
        }
    });
    let kept = own.clone();
    w.on_browse(move || {
        let (w, Some(at)) = (c.upgrade(), choose()) else { return };
        let Some(w) = w else { return };
        let named = Path::new(&at).file_name().is_some_and(|n| n.eq_ignore_ascii_case("ryNet"));
        w.set_folder(if named { at } else { format!("{}\\ryNet", at.trim_end_matches('\\')) }.into());
        kept.set(true);
    });
    w.on_moved(move || {
        if let Some(w) = d.upgrade().filter(|_| !own.get()) {
            w.set_folder(standard(w.get_for_all()).into());
        }
    });
    w.window().on_close_requested(move || {
        if state.timer.running() { slint::CloseRequestResponse::KeepWindowShown } else { slint::CloseRequestResponse::HideWindow }
    });
    if w.run().is_err() {
        return 2;
    }
    if state.fine.get() { 0 } else { 1 }
}
