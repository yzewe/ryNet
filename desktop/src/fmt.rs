use crate::util::*;

pub fn decimal(v: f64, digits: usize) -> String {
    let s = format!("{v:.digits$}");
    if ru() { s.replace('.', ",") } else { s }
}

pub fn bytes(b: i64) -> String {
    let v = b as f64;
    match b {
        ..1024 => format!("{b} {}", t("Б", "B")),
        ..1_048_576 => format!("{} {}", decimal(v / 1024.0, 1), t("КБ", "KB")),
        ..1_073_741_824 => format!("{} {}", decimal(v / 1_048_576.0, 1), t("МБ", "MB")),
        _ => format!("{} {}", decimal(v / 1_073_741_824.0, 2), t("ГБ", "GB")),
    }
}

pub fn ago(s: i64) -> String {
    match s {
        ..60 => t("только что", "just now"),
        ..3600 => t("%1 мин назад", "%1 min ago").replace("%1", &(s / 60).to_string()),
        ..86400 => t("%1 ч назад", "%1 h ago").replace("%1", &(s / 3600).to_string()),
        _ => t("%1 дн. назад", "%1 d ago").replace("%1", &(s / 86400).to_string()),
    }
}

pub fn mbps(bps: f64) -> String {
    let m = bps / 1e6;
    if m >= 100.0 { format!("{m:.0}") } else { decimal(m, 1) }
}

pub fn uptime(since: i64) -> String {
    let s = ((now_ms() - since) / 1000).max(0);
    if s >= 86400 {
        return format!("{} {} {} {}", s / 86400, t("д", "d"), s / 3600 % 24, t("ч", "h"));
    }
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

pub fn flag_of(country: &str) -> String {
    let c = country.to_uppercase();
    if c.len() != 2 || !c.bytes().all(|b| b.is_ascii_uppercase()) {
        return String::new();
    }
    c.bytes().filter_map(|b| char::from_u32(0x1F1E6 + (b - b'A') as u32)).collect()
}

pub fn country_of(flag: &str) -> String {
    let code: String = flag
        .chars()
        .filter_map(|c| (0x1F1E6..=0x1F1FF).contains(&(c as u32)).then(|| (b'a' + (c as u32 - 0x1F1E6) as u8) as char))
        .collect();
    if code.len() == 2 { code } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!(bytes(1000), "1000 Б");
        assert_eq!(bytes(1536), "1,5 КБ");
        assert_eq!(bytes(5 << 30), "5,00 ГБ");
        assert_eq!(mbps(123_400_000.0), "123");
        assert_eq!(mbps(12_340_000.0), "12,3");
        assert_eq!(country_of(&flag_of("de")), "de");
        assert_eq!(flag_of("d1"), "");
    }
}
