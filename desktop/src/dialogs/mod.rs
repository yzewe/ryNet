mod auto;
mod geo;
mod plugins;
mod route;
mod subs;
mod tools;

use std::any::Any;

pub use auto::{auto_list, details, services, services_edit, why};
pub use geo::geo;
pub use plugins::plugins;
pub use route::{import_route, mode_rules, ports, programs, share, whither, works_for};
pub use subs::{add, add_server, edit_sub, qr, show_qr};
pub use tools::{backup, color, server_dns};

use crate::app::{App, DIALOG};
use crate::rows::*;
use crate::subs::Link;
use crate::util::*;

#[derive(Default)]
pub struct Head {
    pub title: String,
    pub sub: String,
    pub icon: &'static str,
    pub width: i32,
    pub tall: bool,
    pub busy: bool,
}

impl Head {
    fn new(title: impl Into<String>) -> Head {
        Head { title: title.into(), width: 460, ..Default::default() }
    }
}

pub trait Dlg: Any {
    fn head(&self, app: &App) -> Head;
    fn rows(&self, app: &App) -> Vec<R>;
    fn buttons(&self, _: &App) -> Vec<O> {
        vec![btn("close", t("Закрыть", "Close"), "soft")]
    }
    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool;
    fn back(&mut self, _: &mut App) -> bool {
        false
    }
    fn closed(&mut self, _: &mut App) {}
}

#[derive(Default)]
pub struct Dialogs {
    stack: Vec<(i32, Box<dyn Dlg>)>,
    next: i32,
}

impl Dialogs {
    pub fn top(&self) -> Option<(i32, &dyn Dlg)> {
        self.stack.last().map(|(k, d)| (*k, d.as_ref()))
    }

    pub fn find<T: Dlg>(&mut self) -> Option<&mut T> {
        self.stack.iter_mut().rev().find_map(|(_, d)| (d.as_mut() as &mut dyn Any).downcast_mut::<T>())
    }

    pub fn close<T: Dlg>(&mut self) {
        self.stack.retain(|(_, d)| !(d.as_ref() as &dyn Any).is::<T>());
    }

    pub fn is_open(&self) -> bool {
        !self.stack.is_empty()
    }
}

pub fn open(app: &mut App, d: impl Dlg) {
    app.dialogs.next += 1;
    let key = app.dialogs.next;
    app.dialogs.stack.push((key, Box::new(d)));
    app.mark(DIALOG);
}

pub fn act(app: &mut App, id: &str, v: &str) {
    let Some((key, mut d)) = app.dialogs.stack.pop() else { return };
    let at = app.dialogs.stack.len();
    let accept = match id {
        "enter" => d.buttons(app).into_iter().find(|b| b.kind == "main" && !b.off).map(|b| b.id),
        _ => Some(id.to_string()),
    };
    let stay = match accept.as_deref() {
        None => true,
        Some("close") => d.back(app),
        Some(id) => d.act(app, id, v),
    };
    if stay {
        app.dialogs.stack.insert(at.min(app.dialogs.stack.len()), (key, d));
    } else {
        d.closed(app);
    }
    app.mark(DIALOG);
}

fn cancel() -> O {
    btn("close", t("Отмена", "Cancel"), "flat")
}

pub fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in text.split([',', ';', '\r', '\n']).map(str::trim).filter(|w| !w.is_empty()) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(w)) {
            out.push(w.into());
        }
    }
    out
}

type Run = Box<dyn FnOnce(&mut App)>;

pub struct Confirm {
    title: String,
    text: String,
    yes: String,
    bad: bool,
    run: Option<Run>,
}

impl Confirm {
    pub fn new(title: String, text: String, yes: String, run: impl FnOnce(&mut App) + 'static) -> Confirm {
        Confirm { title, text, yes, bad: false, run: Some(Box::new(run)) }
    }

    pub fn bad(mut self) -> Confirm {
        self.bad = true;
        self
    }
}

pub fn confirm(app: &mut App, c: Confirm) {
    open(app, c);
}

impl Dlg for Confirm {
    fn head(&self, _: &App) -> Head {
        Head { width: 420, ..Head::new(self.title.clone()) }
    }

    fn rows(&self, _: &App) -> Vec<R> {
        vec![text(self.text.clone())]
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        vec![cancel(), btn("yes", self.yes.clone(), if self.bad { "bad" } else { "main" })]
    }

    fn act(&mut self, app: &mut App, id: &str, _: &str) -> bool {
        if id == "yes"
            && let Some(run) = self.run.take()
        {
            run(app);
        }
        false
    }
}

#[derive(Default)]
pub struct FieldAsk {
    pub title: String,
    pub key: String,
    pub hint: String,
    pub about: String,
    pub multi: bool,
    pub empty: bool,
    pub reset: bool,
    pub happ: bool,
    pub value: String,
    pub note: String,
    pub busy: bool,
}

impl FieldAsk {
    pub fn new(title: impl Into<String>, key: &str) -> FieldAsk {
        FieldAsk { title: title.into(), key: key.into(), ..Default::default() }
    }

    fn ok(&self, app: &App) -> bool {
        let v = self.value.trim();
        if v.is_empty() { self.empty } else { app.field_valid(&self.key, v) }
    }
}

pub fn prompt(app: &mut App, mut f: FieldAsk) {
    f.value = app.field_text(&f.key);
    open(app, f);
}

impl Dlg for FieldAsk {
    fn head(&self, _: &App) -> Head {
        Head { busy: self.busy, width: if self.multi { 520 } else { 440 }, ..Head::new(self.title.clone()) }
    }

    fn rows(&self, app: &App) -> Vec<R> {
        let mut out = Vec::new();
        if self.happ {
            out.push(btns(
                "happ",
                vec![
                    btn("", t("Импорт из Happ / v2RayTun (буфер)", "Import from Happ / v2RayTun (clipboard)"), "line")
                        .icon("content_paste")
                        .off(self.busy),
                ],
            ));
        }
        if !self.note.is_empty() {
            out.push(text(self.note.clone()));
        }
        let wrong = if self.ok(app) || (self.value.trim().is_empty() && !self.empty) {
            String::new()
        } else {
            t("Неверное значение", "Invalid value")
        };
        let f = if self.multi {
            area("value", self.hint.clone(), self.value.clone(), 200)
        } else {
            field("value", self.hint.clone(), self.value.clone())
        };
        out.push(if wrong.is_empty() { f.on(true).note(self.about.clone(), 0) } else { f.on(true).error(wrong) });
        out
    }

    fn buttons(&self, app: &App) -> Vec<O> {
        let mut out = vec![cancel(), btn("save", t("Сохранить", "Save"), "main").off(!self.ok(app))];
        if self.reset {
            out.insert(0, btn("reset", t("По умолчанию", "Default"), "flat"));
        }
        out
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        match id {
            "value" => self.value = v.into(),
            "reset" => self.value.clear(),
            "save" => {
                if self.ok(app) {
                    app.save_field(&self.key.clone(), &self.value.clone());
                }
                return false;
            }
            "happ" => {
                let input = app.ui.clipboard();
                if input.is_empty() {
                    self.note = t(
                        "Буфер пуст: скопируйте ссылку профиля Happ или v2RayTun",
                        "The clipboard is empty: copy a Happ or v2RayTun profile link",
                    );
                    return true;
                }
                self.busy = true;
                app.import_rules(&input, |app, got| {
                    let Some(d) = app.dialogs.find::<FieldAsk>() else { return };
                    d.busy = false;
                    match got {
                        Err(e) => {
                            d.note = if e.is_empty() {
                                t("Не удалось разобрать профиль", "Couldn't parse the profile")
                            } else {
                                e
                            }
                        }
                        Ok((rules, skipped)) => {
                            let had = d.value.trim_end().to_string();
                            d.value = if had.is_empty() { rules } else { format!("{had}\n{rules}") };
                            d.note = if skipped == 0 {
                                t("Правила импортированы", "Rules imported")
                            } else {
                                t("Правила импортированы, пропущено записей: %1", "Rules imported, skipped entries: %1")
                                    .replace("%1", &skipped.to_string())
                            };
                        }
                    }
                    app.mark(DIALOG);
                });
            }
            _ => {}
        }
        true
    }
}

impl App {
    pub fn dialogs_speed(&mut self) {
        tools::speed(self);
    }

    pub fn dialogs_paired(&mut self, expired: bool) {
        subs::paired(self, expired);
    }

    pub fn sub_edited(&mut self, id: &str, err: String) {
        subs::edited(self, id, err);
    }

    pub fn link_added(&mut self, url: &str) {
        subs::added(self, url);
    }

    pub fn show_link(&mut self, link: Link) {
        self.show_window();
        let yes = t("Добавить", "Add");
        match &link {
            Link::Route(text) => return import_route(self, text),
            Link::Plugin(path) => return plugins(self, Some(path.clone())),
            Link::Servers { names, .. } => {
                let title = if names.len() == 1 {
                    t("Добавить сервер?", "Add server?")
                } else {
                    t("Добавить серверы?", "Add servers?")
                };
                let mut list = names.iter().take(12).cloned().collect::<Vec<_>>().join("\n");
                if names.len() > 12 {
                    list += &t("\nи ещё %1", "\nand %1 more").replace("%1", &(names.len() - 12).to_string());
                }
                confirm(self, Confirm::new(title, list, yes, move |app| app.accept_link(link)));
            }
            Link::Sub { url, name, have, title } => {
                let known = have.is_some();
                let head = if known {
                    t("Подписка уже добавлена", "Subscription already added")
                } else {
                    t("Добавить подписку?", "Add subscription?")
                };
                let name = if known { title } else { name };
                let about = [name.trim().to_string(), host_of(url)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
                let yes = if known { t("Обновить", "Update") } else { yes };
                confirm(self, Confirm::new(head, about, yes, move |app| app.accept_link(link)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists() {
        assert_eq!(words("a.exe, B.exe;\nA.EXE"), ["a.exe", "B.exe"]);
    }
}
