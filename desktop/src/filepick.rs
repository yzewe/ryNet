use crate::app::App;
use crate::rt;
use crate::util::*;

pub struct Ask {
    pub save: bool,
    pub name: String,
    pub title: String,
    pub ext: &'static str,
}

fn patterns(ext: &str, gap: &str) -> String {
    ext.split(' ').map(|e| format!("*.{e}")).collect::<Vec<_>>().join(gap)
}

fn kind(ext: &str) -> String {
    if ext.contains(' ') { t("Картинки", "Images") } else { "ryNet".into() }
}

pub fn pick(ask: Ask, done: impl FnOnce(&mut App, String) + Send + 'static) {
    rt::spawn(move || sys::pick(&ask), done);
}

#[cfg(windows)]
mod sys {
    use super::*;
    use crate::platform::{narrow, wide};
    use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    pub fn pick(ask: &Ask) -> String {
        let filter: Vec<u16> = [kind(ask.ext), patterns(ask.ext, ";"), t("Все файлы", "All files"), "*.*".into()]
            .iter()
            .flat_map(|s| s.encode_utf16().chain([0]).collect::<Vec<_>>())
            .chain([0])
            .collect();
        let mut file = vec![0u16; 4096];
        if ask.save {
            let name = wide(&ask.name);
            file[..name.len()].copy_from_slice(&name);
        }
        let (title, ext) = (wide(&ask.title), wide(ask.ext));
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let mut o: OPENFILENAMEW = std::mem::zeroed();
            o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
            o.hwndOwner = GetForegroundWindow();
            o.lpstrFilter = filter.as_ptr();
            o.lpstrFile = file.as_mut_ptr();
            o.nMaxFile = file.len() as u32;
            o.lpstrTitle = title.as_ptr();
            o.Flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_HIDEREADONLY | OFN_PATHMUSTEXIST;
            let ok = if ask.save {
                o.lpstrDefExt = ext.as_ptr();
                o.Flags |= OFN_OVERWRITEPROMPT;
                GetSaveFileNameW(&mut o)
            } else {
                o.Flags |= OFN_FILEMUSTEXIST;
                GetOpenFileNameW(&mut o)
            };
            if ok != 0 { narrow(&file) } else { String::new() }
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use super::*;
    use crate::platform::{out_for, which};
    use crate::store;

    const LONG: u64 = 3_600_000;

    #[cfg(target_os = "linux")]
    fn portal(ask: &Ask) -> Option<String> {
        use rv_dbus::{Bus, V};
        let mut bus = Bus::session()?;
        let token = format!("rynet{}", random_id(12));
        let sender = bus.name.trim_start_matches(':').replace('.', "_");
        let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
        bus.listen("type='signal',interface='org.freedesktop.portal.Request',member='Response'");
        let glob = |p: &str| V::Tuple(vec![V::U32(0), V::str(p)]);
        let filter = |name: &str, l: Vec<V>| V::Tuple(vec![V::str(name), V::List("(us)".into(), l)]);
        let own = filter(&kind(ask.ext), patterns(ask.ext, " ").split(' ').map(glob).collect());
        let all = filter(&t("Все файлы", "All files"), vec![glob("*")]);
        let mut options = vec![("handle_token", V::str(&token)), ("filters", V::List("(sa(us))".into(), vec![own, all]))];
        if ask.save {
            options.push(("current_name", V::str(&ask.name)));
        }
        let member = if ask.save { "SaveFile" } else { "OpenFile" };
        let body = [V::str(""), V::str(&ask.title), V::options(options)];
        let dest = "org.freedesktop.portal.Desktop";
        let handle = bus.call(dest, "/org/freedesktop/portal/desktop", "org.freedesktop.portal.FileChooser", member, &body, 10_000)?;
        let given = handle.first().and_then(V::text).unwrap_or_default().to_string();
        let m = bus.wait(LONG, |m| m.member == "Response" && (m.path == path || m.path == given))?;
        let code = m.body.first().and_then(V::number)?;
        if code > 1.0 {
            return None;
        }
        let uri = m.body.get(1).and_then(|r| r.get("uris")).and_then(|u| u.items().first()).and_then(V::text).unwrap_or_default();
        Some(if code == 0.0 { percent_decode(uri.strip_prefix("file://").unwrap_or_default()) } else { String::new() })
    }

    #[cfg(target_os = "macos")]
    fn portal(ask: &Ask) -> Option<String> {
        let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let script = if ask.save {
            format!("POSIX path of (choose file name with prompt {} default name {})", q(&ask.title), q(&ask.name))
        } else {
            format!("POSIX path of (choose file with prompt {})", q(&ask.title))
        };
        Some(out_for("osascript", &["-e", &script], LONG).unwrap_or_default())
    }

    pub fn pick(ask: &Ask) -> String {
        if let Some(got) = portal(ask) {
            return got;
        }
        let home = store::home();
        let start = if ask.save { home.join(&ask.name) } else { home.join("") }.to_string_lossy().into_owned();
        let (globs, name, all) = (patterns(ask.ext, " "), kind(ask.ext), t("Все файлы", "All files"));
        let kde = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase().contains("KDE");
        let (zenity, kdialog) = (which("zenity").is_some(), which("kdialog").is_some());
        let got = if kdialog && (kde || !zenity) {
            let (mode, filter) = if ask.save {
                ("--getsavefilename", format!("{globs}|{name}"))
            } else {
                ("--getopenfilename", format!("{globs}|{name}\n*|{all}"))
            };
            out_for("kdialog", &["--title", &ask.title, mode, &start, &filter], LONG)
        } else if zenity {
            let (title, file) = (format!("--title={}", ask.title), format!("--filename={start}"));
            let (own, every) = (format!("--file-filter={name} | {globs}"), format!("--file-filter={all} | *"));
            let mut args = vec!["--file-selection", &title, &file, &own];
            args.push(if ask.save { "--save" } else { &every });
            out_for("zenity", &args, LONG)
        } else {
            None
        };
        got.unwrap_or_default().lines().rev().find(|l| l.starts_with('/')).unwrap_or_default().trim().to_string()
    }
}
