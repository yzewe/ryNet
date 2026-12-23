use std::cell::{Cell, RefCell};
use std::time::Duration;

use slint::{Timer, TimerMode};

use crate::app::App;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static DEAD: Cell<bool> = const { Cell::new(false) };
}

pub fn install(app: App) {
    APP.with(|a| *a.borrow_mut() = Some(app));
}

pub fn take() -> Option<App> {
    DEAD.with(|d| d.set(true));
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take()))
}

pub fn with(f: impl FnOnce(&mut App) + 'static) {
    if DEAD.with(Cell::get) {
        return;
    }
    APP.with(|a| match a.try_borrow_mut() {
        Ok(mut a) => {
            if let Some(app) = a.as_mut() {
                f(app);
                app.flush();
            }
        }
        Err(_) => later(0, f),
    });
}

pub fn post(f: impl FnOnce(&mut App) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || with(f));
}

pub fn later(ms: u64, f: impl FnOnce(&mut App) + 'static) {
    Timer::single_shot(Duration::from_millis(ms), move || with(f));
}

pub fn spawn<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(&mut App, T) + Send + 'static) {
    std::thread::spawn(move || {
        let out = work();
        post(move |app| done(app, out));
    });
}

#[derive(Default)]
pub struct Alarm {
    timer: Timer,
}

impl Alarm {
    pub fn once(&self, ms: u64, f: fn(&mut App)) {
        self.timer.start(TimerMode::SingleShot, Duration::from_millis(ms), move || with(f));
    }

    pub fn every(&self, ms: u64, f: fn(&mut App)) {
        self.timer.start(TimerMode::Repeated, Duration::from_millis(ms), move || with(f));
    }

    pub fn stop(&self) {
        self.timer.stop();
    }

    pub fn active(&self) -> bool {
        self.timer.running()
    }
}
