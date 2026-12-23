use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use crate::util::random_id;
use crate::{rt, store};

const WAIT: Duration = Duration::from_millis(800);
const LINE: u64 = 4 << 20;

#[derive(Default)]
pub struct Asked {
    pub links: Vec<String>,
    pub plugins: Vec<String>,
}

#[cfg(unix)]
fn lock(f: &File) -> bool {
    use std::os::fd::AsRawFd;
    let mut l: libc::flock = unsafe { std::mem::zeroed() };
    l.l_type = libc::F_WRLCK as _;
    l.l_whence = libc::SEEK_SET as _;
    if unsafe { libc::fcntl(f.as_raw_fd(), libc::F_SETLK, &l) } == 0 {
        return true;
    }
    let e = std::io::Error::last_os_error().raw_os_error();
    e != Some(libc::EACCES) && e != Some(libc::EAGAIN)
}

#[cfg(windows)]
fn lock(f: &File) -> bool {
    !matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}

fn talk(port: u16, asked: &Asked) -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), WAIT) else { return false };
    let _ = s.set_write_timeout(Some(WAIT));
    let key = std::fs::read_to_string(store::path("instance.key")).unwrap_or_default();
    let mut say = String::new();
    for l in &asked.links {
        say += &format!("open {} {}\n", key.trim(), l.replace('\n', " "));
    }
    for f in &asked.plugins {
        say += &format!("plugin {} {f}\n", key.trim());
    }
    if say.is_empty() {
        say = match std::env::var("XDG_ACTIVATION_TOKEN") {
            Ok(token) if !token.trim().is_empty() => format!("wake {} {}\n", key.trim(), token.trim()),
            _ => String::new(),
        };
    }
    say += "show\n";
    s.write_all(say.as_bytes()).is_ok()
}

pub fn claim(asked: &Asked, quiet: bool) -> Option<File> {
    let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(store::path("instance"));
    let Ok(file) = file else { return File::open(store::dir()).ok().or_else(|| File::open(std::env::temp_dir()).ok()) };
    if lock(&file) {
        return Some(file);
    }
    if !quiet {
        let port = std::fs::read_to_string(store::path("instance.port")).ok().and_then(|p| p.trim().parse().ok());
        port.map(|p| talk(p, asked));
    }
    None
}

fn hear(s: TcpStream, key: &str) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    for line in BufReader::new(s.take(LINE)).lines() {
        let Ok(line) = line else { return };
        let line = line.trim();
        if line == "show" {
            rt::post(|app| app.show_window());
            return;
        }
        let mut parts = line.splitn(3, ' ');
        let (Some(what), Some(given), Some(rest)) = (parts.next(), parts.next(), parts.next()) else { return };
        if given != key {
            return;
        }
        let rest = rest.to_string();
        match what {
            "open" => rt::post(move |app| app.open_link(&rest)),
            "plugin" => rt::post(move |app| app.show_link(crate::subs::Link::Plugin(rest))),
            "wake" => rt::post(move |_| unsafe { std::env::set_var("XDG_ACTIVATION_TOKEN", rest) }),
            _ => return,
        }
    }
}

pub fn listen() {
    let Ok(l) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else { return };
    let Ok(at) = l.local_addr() else { return };
    let key = random_id(24);
    store::write(&store::path("instance.key"), key.as_bytes());
    store::write(&store::path("instance.port"), at.port().to_string().as_bytes());
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            hear(s, &key);
        }
    });
}

#[cfg(unix)]
pub fn on_stop(stop: fn()) {
    static PIPE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
    extern "C" fn caught(_: libc::c_int) {
        unsafe { libc::write(PIPE.load(std::sync::atomic::Ordering::Relaxed), [1u8].as_ptr().cast(), 1) };
    }
    let mut ends = [0; 2];
    if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
        return;
    }
    PIPE.store(ends[1], std::sync::atomic::Ordering::Relaxed);
    for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        unsafe {
            let mut a: libc::sigaction = std::mem::zeroed();
            a.sa_sigaction = caught as *const () as usize;
            a.sa_flags = libc::SA_RESTART;
            libc::sigaction(s, &a, std::ptr::null_mut());
        }
    }
    std::thread::spawn(move || {
        let mut b = 0u8;
        if unsafe { libc::read(ends[0], (&raw mut b).cast(), 1) } == 1 {
            stop();
        }
    });
}

#[cfg(windows)]
pub fn on_stop(stop: fn()) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    static STOP: OnceLock<fn()> = OnceLock::new();
    unsafe extern "system" fn heard(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            match m {
                WM_QUERYENDSESSION => {
                    let why = crate::platform::wide(&crate::util::t("Возвращает настройки сети", "Restoring network settings"));
                    ShutdownBlockReasonCreate(h, why.as_ptr());
                    1
                }
                WM_ENDSESSION => {
                    if w != 0
                        && let Some(stop) = STOP.get()
                    {
                        stop();
                        crate::wait_stopped();
                    }
                    ShutdownBlockReasonDestroy(h);
                    0
                }
                _ => DefWindowProcW(h, m, w, l),
            }
        }
    }
    let _ = STOP.set(stop);
    std::thread::spawn(|| unsafe {
        let name = crate::platform::wide("rynet-session");
        let module = GetModuleHandleW(std::ptr::null());
        let class = WNDCLASSW { lpfnWndProc: Some(heard), hInstance: module, lpszClassName: name.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&class);
        let none = std::ptr::null_mut();
        let w = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, none, none, module, std::ptr::null());
        if w.is_null() {
            return;
        }
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, none, 0, 0) > 0 {
            DispatchMessageW(&m);
        }
    });
}
