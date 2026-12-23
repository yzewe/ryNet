use crate::icons::icon;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct O {
    pub id: String,
    pub text: String,
    pub sub: String,
    pub icon: &'static str,
    pub kind: &'static str,
    pub on: bool,
    pub off: bool,
    pub bad: bool,
    pub color: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct R {
    pub id: String,
    pub kind: &'static str,
    pub icon: &'static str,
    pub flag: String,
    pub title: String,
    pub sub: String,
    pub note: String,
    pub value: String,
    pub on: bool,
    pub off: bool,
    pub bad: bool,
    pub tone: i32,
    pub at: i32,
    pub of: i32,
    pub first: bool,
    pub last: bool,
    pub opts: Vec<O>,
}

pub const OK: i32 = 1;
pub const WARN: i32 = 2;
pub const BAD: i32 = 3;
pub const ACCENT: i32 = 4;

pub fn opt(id: impl Into<String>, text: impl Into<String>) -> O {
    O { id: id.into(), text: text.into(), ..Default::default() }
}

pub fn btn(id: &str, text: impl Into<String>, kind: &'static str) -> O {
    O { kind, ..opt(id, text) }
}

pub fn item(id: &str, glyph: &str, text: impl Into<String>) -> O {
    opt(id, text).icon(glyph)
}

pub fn line() -> O {
    O { kind: "line", ..Default::default() }
}

pub fn info(text: impl Into<String>, sub: impl Into<String>) -> O {
    O { text: text.into(), sub: sub.into(), kind: "info", ..Default::default() }
}

impl O {
    pub fn icon(mut self, name: &str) -> O {
        self.icon = icon(name);
        self
    }

    pub fn pic(mut self, pic: &'static str) -> O {
        self.icon = pic;
        self
    }

    pub fn on(mut self, on: bool) -> O {
        self.on = on;
        self
    }

    pub fn off(mut self, off: bool) -> O {
        self.off = off;
        self
    }

    pub fn bad(mut self, bad: bool) -> O {
        self.bad = bad;
        self
    }

    pub fn kind(mut self, kind: &'static str) -> O {
        self.kind = kind;
        self
    }

    pub fn sub(mut self, sub: impl Into<String>) -> O {
        self.sub = sub.into();
        self
    }
}

pub fn row(kind: &'static str, id: impl Into<String>, title: impl Into<String>) -> R {
    R { kind, id: id.into(), title: title.into(), ..Default::default() }
}

pub fn head(title: impl Into<String>) -> R {
    row("head", "", title)
}

pub fn text(title: impl Into<String>) -> R {
    row("text", "", title)
}

pub fn gap() -> R {
    row("gap", "", "")
}

pub fn nav(id: impl Into<String>, title: impl Into<String>, sub: impl Into<String>) -> R {
    row("nav", id, title).sub(sub)
}

pub fn switch(id: impl Into<String>, title: impl Into<String>, sub: impl Into<String>, on: bool) -> R {
    row("switch", id, title).sub(sub).on(on)
}

pub fn choice<K: ToString + PartialEq>(
    kind: &'static str,
    id: impl Into<String>,
    title: impl Into<String>,
    list: &[(K, String)],
    now: &K,
) -> R {
    let at = list.iter().position(|(k, _)| k == now);
    let opts = list.iter().enumerate().map(|(i, (k, label))| opt(k.to_string(), label.clone()).on(at == Some(i))).collect();
    let value = if kind == "pick" { at.map(|i| list[i].1.clone()).unwrap_or_default() } else { String::new() };
    R { opts, value, at: at.map_or(-1, |i| i as i32), ..row(kind, id, title) }
}

pub fn chips(id: impl Into<String>, opts: Vec<O>) -> R {
    row("chips", id, "").opts(opts)
}

pub fn btns(id: impl Into<String>, opts: Vec<O>) -> R {
    row("btns", id, "").opts(opts)
}

pub fn field(id: impl Into<String>, hint: impl Into<String>, value: impl Into<String>) -> R {
    row("field", id, "").sub(hint).value(value)
}

pub fn area(id: impl Into<String>, hint: impl Into<String>, value: impl Into<String>, height: i32) -> R {
    row("area", id, "").sub(hint).value(value).at(height)
}

impl R {
    pub fn title(mut self, s: impl Into<String>) -> R {
        self.title = s.into();
        self
    }

    pub fn sub(mut self, s: impl Into<String>) -> R {
        self.sub = s.into();
        self
    }

    pub fn note(mut self, s: impl Into<String>, tone: i32) -> R {
        self.note = s.into();
        self.tone = tone;
        self
    }

    pub fn error(mut self, s: impl Into<String>) -> R {
        self.note = s.into();
        self.bad = !self.note.is_empty();
        self
    }

    pub fn value(mut self, s: impl Into<String>) -> R {
        self.value = s.into();
        self
    }

    pub fn icon(mut self, name: &str) -> R {
        self.icon = icon(name);
        self
    }

    pub fn pic(mut self, pic: &'static str) -> R {
        self.icon = pic;
        self
    }

    pub fn flag(mut self, flag: impl Into<String>) -> R {
        self.flag = flag.into();
        self
    }

    pub fn on(mut self, on: bool) -> R {
        self.on = on;
        self
    }

    pub fn off(mut self, off: bool) -> R {
        self.off = off;
        self
    }

    pub fn bad(mut self, bad: bool) -> R {
        self.bad = bad;
        self
    }

    pub fn tone(mut self, tone: i32) -> R {
        self.tone = tone;
        self
    }

    pub fn at(mut self, at: i32) -> R {
        self.at = at;
        self
    }

    pub fn sorted(mut self, at: usize, of: usize) -> R {
        (self.at, self.of) = (at as i32, of as i32);
        self
    }

    pub fn opts(mut self, opts: Vec<O>) -> R {
        self.opts = opts;
        self
    }

    fn card(&self) -> bool {
        matches!(self.kind, "nav" | "entry" | "check" | "radio" | "switch" | "pick" | "seg" | "steps" | "route" | "server" | "flow" | "dest")
    }
}

pub fn joined(mut rows: Vec<R>) -> Vec<R> {
    for i in 0..rows.len() {
        let card = rows[i].card();
        rows[i].first = card && (i == 0 || !rows[i - 1].card());
        rows[i].last = card && rows.get(i + 1).is_none_or(|r| !r.card());
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_join() {
        let rows = joined(vec![head("a"), nav("1", "", ""), switch("2", "", "", true), gap(), nav("3", "", "")]);
        let ends: Vec<(bool, bool)> = rows.iter().map(|r| (r.first, r.last)).collect();
        assert_eq!(ends, [(false, false), (true, false), (false, true), (false, false), (true, true)]);
    }

    #[test]
    fn picks() {
        let list = [(5, "a".to_string()), (15, "b".to_string())];
        let r = choice("pick", "x", "", &list, &15);
        assert_eq!((r.at, r.value.as_str(), r.opts[1].on, r.opts[0].on), (1, "b", true, false));
        assert_eq!(choice("seg", "x", "", &list, &7).at, -1);
    }
}
