use std::sync::{Mutex, OnceLock};

pub fn available() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(sys::available)
}

static LOCK: Mutex<sys::State> = Mutex::new(sys::EMPTY);

pub fn enable(port: i64) -> bool {
    if !(1..=65535).contains(&port) {
        return false;
    }
    let mut s = LOCK.lock().unwrap();
    let ok = sys::enable(&mut s, port);
    if !ok && !cfg!(windows) {
        sys::disable(&mut s);
    }
    ok
}

pub fn disable() {
    sys::disable(&mut LOCK.lock().unwrap());
}

pub fn recover() {
    sys::recover(&mut LOCK.lock().unwrap());
}

#[cfg(windows)]
mod sys {
    use crate::platform::reg::{self, Val};
    use windows_sys::Win32::Networking::WinInet::{INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED, InternetSetOptionW};

    pub type State = Option<Vec<(&'static str, Val)>>;
    pub const EMPTY: State = None;

    const INTERNET: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";
    const BACKUP: &str = r"Software\ryNet\ProxyBackup";
    const ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
    const RESTORE: &str = "ryNet proxy restore";
    const VALUES: [&str; 4] = ["ProxyEnable", "ProxyServer", "ProxyOverride", "AutoConfigURL"];

    pub fn available() -> bool {
        true
    }

    fn told() {
        unsafe {
            InternetSetOptionW(std::ptr::null(), INTERNET_OPTION_SETTINGS_CHANGED, std::ptr::null(), 0);
            InternetSetOptionW(std::ptr::null(), INTERNET_OPTION_REFRESH, std::ptr::null(), 0);
        }
    }

    fn saved(key: &str) -> Vec<(&'static str, Val)> {
        VALUES.iter().filter_map(|n| Some((*n, reg::get(key, n)?))).collect()
    }

    fn plan(on: bool) {
        if on {
            let exe = std::env::current_exe().unwrap_or_default();
            reg::set_text(ONCE, RESTORE, &format!("\"{}\" --restore-proxy", exe.display()));
        } else {
            reg::remove(ONCE, RESTORE);
        }
    }

    pub fn enable(s: &mut State, port: i64) -> bool {
        let ours = format!("http=127.0.0.1:{port};https=127.0.0.1:{port};socks=127.0.0.1:{port}");
        let held = reg::get(BACKUP, "ours").is_some();
        let prev = s.get_or_insert_with(|| saved(if held { BACKUP } else { INTERNET }));
        reg::remove_key(BACKUP);
        prev.iter().for_each(|(k, v)| {
            reg::set(BACKUP, k, v);
        });
        reg::set_text(BACKUP, "ours", &ours);
        plan(true);
        let ok = reg::set_text(INTERNET, "ProxyServer", &ours)
            && reg::set_text(INTERNET, "ProxyOverride", "<local>")
            && reg::set(INTERNET, "ProxyEnable", &Val::Num(1))
            && reg::remove(INTERNET, "AutoConfigURL");
        told();
        ok
    }

    fn restore(prev: &[(&'static str, Val)]) -> bool {
        if reg::text(INTERNET, "ProxyServer") != reg::text(BACKUP, "ours") {
            return true;
        }
        let mut ok = true;
        for n in VALUES {
            match prev.iter().find(|(k, _)| *k == n) {
                Some((_, v)) => ok &= reg::set(INTERNET, n, v),
                None if n != "AutoConfigURL" => ok &= reg::remove(INTERNET, n),
                None => {}
            }
        }
        told();
        ok
    }

    pub fn disable(s: &mut State) {
        if s.as_deref().is_some_and(restore) {
            *s = None;
            reg::remove_key(BACKUP);
            plan(false);
        }
    }

    pub fn recover(s: &mut State) {
        if s.is_none() && reg::get(BACKUP, "ours").is_some() && restore(&saved(BACKUP)) {
            reg::remove_key(BACKUP);
            plan(false);
        }
    }
}

#[cfg(target_os = "macos")]
mod sys {
    use crate::platform::out;
    use crate::store;
    use serde_json::{Value, json};

    pub struct Old {
        service: String,
        kind: String,
        on: bool,
        server: String,
        port: String,
    }

    pub type State = Option<Vec<Old>>;
    pub const EMPTY: State = None;
    const KINDS: [&str; 3] = ["webproxy", "securewebproxy", "socksfirewallproxy"];

    pub fn available() -> bool {
        std::path::Path::new("/usr/sbin/networksetup").exists()
    }

    fn ns(args: &[&str]) -> bool {
        out("networksetup", args).is_some()
    }

    fn services() -> Vec<String> {
        let all = out("networksetup", &["-listallnetworkservices"]).unwrap_or_default();
        all.lines().skip(1).filter(|l| !l.starts_with('*') && !l.trim().is_empty()).map(|l| l.trim().to_string()).collect()
    }

    fn backup() -> std::path::PathBuf {
        store::path("proxy-backup.json")
    }

    fn read(service: &str, kind: &str) -> Option<Old> {
        let v = out("networksetup", &[&format!("-get{kind}"), service])?;
        let get = |k: &str| {
            v.lines().filter_map(|l| l.split_once(':')).find(|(n, _)| n.trim() == k).map_or(String::new(), |(_, v)| v.trim().to_string())
        };
        Some(Old { service: service.into(), kind: kind.into(), on: get("Enabled") == "Yes", server: get("Server"), port: get("Port") })
    }

    pub fn enable(s: &mut State, port: i64) -> bool {
        let services = services();
        if services.is_empty() {
            return false;
        }
        if s.is_none() {
            let prev: Option<Vec<Old>> = services.iter().flat_map(|v| KINDS.map(|k| read(v, k))).collect();
            let Some(prev) = prev else { return false };
            let was: Value = prev.iter().map(|o| json!([o.service, o.kind, o.on, o.server, o.port])).collect();
            store::write(&backup(), json!({ "port": port, "was": was }).to_string().as_bytes());
            *s = Some(prev);
        }
        let port = port.to_string();
        services.iter().all(|v| {
            KINDS.iter().all(|k| ns(&[&format!("-set{k}"), v, "127.0.0.1", &port]))
                && ns(&[
                    "-setproxybypassdomains",
                    v,
                    "localhost",
                    "127.0.0.0/8",
                    "::1",
                    "10.0.0.0/8",
                    "172.16.0.0/12",
                    "192.168.0.0/16",
                    "*.local",
                ])
        })
    }

    pub fn disable(s: &mut State) {
        let Some(prev) = s else { return };
        let mut ok = true;
        for p in prev.iter() {
            ok &= if p.on && !p.server.is_empty() {
                ns(&[&format!("-set{}", p.kind), &p.service, &p.server, &p.port])
            } else {
                ns(&[&format!("-set{}state", p.kind), &p.service, "off"])
            };
        }
        if ok {
            *s = None;
            let _ = std::fs::remove_file(backup());
        }
    }

    pub fn recover(s: &mut State) {
        if s.is_some() || !backup().exists() {
            return;
        }
        let saved = Value::Object(store::read_json(&backup()));
        let port = saved["port"].as_i64().unwrap_or(0).to_string();
        let ours = |o: &Old| read(&o.service, &o.kind).is_some_and(|n| n.on && n.server == "127.0.0.1" && n.port == port);
        let one = |v: &Value| {
            let s = |i: usize| v[i].as_str().unwrap_or_default().to_string();
            Old { service: s(0), kind: s(1), on: v[2] == true, server: s(3), port: s(4) }
        };
        let was = saved["was"].as_array().into_iter().flatten().map(one);
        *s = Some(was.filter(ours).collect());
        disable(s);
    }
}

#[cfg(target_os = "linux")]
mod sys {
    use crate::platform::{out, which};
    use crate::store;
    use crate::util::*;
    use rv_dbus::{Bus, V};
    use serde_json::json;
    use std::path::PathBuf;

    pub type State = Option<Vec<(String, String)>>;
    pub const EMPTY: State = None;
    const KDE: [&str; 5] = ["httpProxy", "httpsProxy", "socksProxy", "NoProxyFor", "ProxyType"];
    const GNOME: &str = "org.gnome.system.proxy";

    fn backup() -> PathBuf {
        store::path("proxy-backup.json")
    }

    fn kde_tool(name: &str) -> Option<String> {
        if !std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase().contains("KDE") {
            return None;
        }
        ["6", "5"].iter().map(|v| format!("{name}{v}")).find(|n| which(n).is_some())
    }

    fn read(key: &str) -> Option<String> {
        if KDE.contains(&key) {
            let v = out(&kde_tool("kreadconfig")?, &["--file", "kioslaverc", "--group", "Proxy Settings", "--key", key])?;
            return Some(v.trim().to_string());
        }
        let (schema, name) = key.split_once('/')?;
        out("gsettings", &["get", schema, name])
    }

    fn write(key: &str, value: &str) -> bool {
        if KDE.contains(&key) {
            let Some(tool) = kde_tool("kwriteconfig") else { return false };
            let mut args = vec!["--file", "kioslaverc", "--group", "Proxy Settings", "--key", key];
            if value.is_empty() {
                args.push("--delete");
            }
            args.push(value);
            return out(&tool, &args).is_some();
        }
        key.split_once('/').is_some_and(|(schema, name)| out("gsettings", &["set", schema, name, value]).is_some())
    }

    fn gnome() -> bool {
        read(&format!("{GNOME}/mode")).is_some()
    }

    fn kde() -> bool {
        kde_tool("kwriteconfig").is_some() && kde_tool("kreadconfig").is_some()
    }

    pub fn available() -> bool {
        gnome() || kde()
    }

    fn own(port: i64) -> Vec<(String, String)> {
        let mut v = Vec::new();
        if gnome() {
            v.push((
                format!("{GNOME}/ignore-hosts"),
                "['localhost', '127.0.0.0/8', '::1', '10.0.0.0/8', '172.16.0.0/12', '192.168.0.0/16']".into(),
            ));
            for p in ["http", "https", "socks"] {
                v.push((format!("{GNOME}.{p}/host"), "'127.0.0.1'".into()));
                v.push((format!("{GNOME}.{p}/port"), port.to_string()));
            }
            v.push((format!("{GNOME}/mode"), "'manual'".into()));
        }
        if kde() {
            v.push(("httpProxy".into(), format!("http://127.0.0.1 {port}")));
            v.push(("httpsProxy".into(), format!("http://127.0.0.1 {port}")));
            v.push(("socksProxy".into(), format!("socks://127.0.0.1 {port}")));
            v.push(("NoProxyFor".into(), "localhost,127.0.0.0/8,::1,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16".into()));
            v.push(("ProxyType".into(), "1".into()));
        }
        v
    }

    fn write_all(values: &[(String, String)]) -> bool {
        let ok = values.iter().fold(true, |ok, (k, v)| write(k, v) && ok);
        if values.iter().any(|(k, _)| KDE.contains(&k.as_str()))
            && let Some(mut bus) = Bus::session()
        {
            bus.emit("/KIO/Scheduler", "org.kde.KIO.Scheduler", "reparseSlaveConfiguration", &[V::str("")]);
        }
        ok
    }

    pub fn enable(s: &mut State, port: i64) -> bool {
        let own = own(port);
        if own.is_empty() {
            return false;
        }
        if s.is_none() {
            let prev: Option<Vec<_>> = own.iter().map(|(k, _)| Some((k.clone(), read(k)?))).collect();
            let Some(prev) = prev else { return false };
            *s = Some(prev);
        }
        let values: Obj = s.iter().flatten().map(|(k, v)| (k.clone(), json!(v))).collect();
        store::write_json(&backup(), &object(json!({"port": port, "values": values})));
        write_all(&own)
    }

    pub fn disable(s: &mut State) {
        if s.as_deref().is_some_and(write_all) {
            *s = None;
            let _ = std::fs::remove_file(backup());
        }
    }

    pub fn recover(s: &mut State) {
        if s.is_some() || !backup().exists() {
            return;
        }
        let saved = store::read_json(&backup());
        let values = saved.get("values").and_then(|v| v.as_object()).cloned().unwrap_or_default();
        let ours = own(long_of(&saved, "port"));
        let prev: Vec<(String, String)> = ours
            .iter()
            .filter(|(k, v)| values.contains_key(k) && read(k).as_ref() == Some(v))
            .map(|(k, _)| (k.clone(), str_of(&values, k)))
            .collect();
        if write_all(&prev) {
            let _ = std::fs::remove_file(backup());
        }
    }
}
