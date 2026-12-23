use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{Value, json};

use crate::model::{Settings, Sub};
use crate::re;
use crate::util::*;

fn env(k: &str) -> Option<PathBuf> {
    std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub fn home() -> PathBuf {
    env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_else(|| ".".into())
}

pub fn xdg(k: &str, fallback: &str) -> PathBuf {
    env(k).unwrap_or_else(|| home().join(fallback))
}

fn owner_only(_dir: &Path) {
    #[cfg(unix)]
    let _ = std::fs::set_permissions(_dir, std::os::unix::fs::PermissionsExt::from_mode(0o700));
}

pub fn user_dir() -> PathBuf {
    let base = if cfg!(windows) { xdg("APPDATA", "AppData/Roaming") } else { xdg("XDG_CONFIG_HOME", ".config") };
    let d = base.join("rynet");
    let _ = std::fs::create_dir_all(&d);
    owner_only(&d);
    d
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_else(|| ".".into())
}

pub fn portable_dir() -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let d = exe_dir().join("data");
        let probe = d.join(".write");
        let ok = d.is_dir() && std::fs::write(&probe, "").is_ok();
        let _ = std::fs::remove_file(probe);
        ok.then_some(d)
    })
    .as_deref()
}

pub fn dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let base = portable_dir().map_or_else(user_dir, Path::to_path_buf);
        let _ = std::fs::create_dir_all(base.join("subs"));
        owner_only(&base);
        base
    })
}

pub fn path(name: &str) -> PathBuf {
    dir().join(name)
}

pub fn write(file: &Path, data: &[u8]) -> bool {
    use std::io::Write;
    let tmp = file.with_extension("tmp");
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let done = o.open(&tmp).and_then(|mut f| {
        f.write_all(data)?;
        f.sync_all()
    });
    done.and_then(|()| std::fs::rename(&tmp, file)).is_ok()
}

pub fn read_json(file: &Path) -> Obj {
    std::fs::read_to_string(file).ok().and_then(|t| parse_object(&t)).unwrap_or_default()
}

pub fn write_json(file: &Path, o: &Obj) -> bool {
    write(file, &serde_json::to_vec(o).unwrap_or_default())
}

pub fn load() -> (Vec<Sub>, Settings) {
    let index = read_json(&path("desktop.json"));
    let mut subs: Vec<Sub> = array(index.get("subs")).iter().filter_map(Value::as_object).filter_map(Sub::from).collect();
    for s in subs.iter_mut().filter(|s| s.is_local()) {
        s.title = Some(crate::local::title());
    }
    (subs, index.get("settings").and_then(Value::as_object).map(Settings::from).unwrap_or_default())
}

pub fn save(subs: &[Sub], settings: &Settings) {
    let subs: Vec<Value> = subs.iter().map(|s| Value::Object(s.to_json())).collect();
    let text = serde_json::to_string_pretty(&json!({"subs": subs, "settings": settings.to_json()}));
    write(&path("desktop.json"), text.unwrap_or_default().as_bytes());
}

fn body_file(id: &str) -> Result<PathBuf, String> {
    if !re!("^[A-Za-z0-9_-]{1,128}$").is_match(id) {
        return Err(t("Неверный идентификатор подписки", "Invalid subscription ID"));
    }
    Ok(path(&format!("subs/{id}.txt")))
}

pub fn body(id: &str) -> Option<String> {
    std::fs::read(body_file(id).ok()?).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

pub fn save_body(id: &str, text: &str) -> Result<(), String> {
    if write(&body_file(id)?, text.as_bytes()) {
        Ok(())
    } else {
        Err(t("Не удалось сохранить подписку", "Couldn't save the subscription"))
    }
}

pub fn remove_body(id: &str) {
    if let Ok(f) = body_file(id) {
        let _ = std::fs::remove_file(f);
    }
}

pub fn window() -> Option<(i64, i64, bool)> {
    let o = parse_object(&std::fs::read_to_string(path("window.json")).ok()?)?;
    let (w, h) = (int_of(&o, "w", 0), int_of(&o, "h", 0));
    ((300..=10000).contains(&w) && (300..=10000).contains(&h)).then(|| (w, h, bool_of(&o, "max", false)))
}

pub fn save_window(w: i64, h: i64, max: bool) {
    write(&path("window.json"), json!({"w": w, "h": h, "max": max}).to_string().as_bytes());
}
