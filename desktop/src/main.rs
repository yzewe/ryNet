#![cfg_attr(windows, windows_subsystem = "windows")]

mod acts;
mod app;
mod art;
mod auto;
mod autopick;
mod backup;
mod connect;
mod corelink;
mod dialogs;
mod endpoints;
mod filepick;
mod flaps;
mod fmt;
mod geo;
mod hct;
mod home;
mod icons;
mod instance;
#[cfg(target_os = "linux")]
mod layer;
mod list;
mod local;
mod logs;
mod looks;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod mini;
mod misc;
mod model;
#[cfg(target_os = "macos")]
mod native;
mod net;
mod pages;
mod pause;
mod platform;
mod renew;
mod reports;
mod routes;
mod rows;
mod rt;
mod rules;
mod rulesops;
mod services;
#[cfg(any(windows, debug_assertions))]
mod setup;
mod store;
mod subs;
mod sysproxy;
mod theme;
mod tray;
mod update;
mod util;
mod view;

use std::sync::{Condvar, Mutex};
use std::time::Duration;

static STOPPED: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

pub fn quit() {
    slint::quit_event_loop().ok();
}

#[cfg_attr(unix, allow(dead_code))]
pub fn wait_stopped() {
    if let Ok(done) = STOPPED.0.lock() {
        let _ = STOPPED.1.wait_timeout_while(done, Duration::from_secs(8), |d| !*d);
    }
}

fn plugin_file(arg: &str) -> Option<String> {
    let path = if util::starts_ci(arg, "file://") { util::percent_decode(&arg[7..]) } else { arg.to_string() };
    let path = if cfg!(windows) { path.strip_prefix('/').filter(|p| p.contains(':')).map(str::to_string).unwrap_or(path) } else { path };
    let fine = path.to_lowercase().ends_with(".rnp") && !path.contains('\n');
    fine.then(|| std::path::absolute(&path).map(|p| p.to_string_lossy().into_owned()).unwrap_or(path))
}

#[cfg(target_os = "macos")]
fn open(_: &mut app::App) {
    native::launched(|app, login| if login { app.start_alone() } else { app.show_window() });
}

#[cfg(not(target_os = "macos"))]
fn open(app: &mut app::App) {
    app.show_window();
}

fn main() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
    }
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().trim().to_string()).collect();
    let has = |k: &str| args.iter().any(|a| a == k);
    let (autostart, restore) = (has("--autostart"), has("--restore-proxy"));
    let asked = instance::Asked {
        links: args.iter().filter(|a| util::starts_ci(a, "rynet:")).cloned().collect(),
        plugins: args.iter().filter_map(|a| plugin_file(a)).collect(),
    };
    util::set_ru(platform::russian());
    #[cfg(any(windows, debug_assertions))]
    if has("--setup") {
        let code = if view::backend().is_ok() { setup::run(&args[1..]) } else { 2 };
        std::process::exit(code);
    }
    #[cfg(target_os = "macos")]
    if !restore && native::setup() {
        return;
    }
    let Some(_lock) = instance::claim(&asked, restore) else { return };
    if restore {
        sysproxy::recover();
        return;
    }
    if let Err(e) = view::backend() {
        eprintln!("{e}");
        std::process::exit(1);
    }
    instance::listen();
    instance::on_stop(quit);
    rt::install(app::App::new(view::Ui::default()));
    #[cfg(not(target_os = "linux"))]
    std::thread::spawn(platform::mono);
    theme::watch(|| rt::post(|_| view::recheck_theme()));
    rt::with(move |app| {
        app.visible = false;
        app.start(autostart);
        if autostart {
            rt::later(3000, |app| {
                if !app.tray.available {
                    app.show_window();
                }
            });
        } else {
            open(app);
        }
        for link in asked.links {
            app.open_link(&link);
        }
        for file in asked.plugins {
            app.show_link(subs::Link::Plugin(file));
        }
    });
    if let Err(e) = slint::run_event_loop_until_quit() {
        eprintln!("{e}");
    }
    if let Some(app) = rt::take() {
        app.shutdown();
    }
    if let Ok(mut done) = STOPPED.0.lock() {
        *done = true;
    }
    STOPPED.1.notify_all();
}
