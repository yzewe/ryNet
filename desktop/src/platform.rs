#[cfg(target_os = "linux")]
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::util::*;
use crate::{corelink, store};

pub const WINDOWS: bool = cfg!(windows);
pub const BY_HAND: &str = "by-hand:";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn speaks_russian(tag: &str) -> bool {
    let code = tag.split(['-', '_', '.', '@']).next().unwrap_or_default().to_lowercase();
    matches!(code.as_str(), "ru" | "be" | "kk")
}

#[cfg(target_os = "linux")]
pub fn russian() -> bool {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let main = env("LC_ALL").or_else(|| env("LC_MESSAGES")).or_else(|| env("LANG")).unwrap_or_default();
    if main.is_empty() || main == "C" || main == "POSIX" || main.starts_with("C.") {
        return false;
    }
    let first = env("LANGUAGE").and_then(|l| l.split(':').next().map(str::to_string)).filter(|l| !l.is_empty());
    speaks_russian(&first.unwrap_or(main))
}

#[cfg(target_os = "macos")]
pub fn russian() -> bool {
    let list = out("defaults", &["read", "-g", "AppleLanguages"]).unwrap_or_default();
    let first = list.lines().map(|l| l.trim().trim_matches(['"', ',', ' '])).find(|l| l.starts_with(|c: char| c.is_ascii_alphabetic()));
    speaks_russian(first.unwrap_or_default())
}

#[cfg(windows)]
pub fn russian() -> bool {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut n, mut size, mut buf) = (0u32, 512u32, [0u16; 512]);
    let ok = unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, buf.as_mut_ptr(), &mut size) };
    ok != 0 && speaks_russian(&narrow(&buf))
}

pub fn mono() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        if cfg!(windows) {
            return "Consolas".into();
        }
        if cfg!(target_os = "macos") {
            return "Menlo".into();
        }
        let found = run_for("fc-match", &["-f", "%{family[0]}", "monospace"], 1500).filter(|x| x.0 == 0 && !x.1.trim().is_empty());
        found.map_or_else(|| "DejaVu Sans Mono".into(), |x| x.1.trim().to_string())
    })
}

pub fn quiet(program: impl AsRef<Path>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program.as_ref());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

pub fn run_for(program: &str, args: &[&str], ms: u64) -> Option<(i32, String)> {
    let mut c = quiet(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let (mut out, mut err) = (c.stdout.take()?, c.stderr.take()?);
    let a = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = out.read_to_end(&mut b);
        b
    });
    let b = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = err.read_to_end(&mut b);
        b
    });
    let end = Instant::now() + Duration::from_millis(ms);
    let mut nap = 2;
    let status = loop {
        match c.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(nap)),
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                return None;
            }
        }
        nap = (nap * 2).min(50);
    };
    let mut text = a.join().ok()?;
    text.extend(b.join().ok()?);
    Some((status.code().unwrap_or(-1), console(&text).trim().to_string()))
}

pub fn out_for(program: &str, args: &[&str], ms: u64) -> Option<String> {
    if program.is_empty() {
        return None;
    }
    let mut c = quiet(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = c.stdout.take()?;
    let read = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = out.read_to_end(&mut b);
        b
    });
    let end = Instant::now() + Duration::from_millis(ms);
    let mut nap = 2;
    loop {
        match c.try_wait() {
            Ok(Some(s)) => return s.success().then(|| read.join().ok()).flatten().map(|b| console(&b).trim().to_string()),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(nap)),
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                return None;
            }
        }
        nap = (nap * 2).min(50);
    }
}

pub fn out(program: &str, args: &[&str]) -> Option<String> {
    out_for(program, args, 10_000)
}

#[cfg(not(windows))]
fn detached(program: &str, args: &[&str]) {
    if let Ok(mut c) = quiet(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        std::thread::spawn(move || c.wait());
    }
}

#[cfg(not(windows))]
fn console(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

#[cfg(windows)]
fn console(b: &[u8]) -> String {
    use windows_sys::Win32::Globalization::{GetOEMCP, MultiByteToWideChar};
    if b.is_ascii() {
        return String::from_utf8_lossy(b).into_owned();
    }
    unsafe {
        let n = MultiByteToWideChar(GetOEMCP(), 0, b.as_ptr(), b.len() as i32, std::ptr::null_mut(), 0);
        let mut w = vec![0u16; n.max(0) as usize];
        MultiByteToWideChar(GetOEMCP(), 0, b.as_ptr(), b.len() as i32, w.as_mut_ptr(), n);
        String::from_utf16_lossy(&w)
    }
}

pub fn which(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|f| executable(f))
}

#[cfg(unix)]
pub fn executable(f: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(p) = std::ffi::CString::new(f.as_os_str().as_bytes()) else { return false };
    f.is_file() && unsafe { libc::access(p.as_ptr(), libc::X_OK) == 0 }
}

#[cfg(not(unix))]
pub fn executable(f: &Path) -> bool {
    f.is_file()
}

#[cfg(unix)]
pub fn make_executable(f: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o755)).is_ok()
}

#[cfg(not(unix))]
pub fn make_executable(_: &Path) -> bool {
    true
}

pub fn open(target: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        unsafe {
            ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(target).as_ptr(), std::ptr::null(), std::ptr::null(), 1);
        }
    }
    #[cfg(target_os = "macos")]
    detached("open", &[target]);
    #[cfg(target_os = "linux")]
    detached("xdg-open", &[target]);
}

pub fn launcher() -> PathBuf {
    match std::env::var_os("APPIMAGE").filter(|a| !a.is_empty()) {
        Some(a) => a.into(),
        None => std::env::current_exe().unwrap_or_else(|_| "rynet".into()),
    }
}

#[cfg(unix)]
pub fn start_after_exit() -> bool {
    let exe = launcher().to_string_lossy().trim_end_matches(" (deleted)").to_string();
    let wait = "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; exec \"$2\"";
    detached("sh", &["-c", wait, "sh", &std::process::id().to_string(), &exe]);
    true
}

#[cfg(windows)]
pub fn start_after_exit() -> bool {
    false
}

#[cfg(target_os = "linux")]
pub fn install_package(file: &Path, sha: &str) -> Result<(), String> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let put = match name.rsplit('.').next() {
        Some("deb") => "DEBIAN_FRONTEND=noninteractive apt-get install -y \"$f\"",
        Some("rpm") => {
            "if command -v dnf >/dev/null; then dnf install -y \"$f\"; \
             elif command -v zypper >/dev/null; then zypper --non-interactive install --allow-unsigned-rpm \"$f\"; \
             else rpm -U \"$f\"; fi"
        }
        _ => "pacman -U --noconfirm \"$f\"",
    };
    let script = format!(
        "d=$(mktemp -d) && chmod 755 \"$d\" && f=\"$d/\"{} && cp -- {} \"$f\" && test \"$(sha256sum \"$f\" | cut -c1-64)\" = {} && {{ {put}; }}; \
         r=$?; rm -rf \"$d\"; exit $r",
        quoted(&name),
        quoted(&file.to_string_lossy()),
        quoted(sha)
    );
    let refused = t("установка отменена", "installation canceled");
    let replaced = || std::env::current_exe().is_ok_and(|p| p.to_string_lossy().ends_with(" (deleted)"));
    let asked = as_root(&script, &t("ryNet: установка обновления", "ryNet: installing the update"), refused.clone())?;
    if asked && !replaced() { Err(refused) } else { Ok(()) }
}

#[cfg(not(target_os = "linux"))]
pub fn install_package(_: &Path, _: &str) -> Result<(), String> {
    Err(String::new())
}

pub fn autostart(on: bool) -> Result<(), String> {
    let cmd = launcher().to_string_lossy().into_owned();
    let failed = || t("Не удалось изменить автозапуск", "Couldn't change autostart");
    #[cfg(windows)]
    {
        const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
        let ok = if on { reg::set_text(RUN, "ryNet", &format!("\"{cmd}\" --autostart")) } else { reg::remove(RUN, "ryNet") };
        ok.then_some(()).ok_or_else(failed)
    }
    #[cfg(not(windows))]
    {
        let (file, text) = if cfg!(target_os = "macos") {
            let exe = cmd.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            let text = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\"><dict>\n\
                 <key>Label</key><string>dev.yzewe.rynet</string>\n\
                 <key>ProgramArguments</key><array><string>{exe}</string><string>--autostart</string></array>\n\
                 <key>RunAtLoad</key><true/>\n\
                 </dict></plist>\n"
            );
            let file = store::home().join("Library/LaunchAgents/dev.yzewe.rynet.plist");
            #[cfg(target_os = "macos")]
            if let Some(done) = crate::native::login(on) {
                let _ = std::fs::remove_file(file);
                return done;
            }
            (file, text)
        } else {
            let text = format!(
                "[Desktop Entry]\nType=Application\nName=ryNet\nExec=\"{cmd}\" --autostart\nIcon=rynet\nX-GNOME-Autostart-enabled=true\n"
            );
            (store::xdg("XDG_CONFIG_HOME", ".config").join("autostart/rynet.desktop"), text)
        };
        if !on {
            let _ = std::fs::remove_file(file);
            return Ok(());
        }
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        store::write(&file, text.as_bytes()).then_some(()).ok_or_else(failed)
    }
}

#[derive(Clone, Debug)]
pub struct Program {
    pub name: String,
    pub title: String,
    pub app: bool,
}

#[cfg(target_os = "linux")]
fn shortcut(text: &str) -> Option<String> {
    let body = text.split_once("[Desktop Entry]")?.1.split("\n[").next()?;
    let value = |key: &str| body.lines().find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('=')).map(str::trim);
    if [value("NoDisplay"), value("Hidden")].contains(&Some("true")) {
        return None;
    }
    let mut words = value("Exec")?.split_whitespace().map(|w| w.trim_matches('"')).skip_while(|w| *w == "env" || w.contains('='));
    let program = match base(words.next()?) {
        "flatpak" => words.find_map(|w| w.strip_prefix("--command="))?,
        "sh" | "bash" => return None,
        program => program,
    };
    Some(program.to_lowercase())
}

#[cfg(target_os = "linux")]
fn shortcuts() -> HashSet<String> {
    let shared = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let own = store::xdg("XDG_DATA_HOME", ".local/share");
    let dirs = shared.split(':').map(PathBuf::from).chain([own]).filter_map(|d| std::fs::read_dir(d.join("applications")).ok());
    dirs.flatten().flatten().filter_map(|e| shortcut(&std::fs::read_to_string(e.path()).ok()?)).collect()
}

#[cfg(not(windows))]
fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[cfg(windows)]
fn image(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::*;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        (ok != 0).then(|| narrow(&buf[..len as usize]))
    }
}

#[cfg(target_os = "macos")]
fn learn(name: &str, path: String) -> (String, String) {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    let shown = objc2::rc::autoreleasepool(|_| unsafe {
        let file = std::ffi::CString::new(path.as_str()).unwrap_or_default();
        let all: *mut AnyObject = msg_send![class!(NSFileManager), defaultManager];
        let file: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: file.as_ptr()];
        let shown: *mut AnyObject = msg_send![all, displayNameAtPath: file];
        let shown: *mut AnyObject = msg_send![shown, precomposedStringWithCanonicalMapping];
        let shown: *const std::ffi::c_char = msg_send![shown, UTF8String];
        if shown.is_null() { name.into() } else { std::ffi::CStr::from_ptr(shown).to_string_lossy().trim_end_matches(".app").to_string() }
    });
    let found = (shown.clone(), path);
    let mut known = BUNDLES.lock().unwrap_or_else(|e| e.into_inner());
    known.insert(shown, found.clone());
    known.insert(name.into(), found.clone());
    found
}

#[cfg(target_os = "macos")]
static BUNDLES: std::sync::Mutex<std::collections::BTreeMap<String, (String, String)>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

#[cfg(target_os = "macos")]
pub fn bundle(name: &str) -> Option<(String, String)> {
    let known = BUNDLES.lock().unwrap_or_else(|e| e.into_inner()).get(name).cloned();
    known.or_else(|| {
        let own = format!("{}/Applications", std::env::var("HOME").unwrap_or_default());
        let dirs = [
            "/Applications",
            "/Applications/Utilities",
            "/System/Applications",
            "/System/Applications/Utilities",
            "/System/Cryptexes/App/System/Applications",
            "/System/Library/CoreServices",
            &own,
        ];
        let path = dirs.iter().map(|d| format!("{d}/{name}.app")).find(|p| !name.contains('/') && Path::new(p).exists())?;
        Some(learn(name, path))
    })
}

pub fn processes() -> Vec<Program> {
    let mut all: Vec<Program> = Vec::new();
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap != INVALID_HANDLE_VALUE {
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut e);
            let system = std::env::var("SystemRoot").unwrap_or_default().to_lowercase();
            while ok != 0 {
                let name = narrow(&e.szExeFile);
                let app = image(e.th32ProcessID).is_some_and(|p| !p.to_lowercase().starts_with(&system));
                all.push(Program { title: name.clone(), name, app });
                ok = Process32NextW(snap, &mut e);
            }
            CloseHandle(snap);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let system = |l: &str| l.starts_with("/System/Library/") || l.starts_with("/Library/Apple/");
        all.extend(out("ps", &["-axo", "comm="]).unwrap_or_default().lines().map(|l| {
            let parts = || l.trim().split('/');
            let name = parts().find_map(|p| p.strip_suffix(".app")).or_else(|| parts().next_back()).unwrap_or_default().to_string();
            let app = l.contains(".app/Contents/MacOS/") && !system(l);
            if app && let Some(at) = l.find(".app/") {
                learn(&name, l[..at + 4].trim().into());
            }
            Program { title: name.clone(), name, app }
        }));
        let own = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications"));
        let dirs = [Some(PathBuf::from("/Applications")), own].into_iter().flatten().filter_map(|d| std::fs::read_dir(d).ok());
        all.extend(dirs.flatten().flatten().filter_map(|e| {
            let name = e.file_name().to_str()?.strip_suffix(".app")?.to_string();
            Some(Program { title: name.clone(), name, app: true })
        }));
        all.retain(|p| p.name != "ryNet");
        for p in all.iter_mut().filter(|p| p.app) {
            p.title = bundle(&p.name).map_or(p.name.clone(), |b| b.0);
        }
    }
    #[cfg(target_os = "linux")]
    if let Ok(dir) = std::fs::read_dir("/proc") {
        let known = shortcuts();
        for e in dir.flatten() {
            if e.file_name().to_string_lossy().starts_with(|c: char| c.is_ascii_digit())
                && let Ok(name) = std::fs::read_to_string(e.path().join("comm"))
                && !name.trim().is_empty()
                && !name.starts_with("kworker")
            {
                let name = name.trim().to_string();
                let started = std::fs::read(e.path().join("cmdline")).unwrap_or_default();
                let started = String::from_utf8_lossy(started.split(|b| *b == 0).next().unwrap_or_default()).into_owned();
                let file = std::fs::read_link(e.path().join("exe")).unwrap_or_default();
                let names = [base(&started), base(file.to_str().unwrap_or_default())];
                let title = names.into_iter().find(|n| name.len() == 15 && n.starts_with(&name)).unwrap_or(&name).to_string();
                let app = known.contains(&name.to_lowercase()) || names.iter().any(|n| known.contains(&n.to_lowercase()));
                all.push(Program { name, title, app });
            }
        }
    }
    all.sort_by_key(|p| (p.title.to_lowercase(), !p.app));
    all.dedup_by(|a, b| a.name == b.name);
    all
}

pub fn notify(title: &str, text: &str) {
    let (title, text) = (title.to_string(), text.to_string());
    std::thread::spawn(move || {
        #[cfg(target_os = "linux")]
        {
            use rv_dbus::{Bus, V};
            let body = [
                V::str("ryNet"),
                V::U32(0),
                V::str("network-vpn"),
                V::str(&title),
                V::str(&text),
                V::List("s".into(), vec![]),
                V::options(vec![]),
                V::I32(-1),
            ];
            let n = "org.freedesktop.Notifications";
            let sent = Bus::session().and_then(|mut b| b.call(n, "/org/freedesktop/Notifications", n, "Notify", &body, 5000));
            if sent.is_none() {
                detached("notify-send", &["-a", "ryNet", "-i", "network-vpn", &title, &text]);
            }
        }
        #[cfg(windows)]
        balloon(&title, &text);
        #[cfg(target_os = "macos")]
        if !crate::native::notify(&title, &text) {
            let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
            detached("osascript", &["-e", &format!("display notification {} with title {}", q(&text), q(&title))]);
        }
    });
}

#[cfg(windows)]
fn balloon(title: &str, text: &str) {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let put = |to: &mut [u16], text: &str| {
        let room = to.len() - 1;
        to[..room].iter_mut().zip(text.encode_utf16()).for_each(|(a, b)| *a = b);
    };
    unsafe {
        let me = GetModuleHandleW(null());
        let hwnd = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), me, null());
        let mut n: NOTIFYICONDATAW = std::mem::zeroed();
        n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        n.hWnd = hwnd;
        n.uFlags = NIF_ICON | NIF_TIP;
        n.hIcon = LoadIconW(me, 101 as _);
        n.dwInfoFlags = NIIF_USER;
        put(&mut n.szTip, "ryNet");
        put(&mut n.szInfoTitle, title);
        put(&mut n.szInfo, text);
        if Shell_NotifyIconW(NIM_ADD, &n) != 0 {
            n.uFlags = NIF_INFO;
            Shell_NotifyIconW(NIM_MODIFY, &n);
            std::thread::sleep(Duration::from_secs(6));
            Shell_NotifyIconW(NIM_DELETE, &n);
        }
        DestroyWindow(hwnd);
    }
}

pub fn notify_once(key: &str, title: &str, text: &str) {
    let file = store::path("notified.json");
    let mut o = store::read_json(&file);
    let now = now_ms();
    if now - long_of(&o, key) < 86_400_000 {
        return;
    }
    o.insert(key.into(), json!(now));
    store::write_json(&file, &o);
    notify(title, text);
}

pub fn agent() -> &'static str {
    static AGENT: OnceLock<String> = OnceLock::new();
    AGENT.get_or_init(|| format!("ryNet/{VERSION} ({})", system()))
}

pub fn system() -> String {
    #[cfg(windows)]
    {
        use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
        let mut v = unsafe { std::mem::zeroed::<windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW>() };
        v.dwOSVersionInfoSize = size_of_val(&v) as u32;
        unsafe { RtlGetVersion(&mut v) };
        if v.dwBuildNumber >= 22000 { "Windows 11".into() } else { format!("Windows {}", v.dwMajorVersion) }
    }
    #[cfg(target_os = "macos")]
    return format!("macOS {}", out("sw_vers", &["-productVersion"]).unwrap_or_default());
    #[cfg(target_os = "linux")]
    format!("Linux {}", std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim())
}

pub fn digest(file: &Path) -> Option<String> {
    let mut f = std::fs::File::open(file).ok()?;
    let mut h = ring::digest::Context::new(&ring::digest::SHA256);
    let mut b = vec![0u8; 256 << 10];
    loop {
        match f.read(&mut b).ok()? {
            0 => break,
            n => h.update(&b[..n]),
        }
    }
    Some(hex(h.finish().as_ref()))
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn firewall_ready() -> bool {
    if !cfg!(target_os = "linux") || out("firewall-cmd", &["--state"]).as_deref() != Some("running") {
        return true;
    }
    std::fs::read_to_string("/etc/firewalld/zones/trusted.xml").is_ok_and(|z| z.contains("name=\"rynet0\""))
        || out("firewall-cmd", &["--get-zone-of-interface=rynet0"]).as_deref() == Some("trusted")
}

#[cfg(target_os = "macos")]
pub fn grant_tun() -> Result<(), String> {
    let missing = || t("Не найден файл rynet-helper: переустановите ryNet", "The rynet-helper file wasn't found: reinstall ryNet");
    let helper = corelink::resource("rynet-helper", false).ok_or_else(missing)?;
    let app = helper.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).ok_or_else(missing)?.to_path_buf();
    if app.starts_with("/Volumes") || app.components().any(|c| c.as_os_str() == "AppTranslocation") {
        return Err(t(
            "Перетащите ryNet в папку «Программы» и откройте оттуда",
            "Drag ryNet to the Applications folder and open it from there",
        ));
    }
    let quoted = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"));
    let script = format!("{} install {} {}", quoted(&helper), quoted(&app), unsafe { libc::getuid() });
    let prompt =
        t("ryNet просит разрешение направлять через VPN все приложения.", "ryNet wants permission to send every app through the VPN.");
    let run = "do shell script (item 1 of argv) with prompt (item 2 of argv) with administrator privileges";
    let said = crate::native::admin(&script, &prompt).or_else(|| {
        run_for("osascript", &["-e", "on run argv", "-e", run, "-e", "end run", &script, &prompt], 300_000)
            .map(|(code, text)| if code == 0 { Ok(()) } else { Err(text) })
    });
    match said {
        Some(Ok(())) if rv_mac::installed() => Ok(()),
        Some(Err(text)) if text.contains("-128") => Err(t("Разрешение отменено", "Permission canceled")),
        Some(Err(text)) if !text.is_empty() => Err(text),
        _ => Err(t("Разрешение не выдано", "Permission not granted")),
    }
}

#[cfg(target_os = "linux")]
fn polkit_script() -> String {
    let rules = [
        (
            "49-rynet-resolved.rules",
            "/etc/polkit-1/rules.d",
            include_bytes!("../packaging/linux/polkit/49-rynet-resolved.rules").as_slice(),
        ),
        (
            "49-rynet-resolved.pkla",
            "/etc/polkit-1/localauthority/50-local.d",
            include_bytes!("../packaging/linux/polkit/49-rynet-resolved.pkla"),
        ),
    ];
    let parts: Vec<String> = rules
        .iter()
        .map(|(file, dir, data)| {
            format!("if [ -d {dir} ]; then echo {} | base64 -d > {dir}/{file} && chmod 644 {dir}/{file}; fi", b64(data))
        })
        .collect();
    format!("{{ {}; true; }}", parts.join("; "))
}

#[cfg(target_os = "linux")]
fn terminal() -> Option<Vec<&'static str>> {
    let all: [&[&str]; 8] = [
        &["foot"],
        &["kitty"],
        &["alacritty", "-e"],
        &["wezterm", "start", "--"],
        &["ghostty", "-e"],
        &["konsole", "-e"],
        &["gnome-terminal", "--wait", "--"],
        &["xterm", "-e"],
    ];
    all.iter().find(|c| which(c[0]).is_some()).map(|c| c.to_vec())
}

#[cfg(target_os = "linux")]
pub fn grant_tun() -> Result<(), String> {
    if std::env::var_os("RYNET_CORE").is_some_and(|e| !e.is_empty()) {
        return Err(t(
            "Задана переменная RYNET_CORE: права выдаются только службе из комплекта приложения. Уберите её и повторите",
            "RYNET_CORE is set: the permission is granted only to the service shipped with the app. Unset it and try again",
        ));
    }
    let missing = || t("Не найден файл rynet-core: переустановите ryNet", "The rynet-core file wasn't found: reinstall ryNet");
    let core = corelink::bundled().canonicalize().map_err(|_| missing())?;
    let sum = digest(&core).ok_or_else(missing)?;
    let q = quoted;
    let dst = corelink::GRANTED;
    let (dir, tmp) = (dst.rsplit_once('/').map_or("", |p| p.0), format!("{dst}.new"));
    let (dir, tmp) = (q(dir), q(&tmp));
    let script = [
        format!(
            "{{ mkdir -p {dir} && chown 0:0 {dir} && chmod 755 {dir} && rm -f {tmp} && cp -- {} {tmp} && test \"$(sha256sum {tmp} | cut -c1-64)\" = {} \
             && chown 0:0 {tmp} && chmod 755 {tmp} && setcap cap_net_admin,cap_net_raw+ep {tmp} && mv -f {tmp} {}; }} \
             || {{ rm -f {tmp}; echo 'ryNet: the core was not installed'; exit 1; }}",
            q(&core.to_string_lossy()),
            q(&sum),
            q(dst)
        ),
        polkit_script(),
        "if command -v firewall-cmd >/dev/null && firewall-cmd --state >/dev/null 2>&1; then firewall-cmd --permanent --zone=trusted --add-interface=rynet0 >/dev/null && firewall-cmd --reload >/dev/null; fi".into(),
        "if command -v ufw >/dev/null && ufw status 2>/dev/null | grep -q 'Status: active'; then ufw allow in on rynet0 >/dev/null; fi".into(),
    ]
    .join(" && ");
    let title = t("ryNet: разрешение режима «Весь трафик»", "ryNet: allowing “All traffic” mode");
    let in_terminal = as_root(&script, &title, t("Разрешение отменено", "Permission canceled"))?;
    let ready = (!in_terminal || firewall_ready()) && corelink::granted();
    ready.then_some(()).ok_or_else(|| t("Разрешение не выдано", "Permission not granted"))
}

#[cfg(target_os = "linux")]
fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[cfg(target_os = "linux")]
fn as_root(script: &str, title: &str, refused: String) -> Result<bool, String> {
    let ran = run_for("pkexec", &["sh", "-c", script], 300_000);
    let (code, text) = ran.unwrap_or((127, String::new()));
    if code == 0 {
        return Ok(false);
    }
    if code != 127 && !text.to_lowercase().contains("authentication agent") {
        return Err(if code == 126 || text.is_empty() { refused } else { text });
    }
    let Some(term) = terminal() else {
        return Err(format!("{BY_HAND}sudo sh -c {}", quoted(script)));
    };
    let ask = format!(
        "echo {}; sudo sh -c {} && echo {} || echo {}; sleep 2",
        quoted(title),
        quoted(script),
        quoted(&t("Готово", "Done")),
        quoted(&t("Не удалось", "Failed"))
    );
    let mut args = term[1..].to_vec();
    args.extend(["sh", "-c", &ask]);
    run_for(term[0], &args, 600_000);
    Ok(true)
}

#[cfg(windows)]
pub fn grant_tun() -> Result<(), String> {
    use rv_service::win;
    if !win::can_elevate() {
        return Err(t(
            "Режим «Весь трафик» работает только в учётной записи администратора Windows",
            "“All traffic” mode works only in a Windows administrator account",
        ));
    }
    let core = corelink::bundled();
    let dll = corelink::resource(rv_service::DLL, false)
        .ok_or_else(|| t("Не хватает файла wintun.dll: переустановите ryNet", "wintun.dll is missing: reinstall ryNet"))?;
    let sum = |f: &Path| {
        digest(f).ok_or_else(|| t("Не найден файл rynet-core: переустановите ryNet", "The rynet-core file wasn't found: reinstall ryNet"))
    };
    let args = format!(
        "--install --client {} --core-sum {} --dll-sum {} --lang {}",
        rv_service::quote(&win::my_path()),
        sum(&core)?,
        sum(&dll)?,
        if ru() { "ru" } else { "en" }
    );
    let why = match win::elevate(&core, &args) {
        Ok(0) if check_win_tun() => return Ok(()),
        Ok(code) => failure(code),
        Err(e) if e.raw_os_error() == Some(1223) => return Err(t("Разрешение отменено", "Permission canceled")),
        Err(e) => e.to_string(),
    };
    Err(t("Не удалось настроить службу VPN: %1", "Couldn't set up the VPN service: %1").replace("%1", &why))
}

#[cfg(windows)]
pub fn revocable() -> bool {
    true
}

#[cfg(windows)]
pub fn revoke_tun() -> Result<(), String> {
    use rv_service::win;
    let args = format!("--uninstall --client {} --lang {}", rv_service::quote(&win::my_path()), if ru() { "ru" } else { "en" });
    let why = match win::elevate(&corelink::bundled(), &args) {
        Ok(0) => return Ok(()),
        Ok(code) => failure(code),
        Err(e) if e.raw_os_error() == Some(1223) => return Err(t("Разрешение осталось", "Permission kept")),
        Err(e) => e.to_string(),
    };
    Err(t("Не удалось забрать разрешение: %1", "Couldn't remove the permission: %1").replace("%1", &why))
}

#[cfg(target_os = "linux")]
pub fn revocable() -> bool {
    Path::new(corelink::GRANTED).exists()
}

#[cfg(target_os = "linux")]
pub fn revoke_tun() -> Result<(), String> {
    let script = [
        format!("rm -f {0} {0}.new", corelink::GRANTED).as_str(),
        "rm -f /etc/polkit-1/rules.d/49-rynet-resolved.rules /etc/polkit-1/localauthority/50-local.d/49-rynet-resolved.pkla",
        "rmdir /usr/local/lib/rynet 2>/dev/null",
        "if command -v firewall-cmd >/dev/null && firewall-cmd --state >/dev/null 2>&1; then firewall-cmd --permanent --zone=trusted --remove-interface=rynet0 >/dev/null 2>&1 && firewall-cmd --reload >/dev/null 2>&1; fi",
        "if command -v ufw >/dev/null; then ufw delete allow in on rynet0 >/dev/null 2>&1; fi",
        "true",
    ]
    .join("; ");
    let title = t("ryNet: отмена разрешения режима «Весь трафик»", "ryNet: removing “All traffic” permission");
    as_root(&script, &title, t("Разрешение осталось", "Permission kept"))?;
    (!revocable()).then_some(()).ok_or_else(|| t("Разрешение осталось", "Permission kept"))
}

#[cfg(target_os = "macos")]
pub fn revocable() -> bool {
    rv_mac::installed()
}

#[cfg(target_os = "macos")]
pub fn revoke_tun() -> Result<(), String> {
    rv_mac::remove().map_err(|e| t("Не удалось забрать разрешение: %1", "Couldn't remove the permission: %1").replace("%1", &e.to_string()))
}

#[cfg(windows)]
fn failure(code: i32) -> String {
    use rv_service::Step;
    let Some((step, os)) = Step::of(code) else { return t("код %1", "code %1").replace("%1", &code.to_string()) };
    let what = match step {
        Step::Rights => t("нет прав администратора", "no administrator rights"),
        Step::Copy => t("файлы не скопировались в Program Files", "the files weren't copied to Program Files"),
        Step::Changed => t("файлы изменились во время установки, повторите", "the files changed during the setup, try again"),
        Step::Stop => t("прежняя служба ryNet не остановилась", "the previous ryNet service didn't stop"),
        Step::Replace => {
            t("файлы прежней службы ryNet заняты другой программой", "the previous ryNet service's files are in use by another app")
        }
        Step::Service => t("служба не установилась", "the service wasn't installed"),
        Step::Remove => t("служба не удалилась", "the service wasn't removed"),
    };
    if os == 0 { what } else { format!("{what}: {}", std::io::Error::from_raw_os_error(os)) }
}

#[cfg(windows)]
pub fn check_win_tun() -> bool {
    use rv_service::{Way, win};
    let (me, Ok(dir)) = (win::my_path(), win::folder()) else { return false };
    let task = || {
        std::fs::read_to_string(dir.join("client.txt")).is_ok_and(|c| rv_service::same_path(c.trim_start_matches('\u{feff}'), &me))
            && matches!(run_for("schtasks", &["/query", "/tn", rv_service::TASK], 10_000), Some((0, _)))
    };
    let same_files = || {
        corelink::same_file(&corelink::bundled(), &dir.join(rv_service::CORE))
            && corelink::resource(rv_service::DLL, false).is_some_and(|dll| corelink::same_file(&dll, &dir.join(rv_service::DLL)))
    };
    win::can_elevate() && rv_service::way(win::ready(&me), task, same_files) != Way::Ask
}

#[cfg(not(windows))]
pub fn check_win_tun() -> bool {
    false
}

#[cfg(windows)]
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[cfg(windows)]
pub fn narrow(w: &[u16]) -> String {
    String::from_utf16_lossy(&w[..w.iter().position(|c| *c == 0).unwrap_or(w.len())])
}

#[cfg(windows)]
pub fn titlebar(hwnd: isize, dark: bool, rgb: u32) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    let set = |what: u32, v: u32| unsafe {
        DwmSetWindowAttribute(hwnd as _, what, (&raw const v).cast(), 4);
    };
    set(20, dark as u32);
    set(35, (rgb >> 16) & 0xff | rgb & 0xff00 | (rgb & 0xff) << 16);
    set(36, if dark { 0xff_ffff } else { 0 });
}

#[cfg(target_os = "macos")]
pub fn titlebar(view: *mut std::ffi::c_void, rgb: u32) {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    let part = |at: u32| f64::from((rgb >> at) & 0xff) / 255.0;
    unsafe {
        let window: *mut AnyObject = msg_send![view.cast::<AnyObject>(), window];
        if window.is_null() {
            return;
        }
        let color: *mut AnyObject = msg_send![class!(NSColor), colorWithSRGBRed: part(16), green: part(8), blue: part(0), alpha: 1.0f64];
        let _: () = msg_send![window, setBackgroundColor: color];
        let _: () = msg_send![window, setTitlebarAppearsTransparent: true];
    }
}

#[cfg(windows)]
pub mod reg {
    use super::{narrow, wide};
    use windows_sys::Win32::System::Registry::*;

    #[derive(Clone, Debug, PartialEq)]
    pub enum Val {
        Text(String),
        Num(u32),
    }

    fn read_in(root: HKEY, key: &str, name: &str) -> Option<Val> {
        let (k, n) = (wide(key), wide(name));
        let (mut kind, mut len) = (0u32, 0u32);
        unsafe {
            let any = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_RT_REG_DWORD | RRF_NOEXPAND;
            if RegGetValueW(root, k.as_ptr(), n.as_ptr(), any, &mut kind, std::ptr::null_mut(), &mut len) != 0 {
                return None;
            }
            let mut b = vec![0u16; len as usize / 2 + 2];
            if RegGetValueW(root, k.as_ptr(), n.as_ptr(), any, &mut kind, b.as_mut_ptr().cast(), &mut len) != 0 {
                return None;
            }
            Some(if kind == REG_DWORD { Val::Num(b[0] as u32 | (b[1] as u32) << 16) } else { Val::Text(narrow(&b)) })
        }
    }

    pub fn get(key: &str, name: &str) -> Option<Val> {
        read_in(HKEY_CURRENT_USER, key, name)
    }

    pub fn text(key: &str, name: &str) -> Option<String> {
        match get(key, name)? {
            Val::Text(s) => Some(s),
            Val::Num(_) => None,
        }
    }

    pub fn machine_text(key: &str, name: &str) -> Option<String> {
        match read_in(HKEY_LOCAL_MACHINE, key, name)? {
            Val::Text(s) => Some(s),
            Val::Num(_) => None,
        }
    }

    pub fn num(key: &str, name: &str) -> Option<u32> {
        match get(key, name)? {
            Val::Num(n) => Some(n),
            Val::Text(_) => None,
        }
    }

    pub fn bytes(key: &str, name: &str) -> Option<Vec<u8>> {
        let (k, n, mut len) = (wide(key), wide(name), 256u32);
        let mut b = vec![0u8; len as usize];
        let none = std::ptr::null_mut();
        let r =
            unsafe { RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), RRF_RT_REG_BINARY, none, b.as_mut_ptr().cast(), &mut len) };
        b.truncate(len as usize);
        (r == 0).then_some(b)
    }

    pub fn set(key: &str, name: &str, v: &Val) -> bool {
        let (k, n) = (wide(key), wide(name));
        unsafe {
            match v {
                Val::Text(s) => {
                    let w = wide(s);
                    RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_SZ, w.as_ptr().cast(), w.len() as u32 * 2) == 0
                }
                Val::Num(d) => RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_DWORD, (&raw const *d).cast(), 4) == 0,
            }
        }
    }

    pub fn set_text(key: &str, name: &str, v: &str) -> bool {
        set(key, name, &Val::Text(v.into()))
    }

    pub fn remove(key: &str, name: &str) -> bool {
        let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr()) };
        r == 0 || r == 2
    }

    pub fn remove_key(key: &str) {
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr()) };
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_name_their_program() {
        let of = |exec: &str| shortcut(&format!("[Desktop Entry]\nName=X\nExec={exec}\n\n[Desktop Action new]\nExec=other\n"));
        assert_eq!(of("/usr/bin/Telegram -- %u").as_deref(), Some("telegram"));
        assert_eq!(of("env A=1 \"/opt/some/code\" %F").as_deref(), Some("code"));
        assert_eq!(of("/usr/bin/flatpak run --command=zen org.zen %U").as_deref(), Some("zen"));
        assert_eq!(of("sh -c \"x\""), None);
        assert_eq!(of("htop\nNoDisplay=true"), None);
    }
}
