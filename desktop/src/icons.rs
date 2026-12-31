use std::sync::OnceLock;

fn installed(fonts: &[(&str, &'static str)]) -> Option<&'static str> {
    if !cfg!(windows) {
        return None;
    }
    let dir = std::path::PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts");
    fonts.iter().find(|f| dir.join(f.0).exists()).map(|f| f.1)
}

pub fn system() -> Option<&'static str> {
    static FONT: OnceLock<Option<&'static str>> = OnceLock::new();
    let found = *FONT.get_or_init(|| installed(&[("SegoeIcons.ttf", "Segoe Fluent Icons"), ("segmdl2.ttf", "Segoe MDL2 Assets")]));
    found.filter(|_| crate::theme::fluent())
}

pub fn solid(glyph: &str) -> Option<(&'static str, bool)> {
    Some(match glyph {
        "\u{e80f}" => ("\u{ea8a}", false),
        "\u{e713}" => ("\u{f8b0}", false),
        "\u{e790}" => ("\u{f354}", false),
        "\u{e71a}" => ("\u{ee95}", false),
        "\u{e774}" => ("\u{e003}", true),
        "\u{e945}" => ("\u{ed3d}", true),
        "\u{e968}" => ("\u{e002}", true),
        "\u{f140}" => ("\u{ed95}", true),
        "\u{e756}" => ("\u{e004}", true),
        "\u{ea18}" => ("\u{e005}", true),
        "\u{ef90}" => ("\u{e001}", true),
        "\u{f4a5}" => ("\u{f36d}", true),
        _ => return None,
    })
}

pub fn text() -> Option<&'static str> {
    installed(&[("SegUIVar.ttf", "Segoe UI Variable")]).filter(|_| crate::theme::fluent())
}

pub fn icon(name: &str) -> &'static str {
    #[cfg(target_os = "macos")]
    if crate::theme::native() {
        return symbol(name);
    }
    let (own, native) = pair(name);
    match system() {
        None => own,
        Some("Segoe Fluent Icons") if name == "speed" => "\u{f42f}",
        Some(_) => native,
    }
}

#[cfg(target_os = "macos")]
fn symbol(name: &str) -> &'static str {
    match name {
        "account_balance" => "building.columns",
        "add" => "plus",
        "apps" => "app",
        "arrow_back" => "chevron.left",
        "arrow_forward" => "chevron.right",
        "arrow_upward" => "arrow.up",
        "auto_awesome" => "sparkles",
        "block" => "nosign",
        "bolt" => "bolt",
        "bug_report" => "ladybug",
        "campaign" => "megaphone",
        "category" => "square.on.circle",
        "chat" => "bubble.left",
        "check" => "checkmark",
        "close" => "xmark",
        "cloud" => "cloud",
        "code" => "chevron.left.forwardslash.chevron.right",
        "content_copy" => "doc.on.doc",
        "content_paste" => "doc.on.clipboard",
        "conversion_path" => "arrow.triangle.branch",
        "data_object" => "curlybraces",
        "delete" => "trash",
        "dns" => "server.rack",
        "download" => "arrow.down.to.line",
        "edit" => "pencil",
        "error" => "exclamationmark.circle",
        "expand_less" => "chevron.up",
        "expand_more" => "chevron.down",
        "flag" => "flag",
        "flight" => "airplane",
        "folder" => "folder",
        "format_list_bulleted" => "list.bullet",
        "grid_view" => "square.grid.2x2",
        "help" => "questionmark.circle",
        "history" => "clock.arrow.circlepath",
        "home" => "house",
        "info" => "info.circle",
        "key" => "key",
        "label" => "tag",
        "lan" => "network",
        "language" => "globe",
        "link" => "link",
        "list" => "list.bullet",
        "lock" => "lock",
        "mail" => "envelope",
        "movie" => "film",
        "music_note" => "music.note",
        "notifications" => "bell",
        "palette" => "paintpalette",
        "pause" => "pause",
        "play_arrow" => "play",
        "power_settings_new" => "power",
        "push_pin" => "pin",
        "qr_code" => "qrcode",
        "refresh" => "arrow.clockwise",
        "remove" => "minus",
        "save" => "square.and.arrow.down",
        "school" => "graduationcap",
        "search" => "magnifyingglass",
        "settings" => "gearshape",
        "share" => "square.and.arrow.up",
        "shield" => "shield",
        "shopping_cart" => "cart",
        "show_chart" => "chart.xyaxis.line",
        "smartphone" => "iphone",
        "sort" => "arrow.up.arrow.down",
        "speed" => "gauge.with.dots.needle.67percent",
        "star" => "star",
        "stop" => "stop",
        "support_agent" => "headphones",
        "swap_horiz" => "arrow.left.arrow.right",
        "tag" => "number",
        "terminal" => "terminal",
        "tune" => "slider.horizontal.3",
        "tv" => "tv",
        "upload" => "arrow.up.to.line",
        "videogame_asset" => "gamecontroller",
        "visibility" => "eye",
        "visibility_off" => "eye.slash",
        "work" => "briefcase",
        _ => "",
    }
}

fn pair(name: &str) -> (&'static str, &'static str) {
    match name {
        "account_balance" => ("\u{ea94}", "\u{e825}"),
        "add" => ("\u{ea13}", "\u{e710}"),
        "apps" => ("\u{ea42}", "\u{e71d}"),
        "arrow_back" => ("\u{ea60}", "\u{e72b}"),
        "arrow_forward" => ("\u{ea6c}", "\u{e72a}"),
        "arrow_upward" => ("\u{ea76}", "\u{e74a}"),
        "auto_awesome" => ("\u{f36d}", "\u{f4a5}"),
        "block" => ("\u{ed95}", "\u{f140}"),
        "bolt" => ("\u{ed3d}", "\u{e945}"),
        "bug_report" => ("\u{eb07}", "\u{ebe8}"),
        "campaign" => ("\u{f385}", "\u{e789}"),
        "category" => ("\u{f3db}", "\u{eca5}"),
        "chat" => ("\u{eb4d}", "\u{e8bd}"),
        "check" => ("\u{eb7b}", "\u{e73e}"),
        "close" => ("\u{eb99}", "\u{e711}"),
        "cloud" => ("\u{eb9d}", "\u{e753}"),
        "code" => ("\u{eba9}", "\u{e943}"),
        "content_copy" => ("\u{ecd5}", "\u{e8c8}"),
        "content_paste" => ("\u{eb91}", "\u{e77f}"),
        "conversion_path" => ("\u{f09b}", "\u{ef90}"),
        "data_object" => ("\u{eae9}", "\u{e943}"),
        "delete" => ("\u{ec2a}", "\u{e74d}"),
        "dns" => ("\u{f0e0}", "\u{e968}"),
        "download" => ("\u{ec5a}", "\u{e896}"),
        "edit" => ("\u{efe0}", "\u{e70f}"),
        "error" => ("\u{eca1}", "\u{e783}"),
        "expand_less" => ("\u{ea78}", "\u{e70e}"),
        "expand_more" => ("\u{ea4e}", "\u{e70d}"),
        "flag" => ("\u{ed3b}", "\u{e7c1}"),
        "flight" => ("\u{f005}", "\u{e709}"),
        "folder" => ("\u{ed6a}", "\u{e8b7}"),
        "format_list_bulleted" => ("\u{eebe}", "\u{e8fd}"),
        "grid_view" => ("\u{ee90}", "\u{f0e2}"),
        "help" => ("\u{f045}", "\u{e897}"),
        "history" => ("\u{ee17}", "\u{e81c}"),
        "home" => ("\u{ee1f}", "\u{e80f}"),
        "info" => ("\u{ee59}", "\u{e946}"),
        "key" => ("\u{ee6f}", "\u{e8d7}"),
        "label" => ("\u{f023}", "\u{e8ec}"),
        "lan" => ("\u{ef90}", "\u{e839}"),
        "language" => ("\u{edcf}", "\u{e774}"),
        "link" => ("\u{eeb2}", "\u{e71b}"),
        "list" => ("\u{eebe}", "\u{e8fd}"),
        "lock" => ("\u{eece}", "\u{e72e}"),
        "mail" => ("\u{eef6}", "\u{e715}"),
        "movie" => ("\u{ed21}", "\u{e8b2}"),
        "music_note" => ("\u{ef83}", "\u{ec4f}"),
        "notifications" => ("\u{ef94}", "\u{ea8f}"),
        "palette" => ("\u{efc5}", "\u{e790}"),
        "pause" => ("\u{efd8}", "\u{e769}"),
        "play_arrow" => ("\u{f00b}", "\u{e768}"),
        "power_settings_new" => ("\u{f126}", "\u{e7e8}"),
        "push_pin" => ("\u{f039}", "\u{e718}"),
        "qr_code" => ("\u{f03d}", "\u{ed14}"),
        "refresh" => ("\u{f064}", "\u{e72c}"),
        "remove" => ("\u{f1af}", "\u{e738}"),
        "save" => ("\u{f0b3}", "\u{e74e}"),
        "school" => ("\u{f333}", "\u{e7be}"),
        "search" => ("\u{f0d1}", "\u{e721}"),
        "settings" => ("\u{f0e6}", "\u{e713}"),
        "share" => ("\u{f0fe}", "\u{e72d}"),
        "shield" => ("\u{f108}", "\u{ea18}"),
        "shopping_cart" => ("\u{f120}", "\u{e7bf}"),
        "show_chart" => ("\u{eeab}", "\u{e9d9}"),
        "smartphone" => ("\u{f15a}", "\u{e8ea}"),
        "sort" => ("\u{f160}", "\u{e8cb}"),
        "speed" => ("\u{ec12}", "\u{ec4a}"),
        "star" => ("\u{f18b}", "\u{e734}"),
        "stop" => ("\u{f1a1}", "\u{e71a}"),
        "support_agent" => ("\u{ec0e}", "\u{e95b}"),
        "swap_horiz" => ("\u{ea62}", "\u{e8ab}"),
        "tag" => ("\u{edfc}", "\u{e8ec}"),
        "terminal" => ("\u{f1f6}", "\u{e756}"),
        "tune" => ("\u{f405}", "\u{e9e9}"),
        "tv" => ("\u{f237}", "\u{e7f4}"),
        "upload" => ("\u{f250}", "\u{e898}"),
        "videogame_asset" => ("\u{edab}", "\u{e7fc}"),
        "visibility" => ("\u{ecb5}", "\u{e7b3}"),
        "visibility_off" => ("\u{ecb7}", "\u{ed1a}"),
        "work" => ("\u{eaf5}", "\u{e821}"),
        _ => ("", ""),
    }
}
