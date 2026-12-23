use rv_tray::{Icon, Icons, State, Words};

use crate::rt;
use crate::util::*;

macro_rules! icons {
    ($name:literal) => {
        [
            include_bytes!(concat!("../assets/icons/", $name, "-16.png")).as_slice(),
            include_bytes!(concat!("../assets/icons/", $name, "-20.png")),
            include_bytes!(concat!("../assets/icons/", $name, "-24.png")),
            include_bytes!(concat!("../assets/icons/", $name, "-32.png")),
            include_bytes!(concat!("../assets/icons/", $name, "-40.png")),
            include_bytes!(concat!("../assets/icons/", $name, "-48.png")),
            include_bytes!(concat!("../assets/icons/", $name, "-64.png")),
        ]
    };
}

fn icons(all: [&[u8]; 7]) -> Vec<Icon> {
    let one = |b: &[u8]| {
        let i = image::load_from_memory(b).ok()?.into_rgba8();
        Some(Icon { w: i.width() as i32, h: i.height() as i32, argb: i.pixels().flat_map(|p| [p[3], p[0], p[1], p[2]]).collect() })
    };
    all.into_iter().filter_map(one).collect()
}

#[derive(Default)]
pub struct Tray {
    icon: Option<rv_tray::Tray>,
    pub available: bool,
}

impl Tray {
    pub fn start(&mut self, state: State) {
        let words = Words {
            connect: t("Подключить", "Connect"),
            disconnect: t("Отключить", "Disconnect"),
            servers: t("Серверы", "Servers"),
            open: t("Открыть ryNet", "Open ryNet"),
            quit: t("Выход", "Quit"),
        };
        let icons = || Icons { on: icons(icons!("app")), off: icons(icons!("tray-off")) };
        self.icon = rv_tray::Tray::start(words, state, icons, |e| rt::post(move |app| app.tray_event(e))).ok();
    }

    pub fn update(&self, state: State) {
        if let Some(i) = &self.icon {
            i.update(state);
        }
    }

    pub fn close(&mut self) {
        self.icon = None;
    }
}
