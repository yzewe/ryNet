use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use crate::art;
use crate::hct;
use crate::model::Settings;
#[cfg(not(target_os = "linux"))]
use crate::platform;

pub const BRAND: u32 = 0x106b57;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct System {
    pub dark: bool,
    pub seed: Option<u32>,
    pub shades: Option<(u32, u32)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Colors {
    pub dark: bool,
    pub bg: u32,
    pub side: u32,
    pub card: u32,
    pub hover: u32,
    pub sel: u32,
    pub line: u32,
    pub text: u32,
    pub text2: u32,
    pub text3: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub soft: u32,
    pub on_soft: u32,
    pub ok: u32,
    pub warn: u32,
    pub bad: u32,
    pub bad_soft: u32,
    pub menu: u32,
    pub lift: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Orb {
    pub fill: u32,
    pub line: u32,
    pub icon: u32,
}

pub fn orbs(c: &Colors) -> [Orb; 2] {
    let split = |x: u32| [(x >> 16) as u8, (x >> 8) as u8, x as u8];
    let (hue, sat) = art::hue_sat(split(c.accent));
    let (cool, dim) = art::hue_sat(split(hct::from(hct::hue(c.accent), 8.0, if c.dark { 30.0 } else { 90.0 })));
    let tone = |rgb: u32| {
        let rgb = split(rgb);
        let (h, s) = art::hue_sat(rgb);
        let v = rgb.into_iter().max().unwrap_or(0) as f32 / 255.0;
        let out = if s < 0.32 || sat < 0.12 {
            art::hsv(cool, s.min(dim + 0.04), v)
        } else if h <= 70.0 / 360.0 {
            art::hsv(art::warm(hue), s, v)
        } else {
            art::hsv(hue, s, v)
        };
        out.into_iter().fold(0, |all, x| all << 8 | x.round() as u32)
    };
    let orb = |fill, line, icon| Orb { fill: tone(fill), line: tone(line), icon: tone(icon) };
    if c.dark {
        [orb(0x2c2630, 0x8e8491, 0xccc4cc), orb(0x422636, 0xe89793, 0xf5f0f4)]
    } else {
        [orb(0xfffafa, 0x86787e, 0x4e4247), orb(0xfadade, 0xf0746c, 0x1e171a)]
    }
}

pub fn hex(s: &str) -> Option<u32> {
    let h = s.trim().trim_start_matches('#');
    (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten()
}

pub fn seed(s: &Settings, sys: &System) -> u32 {
    let own = || hex(&s.seed_color);
    if s.wallpaper_colors { sys.seed } else { None }.or_else(own).unwrap_or(BRAND)
}

static FLUENT: AtomicBool = AtomicBool::new(cfg!(windows));

pub fn fluent() -> bool {
    FLUENT.load(Relaxed)
}

#[cfg(target_os = "macos")]
static NATIVE: AtomicBool = AtomicBool::new(false);
#[cfg(target_os = "macos")]
static BROKEN: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "macos")]
pub fn native() -> bool {
    NATIVE.load(Relaxed)
}

#[cfg(not(target_os = "macos"))]
pub fn native() -> bool {
    false
}

#[cfg(target_os = "macos")]
pub fn plain() {
    NATIVE.store(false, Relaxed);
    BROKEN.store(true, Relaxed);
}

#[cfg(target_os = "macos")]
pub fn restyle(s: &Settings) -> bool {
    let on = std::env::var("RYNET_LOOK").as_deref() != Ok("own") && s.style == "windows" && styled();
    NATIVE.swap(on, Relaxed) != on
}

#[cfg(target_os = "macos")]
pub fn styled() -> bool {
    !BROKEN.load(Relaxed) && crate::native::available()
}

#[cfg(not(target_os = "macos"))]
pub fn restyle(s: &Settings) -> bool {
    let on = match std::env::var("RYNET_LOOK").as_deref() {
        Ok("fluent") => true,
        Ok("own") => false,
        Ok("windows") => s.style == "windows",
        _ => cfg!(windows) && s.style == "windows",
    };
    FLUENT.swap(on, Relaxed) != on
}

#[cfg(not(target_os = "macos"))]
pub fn styled() -> bool {
    cfg!(windows) || std::env::var("RYNET_LOOK").as_deref() == Ok("windows")
}

fn mix(under: u32, over: u32, alpha: f64) -> u32 {
    [16, 8, 0].iter().fold(0, |out, at| {
        let (a, b) = ((under >> at & 0xff) as f64, (over >> at & 0xff) as f64);
        out | ((a + (b - a) * alpha).round() as u32) << at
    })
}

fn windows(s: &Settings, sys: &System, dark: bool, black: bool) -> Colors {
    let h = hct::hue(seed(s, sys));
    let shades = if s.wallpaper_colors { sys.shades } else { None };
    let by = |b: u32, d: u32, l: u32| {
        if black {
            b
        } else if dark {
            d
        } else {
            l
        }
    };
    let bg = by(0, 0x202020, 0xf3f3f3);
    let text = if dark { 0xffffff } else { 0 };
    let on = |a: f64, b: f64| if dark { a } else { b };
    let card = if dark { mix(bg, 0xffffff, 0.051) } else { 0xfbfbfb };
    let own = || hct::from(h, 44.0, on(78.0, 39.0));
    let accent = shades.map_or_else(own, |(light, deep)| if dark { light } else { deep });
    Colors {
        dark,
        bg,
        side: if dark { mix(bg, 0xffffff, 0.03) } else { 0xf9f9f9 },
        card,
        hover: if dark { mix(card, 0xffffff, 0.034) } else { 0xf6f6f6 },
        sel: mix(card, text, on(0.07, 0.05)),
        line: by(0x1c1c1c, 0x1d1d1d, 0xe5e5e5),
        text: mix(bg, text, on(1.0, 0.896)),
        text2: mix(bg, text, on(0.786, 0.606)),
        text3: mix(bg, text, on(0.6, 0.57)),
        accent,
        on_accent: if dark { 0 } else { 0xffffff },
        soft: mix(bg, accent, on(0.26, 0.16)),
        on_soft: mix(bg, text, on(1.0, 0.896)),
        ok: if dark { 0x6ccb5f } else { 0x0f7b0f },
        warn: if dark { 0xfce100 } else { 0x9d5d00 },
        bad: if dark { 0xff99a4 } else { 0xc42b1c },
        bad_soft: if dark { 0x442726 } else { 0xfde7e9 },
        menu: by(0x1a1a1a, 0x2c2c2c, 0xfcfcfc),
        lift: card,
    }
}

pub fn colors(s: &Settings, sys: &System) -> Colors {
    let dark = match s.theme.as_str() {
        "dark" | "amoled" => true,
        "light" => false,
        _ => sys.dark,
    };
    let black = s.theme == "amoled";
    if fluent() {
        return windows(s, sys, dark, black);
    }
    let h = hct::hue(seed(s, sys));
    let flat = |tone: f64| hct::from(h, 4.0, tone);
    let shade = |tone: f64| {
        flat(if !black {
            tone
        } else if tone > 6.0 {
            tone * 0.85
        } else {
            0.0
        })
    };
    if dark {
        Colors {
            dark,
            bg: shade(6.0),
            side: shade(10.0),
            card: shade(15.0),
            hover: shade(19.0),
            sel: shade(23.0),
            line: shade(23.0),
            text: flat(93.0),
            text2: flat(72.0),
            text3: flat(67.0),
            accent: hct::from(h, 40.0, 80.0),
            on_accent: hct::from(h, 36.0, 18.0),
            soft: hct::from(h, 16.0, 26.0),
            on_soft: hct::from(h, 16.0, 90.0),
            ok: hct::from(153.0, 44.0, 76.0),
            warn: hct::from(82.0, 48.0, 78.0),
            bad: hct::from(22.0, 52.0, 70.0),
            bad_soft: hct::from(22.0, 24.0, 20.0),
            menu: shade(19.0),
            lift: shade(30.0),
        }
    } else {
        Colors {
            dark,
            bg: flat(94.0),
            side: flat(96.6),
            card: flat(99.7),
            hover: flat(97.6),
            sel: flat(89.5),
            line: flat(86.0),
            text: flat(12.0),
            text2: flat(38.0),
            text3: flat(42.0),
            accent: hct::from(h, 40.0, 40.0),
            on_accent: 0xffffff,
            soft: hct::from(h, 16.0, 90.0),
            on_soft: hct::from(h, 24.0, 24.0),
            ok: hct::from(153.0, 50.0, 40.0),
            warn: hct::from(76.0, 60.0, 44.0),
            bad: hct::from(25.0, 70.0, 42.0),
            bad_soft: hct::from(22.0, 14.0, 92.0),
            menu: flat(99.6),
            lift: 0xffffff,
        }
    }
}

pub fn swatch(color: u32, dark: bool) -> u32 {
    hct::from(hct::hue(color), 40.0, if dark { 80.0 } else { 40.0 })
}

#[cfg(windows)]
pub fn system() -> System {
    use platform::reg;
    let light = reg::num(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme");
    let accent = reg::num(r"Software\Microsoft\Windows\DWM", "AccentColor");
    let palette = reg::bytes(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent", "AccentPalette");
    let shade = |b: &[u8], i: usize| (b[i * 4] as u32) << 16 | (b[i * 4 + 1] as u32) << 8 | b[i * 4 + 2] as u32;
    System {
        dark: light == Some(0),
        seed: accent.map(|v| (v & 0xff) << 16 | v & 0xff00 | v >> 16 & 0xff),
        shades: Some(palette.filter(|b| b.len() >= 20).map_or((0x4cc2ff, 0x005fb8), |b| (shade(&b, 1), shade(&b, 4)))),
    }
}

#[cfg(target_os = "macos")]
pub fn system() -> System {
    let read = |key: &str| platform::out("defaults", &["read", "-g", key]).unwrap_or_default();
    let seed = match read("AppleAccentColor").trim() {
        "-1" => 0x8e8e93,
        "0" => 0xff5257,
        "1" => 0xf7821b,
        "2" => 0xffc600,
        "3" => 0x62ba46,
        "5" => 0xa550a7,
        "6" => 0xf74f9e,
        _ => 0x007aff,
    };
    System { dark: read("AppleInterfaceStyle").contains("Dark"), seed: Some(seed), shades: None }
}

#[cfg(target_os = "linux")]
pub fn system() -> System {
    let mut bus = rv_dbus::Bus::session();
    let dark = linux::dark(&mut bus);
    System { dark, seed: linux::seed(&mut bus, dark), shades: None }
}

#[cfg(target_os = "linux")]
pub fn watch(changed: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let Some(mut bus) = rv_dbus::Bus::session() else { return };
        if !bus
            .listen("type='signal',interface='org.freedesktop.portal.Settings',member='SettingChanged',arg0='org.freedesktop.appearance'")
        {
            return;
        }
        while let Some(m) = bus.next_signal() {
            if m.member == "SettingChanged" {
                changed();
            }
        }
    });
}

#[cfg(not(target_os = "linux"))]
pub fn watch(_: impl Fn() + Send + 'static) {}

#[cfg(target_os = "linux")]
mod linux {
    use super::hex;
    use crate::platform::out;
    use crate::re;
    use crate::store::{read_json, xdg};
    use crate::util::*;
    use rv_dbus::{Bus, V};

    fn portal(bus: &mut Option<Bus>, key: &str) -> Option<V> {
        let bus = bus.as_mut()?;
        let (dest, path) = ("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop");
        let body = [V::str("org.freedesktop.appearance"), V::str(key)];
        let read = |bus: &mut Bus, member: &str| bus.call(dest, path, "org.freedesktop.portal.Settings", member, &body, 1500);
        let got = read(bus, "ReadOne").or_else(|| read(bus, "Read"))?;
        Some(got.into_iter().next()?.plain().clone())
    }

    fn gnome(key: &str) -> Option<String> {
        out("gsettings", &["get", "org.gnome.desktop.interface", key])
    }

    fn dms() -> Option<bool> {
        let o = read_json(&xdg("XDG_STATE_HOME", ".local/state").join("DankMaterialShell/session.json"));
        o.get("isLightMode")?.as_bool()
    }

    pub fn dark(bus: &mut Option<Bus>) -> bool {
        match portal(bus, "color-scheme").and_then(|v| v.number()) {
            Some(1.0) => return true,
            Some(2.0) => return false,
            _ => {}
        }
        match gnome("color-scheme") {
            Some(g) if g.contains("prefer-dark") => true,
            Some(g) if g.contains("prefer-light") => false,
            _ => dms().is_some_and(|light| !light),
        }
    }

    pub fn seed(bus: &mut Option<Bus>, dark: bool) -> Option<u32> {
        let config = xdg("XDG_CONFIG_HOME", ".config");
        let at = |o: &Obj, path: &[&str]| {
            let mut v = serde_json::Value::Object(o.clone());
            for p in path {
                v = v.get(*p)?.clone();
            }
            hex(v.as_str()?)
        };
        let shell = read_json(&config.join("DankMaterialShell/settings.json"));
        let own = match str_of(&shell, "currentThemeName").as_str() {
            "custom" => at(&read_json(str_of(&shell, "customThemeFile").as_ref()), &[if dark { "dark" } else { "light" }, "primary"]),
            "dynamic" => {
                let colors = read_json(&xdg("XDG_CACHE_HOME", ".cache").join("DankMaterialShell/dms-colors.json"));
                at(&colors, &["colors", "dark", "source_color"])
            }
            _ => None,
        };
        if own.is_some() {
            return own;
        }
        let accent = re!(r"@define-color\s+accent_(?:bg_)?color\s+(#[0-9a-fA-F]{6})");
        for f in ["gtk-4.0/dank-colors.css", "gtk-4.0/gtk.css", "gtk-4.0/colors.css", "gtk-3.0/gtk.css", "gtk-3.0/colors.css"] {
            let css = std::fs::read_to_string(config.join(f)).unwrap_or_default();
            if let Some(c) = accent.captures(&css).and_then(|c| hex(&c[1])) {
                return Some(c);
            }
        }
        if let Some(v) = portal(bus, "accent-color") {
            let c: Vec<f64> = v.items().iter().filter_map(V::number).filter(|x| (0.0..=1.0).contains(x)).collect();
            if let [r, g, b] = c[..] {
                return Some(((r * 255.0) as u32) << 16 | ((g * 255.0) as u32) << 8 | (b * 255.0) as u32);
            }
        }
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
        if desktop.contains("kde") {
            let text = std::fs::read_to_string(config.join("kdeglobals")).unwrap_or_default();
            let line = text.lines().find_map(|l| l.strip_prefix("AccentColor="))?;
            let c: Vec<u32> = line.split(',').filter_map(|x| x.trim().parse().ok()).filter(|x| *x < 256).collect();
            return (c.len() >= 3).then(|| c[0] << 16 | c[1] << 8 | c[2]);
        }
        if desktop.contains("gnome") {
            let name = gnome("accent-color")?;
            return Some(match name.trim().trim_matches('\'') {
                "blue" => 0x3584e4,
                "teal" => 0x2190a4,
                "green" => 0x3a944a,
                "yellow" => 0xc88800,
                "orange" => 0xed5b00,
                "red" => 0xe62d42,
                "pink" => 0xd56199,
                "purple" => 0x9141ac,
                "slate" => 0x6f8396,
                _ => return None,
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_colors_follow_the_system_accent_unless_a_color_is_chosen() {
        let sys = System { dark: true, seed: Some(0x0078d4), shades: Some((0x4cc2ff, 0x005fb8)) };
        let s = Settings::default();
        assert_eq!((windows(&s, &sys, true, false).accent, windows(&s, &sys, false, false).accent), (0x4cc2ff, 0x005fb8));
        assert_eq!((windows(&s, &sys, true, false).bg, windows(&s, &sys, true, true).bg), (0x202020, 0));
        let own = Settings { wallpaper_colors: false, seed_color: "#7C8CFF".into(), ..Settings::default() };
        assert_ne!(windows(&own, &sys, true, false).accent, 0x4cc2ff);
        assert_eq!(mix(0x202020, 0xffffff, 0.0), 0x202020);
    }
}
