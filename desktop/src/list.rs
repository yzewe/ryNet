use std::collections::{HashMap, HashSet};

use crate::app::App;
use crate::model::{self, Ping, Section, Server, by_remarks};
use crate::rows::{ACCENT, BAD, WARN};
use crate::util::*;
use crate::view::Ui;

pub const SEP: char = '\u{1}';

#[derive(Clone, Debug, Default, PartialEq)]
pub struct C {
    pub id: String,
    pub name: String,
    pub line: String,
    pub flag: String,
    pub ping: String,
    pub tone: i32,
    pub on: bool,
    pub off: bool,
    pub bad: bool,
    pub waiting: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct St {
    pub kind: &'static str,
    pub title: String,
    pub note: String,
    pub cells: Vec<C>,
}

impl St {
    pub fn same(a: &St, b: &St) -> bool {
        a.kind == b.kind && a.title == b.title && a.cells.first().map(|c| &c.id) == b.cells.first().map(|c| &c.id)
    }
}

pub fn ping_text(p: Option<&Ping>) -> (String, i32) {
    match p {
        Some(Ping { ms: Some(ms), .. }) => {
            let tone = if *ms < 300 {
                ACCENT
            } else if *ms < 800 {
                WARN
            } else {
                BAD
            };
            (t("%1 мс", "%1 ms").replace("%1", &ms.to_string()), tone)
        }
        Some(_) => ("—".into(), BAD),
        None => (String::new(), 0),
    }
}

pub fn finds(s: &Server, q: &str) -> bool {
    q.is_empty() || [&s.name, &s.kind, &s.description].iter().any(|x| x.to_lowercase().contains(q))
}

fn caption(app: &App, s: &Server, wide: bool) -> String {
    let kind = || if wide { s.kind.clone() } else { s.short_kind() };
    match app.settings.server_info.as_str() {
        "description" if !s.description.is_empty() => s.description.clone(),
        "description" | "protocol" => kind(),
        _ => String::new(),
    }
}

fn cell(app: &App, s: &Server, wide: bool, selected: &str, waiting: &HashSet<&str>, pings: &HashMap<String, Ping>) -> C {
    let got = pings.get(&s.remarks);
    let broken = got.filter(|p| p.ms.is_none() && !p.error.is_empty());
    let line = if let Some(p) = broken {
        before(before(&p.error, ":"), " — ").to_string()
    } else if !s.supported {
        let kind = s.short_kind();
        let no = t("не поддерживается", "not supported");
        if kind.is_empty() { no } else { format!("{kind} · {no}") }
    } else if !s.members.is_empty() && app.settings.server_info != "none" {
        t("Балансер · %1", "Balancer · %1").replace("%1", &s.members.len().to_string())
    } else {
        caption(app, s, wide)
    };
    let (ping, tone) = if s.supported { ping_text(got) } else { Default::default() };
    C {
        id: s.remarks.clone(),
        name: s.name.clone(),
        line,
        flag: s.flag.clone(),
        ping,
        tone,
        on: s.remarks == selected,
        off: !s.supported,
        bad: broken.is_some(),
        waiting: s.supported && waiting.contains(s.remarks.as_str()),
    }
}

fn head(title: String, n: usize) -> St {
    St { kind: "head", title: format!("{title} · {n}"), ..Default::default() }
}

fn cells(out: &mut Vec<St>, all: Vec<C>, cols: usize) {
    for c in all.chunks(cols.max(1)) {
        out.push(St { kind: "cells", cells: c.to_vec(), ..Default::default() });
    }
}

pub fn strips(app: &App, ui: &Ui) -> Vec<St> {
    let q = ui.query.trim().to_lowercase();
    if ui.all && !app.entry_pick { every(app, ui, &q) } else { own(app, ui, &q) }
}

pub fn shown(app: &App, query: &str) -> Vec<Server> {
    let q = query.trim().to_lowercase();
    let base = if app.entry_pick { &app.entry_servers } else { &app.servers };
    let exit = if app.entry_pick && app.is_current(&app.entry_sub) { app.profile() } else { String::new() };
    base.iter().filter(|s| (exit.is_empty() || s.remarks != exit) && finds(s, &q)).cloned().collect()
}

fn own(app: &App, ui: &Ui, q: &str) -> Vec<St> {
    let s = &app.settings;
    let list = shown(app, q);
    let selected = if app.entry_pick {
        s.chain_entry().filter(|(sub, _)| *sub == app.entry_sub).map(|c| c.1).unwrap_or_default()
    } else {
        app.profile()
    };
    let wide = s.grid == "1x1";
    let waiting: HashSet<&str> = app.waiting.iter().map(String::as_str).collect();
    let pings = if app.entry_pick { app.pings_of(&app.entry_sub) } else { &app.pings };
    let cell = |x: &Server| cell(app, x, wide, &selected, &waiting, pings);
    let mut groups = model::sections(&list);
    if s.view == "single" {
        let mut all = Section { title: String::new(), items: Vec::new(), note: String::new() };
        let mut out = Vec::new();
        for mut g in groups {
            if g.items.is_empty() {
                out.push(g);
            } else {
                all.items.append(&mut g.items);
            }
        }
        out.push(all);
        groups = out;
    }
    let still = ui.frozen.as_ref().filter(|f| !app.entry_pick && app.is_current(&f.0)).map_or(pings, |f| &f.1);
    for g in &mut groups {
        model::sort_servers(&mut g.items, &s.sort, still);
    }
    let current = by_remarks(&list, &selected).filter(|x| !x.placeholder);
    let lift = !ui.split && !app.entry_pick;
    let sub = app.current_id();
    let pins: &[String] = if app.entry_pick || !q.is_empty() { &[] } else { s.pinned(Some(&sub)) };
    let top: Vec<&Server> = pins
        .iter()
        .filter(|r| Some(r.as_str()) != current.map(|c| c.remarks.as_str()))
        .filter_map(|r| by_remarks(&list, r))
        .filter(|x| !x.placeholder)
        .collect();
    let mut skip: HashSet<&str> = top.iter().map(|x| x.remarks.as_str()).collect();
    let mut out = Vec::new();
    if let Some(c) = current.filter(|_| lift) {
        skip.insert(&c.remarks);
        cells(&mut out, vec![cell(c)], 1);
    }
    if !top.is_empty() {
        out.push(head(t("Закреплённые", "Pinned"), top.len()));
        cells(&mut out, top.iter().map(|x| cell(x)).collect(), ui.cols);
    }
    for g in &groups {
        if g.items.is_empty() {
            let text: Vec<&str> = [g.title.as_str(), g.note.as_str()].into_iter().filter(|x| !x.trim().is_empty()).collect();
            if !text.is_empty() {
                out.push(St { kind: "note", note: text.join("\n"), ..Default::default() });
            }
            continue;
        }
        let rest: Vec<C> = g.items.iter().filter(|x| !skip.contains(x.remarks.as_str())).map(cell).collect();
        if rest.is_empty() {
            continue;
        }
        if !g.title.is_empty() || !g.note.is_empty() {
            out.push(St { note: g.note.clone(), ..head(g.title.clone(), rest.len()) });
        }
        cells(&mut out, rest, ui.cols);
    }
    out
}

fn every(app: &App, ui: &Ui, q: &str) -> Vec<St> {
    let s = &app.settings;
    let wide = s.grid == "1x1";
    let none = HashSet::new();
    let mut all: Vec<(C, bool, i64)> = Vec::new();
    for sub in &app.subs {
        let pings = app.pings_of(&sub.id);
        for x in ui.every.get(&sub.id).into_iter().flatten().filter(|x| x.usable() && finds(x, q)) {
            let mut c = cell(app, x, wide, "", &none, pings);
            c.on = !s.auto_select && app.is_current(&sub.id) && s.profile.as_deref() == Some(&x.remarks);
            c.id = format!("{}{SEP}{}", sub.id, x.remarks);
            if !c.bad {
                c.line = caption(app, x, wide);
            }
            let still = ui.frozen.as_ref().filter(|f| f.0 == sub.id).map_or(pings, |f| &f.1);
            let ms = still.get(&x.remarks).and_then(|p| p.ms).unwrap_or(i64::MAX);
            all.push((c, s.pinned(Some(&sub.id)).contains(&x.remarks), ms));
        }
    }
    match s.sort.as_str() {
        "ping" => all.sort_by_key(|x| x.2),
        "name" => all.sort_by(|a, b| model::compare_names(&a.0.name, &b.0.name)),
        _ => {}
    }
    let (pinned, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|x| x.1 && q.is_empty());
    let mut out = Vec::new();
    if s.auto_feature && q.is_empty() {
        let pick = if s.auto_select { by_remarks(&app.servers, &app.profile()) } else { None };
        let c = C {
            name: t("Автовыбор", "Auto select"),
            line: pick.map(|p| p.name.clone()).unwrap_or_default(),
            id: "auto".into(),
            on: s.auto_select,
            ..Default::default()
        };
        out.push(St { kind: "auto", cells: vec![c], ..Default::default() });
    }
    let titled = !pinned.is_empty();
    if titled {
        out.push(head(t("Закреплённые", "Pinned"), pinned.len()));
        cells(&mut out, pinned.into_iter().map(|x| x.0).collect(), ui.cols);
        if !rest.is_empty() {
            out.push(head(t("Все серверы", "All servers"), rest.len()));
        }
    }
    cells(&mut out, rest.into_iter().map(|x| x.0).collect(), ui.cols);
    out
}
