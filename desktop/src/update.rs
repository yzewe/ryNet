use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::endpoints::{DOWNLOAD_PAGE, DOWNLOADS_HOST};
use crate::re;
use crate::util::*;
use crate::{net, platform, store};

pub const MAX_RELEASES: u64 = 64 << 10;
pub const MAX_DOWNLOADS: u64 = 256 << 10;
const MAX_FILE: u64 = 300 << 20;
const MAX_CHANGELOG: usize = 4000;
pub const EVERY_MS: i64 = 24 * 3600 * 1000;
pub const RETRY_MS: i64 = 3600 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Install {
    Unknown,
    Msi,
    Setup,
    Portable,
    Deb,
    Rpm,
    Pacman,
    AppImage,
    Tar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Idle,
    Load(i32),
    Install,
    Done,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub version: String,
    pub changelog: String,
    pub post: String,
    pub file: String,
    pub link: String,
    pub sha256: String,
}

fn hex64(s: &str) -> bool {
    re!("^[0-9a-f]{64}$").is_match(s)
}

fn post_link(text: &str) -> String {
    let s = text.trim();
    let good = s.len() <= 300 && s.bytes().all(|b| b > 0x20 && b < 0x7f) && s.strip_prefix("https://t.me/").is_some_and(|p| !p.is_empty());
    if good { s.to_string() } else { String::new() }
}

fn our_host(url: &str) -> bool {
    url.strip_prefix(&format!("https://{DOWNLOADS_HOST}/")).is_some_and(|p| re!("^[A-Za-z0-9._/-]+$").is_match(p))
}

pub fn parse_version(text: &str) -> Option<Vec<u32>> {
    let s = text.trim();
    re!(r"^[0-9]{1,6}(\.[0-9]{1,6}){0,3}$").is_match(s).then(|| s.split('.').filter_map(|p| p.parse().ok()).collect())
}

pub fn newer(have: &str, latest: &str) -> bool {
    let (Some(mut a), Some(mut b)) = (parse_version(have), parse_version(latest)) else { return false };
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    b > a
}

fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c as u32,
            0xad | 0x600..=0x605 | 0x61c | 0x6dd | 0x70f | 0x180e | 0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x206f
            | 0xfeff | 0xfff9..=0xfffb | 0xe000..=0xf8ff | 0x1d173..=0x1d17a | 0xe0000..=0xe0fff | 0xf0000..=0x10ffff)
}

pub fn clean_text(text: &str, max: usize) -> String {
    let flat = text.replace("\r\n", "\n");
    let mut out = String::new();
    for c in flat.chars() {
        match c {
            '\r' | '\n' | '\u{2028}' | '\u{2029}' => out.push('\n'),
            '\t' => out.push(' '),
            '\u{200d}' => out.push(c),
            c if hidden(c) => {}
            c => out.push(c),
        }
    }
    let out = re!(r"\n{3,}").replace_all(out.trim(), "\n\n").into_owned();
    if out.chars().count() > max { format!("{}…", left(&out, max).trim()) } else { out }
}

pub fn parse_release(body: &[u8]) -> Option<Found> {
    let doc: Value = serde_json::from_slice(body).ok()?;
    let pc = doc.get("pc")?.as_object()?;
    let version = text_of(pc, "version").filter(|v| parse_version(v).is_some())?;
    Some(Found {
        version: version.trim().to_string(),
        changelog: clean_text(&str_of(pc, "changelog"), MAX_CHANGELOG),
        post: post_link(&str_of(pc, "url")),
        link: DOWNLOAD_PAGE.into(),
        ..Default::default()
    })
}

pub fn alias(install: Install) -> &'static str {
    match install {
        Install::Msi => "/windows/latest.msi",
        Install::Setup => "/windows/latest.exe",
        Install::Portable => "/windows/portable/latest.zip",
        Install::Deb => "/linux/latest.deb",
        Install::Rpm => "/linux/latest.rpm",
        Install::Pacman => "/linux/latest.pkg.tar.zst",
        Install::AppImage => "/linux/latest.AppImage",
        Install::Tar => "/linux/latest.tar.gz",
        Install::Unknown => "",
    }
}

fn file_matches(install: Install, version: &str, file: &str) -> bool {
    let (head, tail) = match install {
        Install::Msi => ("ryNet-", ".msi"),
        Install::Setup => ("ryNet-", "-setup.exe"),
        Install::Portable => ("ryNet-", "-portable.zip"),
        Install::Deb => ("rynet_", "_amd64.deb"),
        Install::Rpm => ("rynet-", ".x86_64.rpm"),
        Install::Pacman => ("rynet-", "-x86_64.pkg.tar.zst"),
        Install::AppImage => ("ryNet-", "-x86_64.AppImage"),
        Install::Tar => ("ryNet-linux-", ".tar.gz"),
        Install::Unknown => return false,
    };
    let Some(mid) = file.strip_prefix(head).and_then(|f| f.strip_suffix(tail)).and_then(|f| f.strip_prefix(version)) else { return false };
    if matches!(install, Install::Deb | Install::Rpm | Install::Pacman) { re!("^-[0-9]+$").is_match(mid) } else { mid.is_empty() }
}

pub fn parse_download(body: &[u8], install: Install, version: &str) -> Option<(String, String, String)> {
    let want = alias(install);
    if want.is_empty() {
        return None;
    }
    let doc: Value = serde_json::from_slice(body).ok()?;
    let o = doc.as_array()?.iter().filter_map(Value::as_object).find(|o| str_of(o, "alias") == want)?;
    let (file, sha) = (str_of(o, "file"), str_of(o, "sha256").to_lowercase());
    if !file_matches(install, version, &file) || !hex64(&sha) {
        return None;
    }
    let direct = format!("https://{DOWNLOADS_HOST}/releases/{sha}/{file}");
    let by_alias = format!("https://{DOWNLOADS_HOST}{want}");
    let link = if str_of(o, "path") == format!("/releases/{sha}/{file}") && our_host(&direct) {
        direct
    } else if str_of(o, "url") == by_alias && our_host(&by_alias) {
        by_alias
    } else {
        return None;
    };
    Some((file, sha, link))
}

#[cfg(any(windows, test))]
fn windows_install(portable: bool, exe_dir: &str, msi: &str, inno: &str) -> Install {
    let clean = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let same = |a: &str| !a.is_empty() && !exe_dir.is_empty() && clean(a) == clean(exe_dir);
    match (portable, same(msi), same(inno)) {
        (true, ..) => Install::Portable,
        (_, true, _) => Install::Msi,
        (.., true) => Install::Setup,
        _ => Install::Unknown,
    }
}

#[cfg(any(not(windows), test))]
fn linux_install(app_image: bool, exe: &str, home: &str, owner: &str) -> Install {
    if app_image {
        return Install::AppImage;
    }
    if !home.is_empty() && exe.starts_with(&format!("{}/.local/opt/rynet/", home.trim_end_matches('/'))) {
        return Install::Tar;
    }
    match (exe.starts_with("/opt/rynet/"), owner) {
        (true, "deb") => Install::Deb,
        (true, "rpm") => Install::Rpm,
        (true, "pacman") => Install::Pacman,
        _ => Install::Unknown,
    }
}

#[cfg(windows)]
pub const INNO: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{6D3CF723-5E4D-4F5F-B44D-FB1F5669DC88}_is1";

#[cfg(windows)]
pub fn detect() -> Install {
    use platform::reg;
    let msi = reg::text(r"Software\yzewe\ryNet", "InstallDir").unwrap_or_default();
    let inno = reg::text(INNO, "Inno Setup: App Path").filter(|p| !p.is_empty()).or_else(|| reg::machine_text(INNO, "Inno Setup: App Path"));
    windows_install(store::portable_dir().is_some(), &store::exe_dir().to_string_lossy(), &msi, &inno.unwrap_or_default())
}

#[cfg(not(windows))]
pub fn detect() -> Install {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Install::Unknown;
    }
    let exe = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
    let app_image = std::env::var_os("APPIMAGE").is_some_and(|a| !a.is_empty());
    let mut owner = "";
    if !app_image && exe.starts_with("/opt/rynet/") {
        let tools = [("dpkg-query", "-S", "deb"), ("rpm", "-qf", "rpm"), ("pacman", "-Qo", "pacman")];
        owner = tools.iter().find(|(p, a, _)| platform::out_for(p, &[a, &exe], 5000).is_some()).map_or("", |x| x.2);
    }
    linux_install(app_image, &exe, &store::home().to_string_lossy(), owner)
}

fn package(file: &str) -> bool {
    [".deb", ".rpm", ".pkg.tar.zst"].iter().any(|x| file.ends_with(x))
}

pub fn download(f: &Found, proxy: Option<i64>, progress: impl Fn(i32)) -> Result<PathBuf, String> {
    let to = if f.file.ends_with(".AppImage") {
        PathBuf::from(format!("{}.new", platform::launcher().display()))
    } else {
        let dir = store::dir().join("update");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        dir.join(&f.file)
    };
    let save = |p| net::save(&f.link, &to, MAX_FILE, p, &progress);
    let got = proxy.map_or(Err(String::new()), |p| save(Some(p))).or_else(|_| save(None)).and_then(|()| {
        let same = platform::digest(&to).is_some_and(|d| d == f.sha256);
        let wrong = || t("контрольная сумма скачанного файла не совпала", "the downloaded file's checksum doesn't match");
        same.then_some(()).ok_or_else(wrong)
    });
    if let Err(e) = got {
        let _ = std::fs::remove_file(&to);
        return Err(e);
    }
    Ok(to)
}

pub fn install(f: &Found, file: &Path) -> Result<bool, String> {
    if package(&f.file) {
        let r = platform::install_package(file, &f.sha256);
        let _ = std::fs::remove_file(file);
        return r.map(|()| true);
    }
    if f.file.ends_with(".AppImage") {
        platform::make_executable(file);
        return std::fs::rename(file, platform::launcher()).map(|()| true).map_err(|e| e.to_string());
    }
    platform::open(&file.to_string_lossy());
    Ok(false)
}

impl Found {
    pub fn installs(&self) -> bool {
        let image = self.file.ends_with(".AppImage") && std::env::var_os("APPIMAGE").is_some();
        let windows = cfg!(windows) && (self.file.ends_with(".msi") || self.file.ends_with("-setup.exe"));
        !self.sha256.is_empty() && (image || windows || cfg!(target_os = "linux") && package(&self.file))
    }

    pub fn to_json(&self) -> Value {
        json!({
            "version": self.version, "changelog": self.changelog, "post": self.post,
            "file": self.file, "link": self.link, "sha256": self.sha256,
        })
    }

    pub fn from_json(o: &Obj) -> Option<Found> {
        let mut f = Found {
            version: str_of(o, "version"),
            changelog: clean_text(&str_of(o, "changelog"), MAX_CHANGELOG),
            post: post_link(&str_of(o, "post")),
            link: str_of(o, "link"),
            ..Default::default()
        };
        parse_version(&f.version)?;
        if f.link == DOWNLOAD_PAGE {
            return Some(f);
        }
        (f.file, f.sha256) = (str_of(o, "file"), str_of(o, "sha256"));
        (hex64(&f.sha256) && !f.file.is_empty() && !f.file.contains(['/', '\\']) && our_host(&f.link)).then_some(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("1.2.9", "1.3"));
        assert!(!newer("1.3", "1.3.0"));
        assert!(!newer("1.3", "x"));
        assert!(newer("0.14.0", "0.14.0.1"));
    }

    #[test]
    fn installs() {
        assert_eq!(windows_install(false, "C:\\Apps\\ryNet", "c:/apps/rynet/", ""), Install::Msi);
        assert_eq!(windows_install(false, "C:\\Apps\\ryNet", "", "C:\\Apps\\ryNet"), Install::Setup);
        assert_eq!(windows_install(true, "C:\\x", "", ""), Install::Portable);
        assert_eq!(linux_install(false, "/opt/rynet/rynet", "/home/a", "pacman"), Install::Pacman);
        assert_eq!(linux_install(false, "/home/a/.local/opt/rynet/rynet", "/home/a", ""), Install::Tar);
        assert_eq!(linux_install(true, "/tmp/x", "/home/a", ""), Install::AppImage);
    }

    #[test]
    fn downloads() {
        let sha = "a".repeat(64);
        let list = json!([{"alias": "/linux/latest.deb", "file": "rynet_1.4.0-1_amd64.deb", "sha256": sha,
            "path": format!("/releases/{sha}/rynet_1.4.0-1_amd64.deb")}]);
        let body = list.to_string().into_bytes();
        let got = parse_download(&body, Install::Deb, "1.4.0").unwrap();
        assert_eq!(got.2, format!("https://{DOWNLOADS_HOST}/releases/{sha}/rynet_1.4.0-1_amd64.deb"));
        assert!(parse_download(&body, Install::Deb, "1.5.0").is_none());
        assert!(parse_download(&body, Install::Rpm, "1.4.0").is_none());
    }

    #[test]
    fn texts() {
        assert_eq!(clean_text("a\r\n\r\n\r\n\r\nb\u{202e}\t c ", 100), "a\n\nb  c");
        assert_eq!(clean_text("abcdef", 3), "abc…");
        assert_eq!(post_link("https://t.me/rynet/5"), "https://t.me/rynet/5");
        assert_eq!(post_link("https://t.me.evil/5"), "");
    }
}
