use super::*;
use crate::backup::valid_link;
use crate::filepick;
use crate::local;
use crate::rt;

#[derive(Default)]
pub struct SubEdit {
    id: String,
    title: String,
    panel: String,
    name: String,
    link: String,
    local: bool,
    split: bool,
    dedupe: bool,
    balancers: bool,
    waiting: bool,
    tried: String,
    failed: String,
}

pub fn edit_sub(app: &mut App, id: &str) {
    let Some(s) = app.sub(id).cloned() else { return };
    let has = |l: &[String]| l.iter().any(|x| x == id);
    let split = has(&app.settings.split_subs);
    let d = SubEdit {
        id: id.into(),
        title: s.name(),
        panel: s.title.clone().unwrap_or_default(),
        name: s.custom_name.clone().unwrap_or_default(),
        link: if s.is_local() { String::new() } else { s.url.clone() },
        local: s.is_local(),
        split,
        dedupe: has(&app.settings.dedupe_subs),
        balancers: split,
        ..Default::default()
    };
    open(app, d);
    let asked = id.to_string();
    app.check_balancers(id, move |app, any| {
        if let Some(d) = app.dialogs.find::<SubEdit>().filter(|d| d.id == asked) {
            d.balancers = any || d.split;
            app.mark(DIALOG);
        }
    });
}

pub fn edited(app: &mut App, id: &str, err: String) {
    let Some(d) = app.dialogs.find::<SubEdit>().filter(|d| d.id == id && d.waiting) else {
        if !err.is_empty() {
            app.say(err);
        }
        return;
    };
    d.waiting = false;
    if err.is_empty() {
        app.dialogs.close::<SubEdit>();
    } else {
        d.failed = err;
    }
    app.mark(DIALOG);
}

impl SubEdit {
    fn ok(&self) -> bool {
        self.local || valid_link(self.link.trim())
    }
}

impl Dlg for SubEdit {
    fn head(&self, _: &App) -> Head {
        Head { width: 480, busy: self.waiting, ..Head::new(self.title.clone()) }
    }

    fn rows(&self, _: &App) -> Vec<R> {
        let mut out = vec![field("name", self.panel.clone(), self.name.clone()).title(t("Название", "Name")).on(true)];
        if !self.local {
            let link = self.link.trim();
            let wrong = if !self.failed.is_empty() && link == self.tried {
                self.failed.clone()
            } else if !link.is_empty() && !self.ok() {
                t("Неверная ссылка подписки", "Invalid subscription link")
            } else {
                String::new()
            };
            out.push(field("link", "https://…", self.link.clone()).title(t("Ссылка на подписку", "Subscription link")).error(wrong));
        }
        out.push(row("gap", "g", ""));
        if self.balancers {
            out.push(switch(
                "split",
                t("Разобрать балансеры", "Split balancers"),
                t("Каждый сервер балансера — отдельной строкой", "Each balancer server on its own row"),
                self.split,
            ));
        }
        out.push(switch(
            "dedupe",
            t("Скрыть дубли", "Hide duplicates"),
            t("Одинаковые серверы под разными названиями — один раз", "Same servers under different names appear once"),
            self.dedupe,
        ));
        out
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        vec![cancel(), btn("save", t("Сохранить", "Save"), "main").off(!self.ok() || self.waiting)]
    }

    fn act(&mut self, _: &mut App, id: &str, v: &str) -> bool {
        match id {
            "name" => self.name = v.into(),
            "link" => self.link = v.into(),
            "split" => self.split = v == "1",
            "dedupe" => self.dedupe = v == "1",
            _ => {
                if self.ok() && !self.waiting {
                    self.waiting = true;
                    self.failed.clear();
                    self.tried = self.link.trim().into();
                    let (id, name, link, split, dedupe) = (self.id.clone(), self.name.clone(), self.tried.clone(), self.split, self.dedupe);
                    rt::later(0, move |app| app.edit_sub(&id, &name, &link, split, dedupe));
                }
            }
        }
        true
    }
}

pub struct Qr {
    name: String,
    link: String,
}

pub fn qr(app: &mut App, id: &str) {
    let Some(s) = app.sub(id).filter(|s| !s.is_local()) else { return };
    let (name, link) = (s.name(), s.url.clone());
    show_qr(app, name, link);
}

pub fn show_qr(app: &mut App, name: String, link: String) {
    open(app, Qr { name, link });
}

impl Dlg for Qr {
    fn head(&self, _: &App) -> Head {
        Head { width: 380, ..Head::new(self.name.clone()) }
    }

    fn rows(&self, _: &App) -> Vec<R> {
        vec![row("image", "qr", "").flag(self.link.clone()), text(host_of(&self.link)).on(true)]
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        vec![btn("copy", t("Скопировать", "Copy"), "soft"), btn("close", t("Закрыть", "Close"), "main")]
    }

    fn act(&mut self, app: &mut App, _: &str, _: &str) -> bool {
        app.copy(&self.link);
        app.say(t("Ссылка скопирована", "Link copied"));
        false
    }
}

pub struct ServerAdd(String);

pub fn add_server(app: &mut App) {
    open(app, ServerAdd(String::new()));
}

impl Dlg for ServerAdd {
    fn head(&self, _: &App) -> Head {
        Head { width: 480, ..Head::new(t("Добавить сервер", "Add server")) }
    }

    fn rows(&self, _: &App) -> Vec<R> {
        vec![area("text", t("Ссылка на сервер или конфиг", "Server link or configuration"), self.0.clone(), 180).on(true)]
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        vec![cancel(), btn("add", t("Добавить", "Add"), "main").off(self.0.trim().is_empty())]
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        if id == "text" {
            self.0 = v.into();
            return true;
        }
        !app.add_server(&self.0)
    }
}

#[derive(Default)]
pub struct Add {
    text: String,
    note: String,
}

pub fn add(app: &mut App) {
    let clip = app.ui.clipboard();
    let link = clip.split_once("://").is_some_and(|(s, _)| {
        s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
    });
    open(app, Add { text: if link && !clip.contains('\n') { clip } else { String::new() }, note: String::new() });
}

pub fn added(app: &mut App, link: &str) {
    if app.dialogs.find::<Add>().is_some_and(|d| d.text.trim() == link.trim()) {
        app.dialogs.close::<Add>();
        app.mark(DIALOG);
    }
}

fn take(app: &mut App, text: String) {
    if let Some(d) = app.dialogs.find::<Add>() {
        d.note = if text.is_empty() { t("QR-код не нашёлся", "No QR code found") } else { String::new() };
        if !text.is_empty() {
            d.text = text;
        }
        app.mark(DIALOG);
    }
}

impl Dlg for Add {
    fn head(&self, app: &App) -> Head {
        Head { width: 500, busy: app.busy(), ..Head::new(t("Добавить", "Add")) }
    }

    fn rows(&self, _: &App) -> Vec<R> {
        let from = vec![
            item("clip", "content_paste", t("QR из буфера", "QR from clipboard")),
            item("file", "qr_code", t("QR из файла", "QR from file")),
            item("phone", "smartphone", t("С телефона", "From phone")),
        ];
        vec![
            field("text", t("Ссылка на подписку или сервер", "Subscription or server link"), self.text.clone())
                .on(true)
                .error(self.note.clone()),
            chips("from", from),
        ]
    }

    fn buttons(&self, app: &App) -> Vec<O> {
        vec![cancel(), btn("add", t("Добавить", "Add"), "main").off(self.text.trim().is_empty() || app.busy())]
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        match (id, v) {
            ("text", _) => {
                self.text = v.into();
                self.note.clear();
            }
            ("from", "clip") => app.read_qr(None, take),
            ("from", "file") => {
                let ask = filepick::Ask {
                    save: false,
                    name: String::new(),
                    title: t("Картинка с QR-кодом", "Image with a QR code"),
                    ext: "png jpg jpeg webp bmp",
                };
                filepick::pick(ask, |app, file| {
                    if !file.is_empty() {
                        app.read_qr(Some(file), take);
                    }
                });
            }
            ("from", _) => {
                rt::later(0, pair);
                return false;
            }
            _ => {
                let text = self.text.trim().to_string();
                if local::is_servers(&text) {
                    return !app.add_server(&text);
                }
                rt::later(0, move |app| app.add(&text));
            }
        }
        true
    }
}

#[derive(Default)]
pub struct Pair {
    link: String,
    failed: String,
}

pub fn pair(app: &mut App) {
    open(app, Pair::default());
    start(app);
}

fn start(app: &mut App) {
    app.pair_start(|app, url| {
        if let Some(d) = app.dialogs.find::<Pair>() {
            d.failed = if url.is_empty() {
                t("Компьютер не подключён к домашней сети", "This computer is not on a local network")
            } else {
                String::new()
            };
            d.link = url;
            app.mark(DIALOG);
        } else {
            app.pair_stop();
        }
    });
}

pub fn paired(app: &mut App, expired: bool) {
    if let Some(d) = app.dialogs.find::<Pair>().filter(|_| expired) {
        d.failed = t("Код устарел", "The code has expired");
        d.link.clear();
    } else {
        app.dialogs.close::<Pair>();
    }
    app.mark(DIALOG);
}

impl Dlg for Pair {
    fn head(&self, _: &App) -> Head {
        Head { width: 380, ..Head::new(t("Получить с телефона", "Receive from phone")) }
    }

    fn rows(&self, _: &App) -> Vec<R> {
        if !self.failed.is_empty() {
            return vec![text(self.failed.clone()).on(true)];
        }
        let code = if self.link.is_empty() { row("wait", "", "") } else { row("image", "qr", "").flag(self.link.clone()) };
        vec![
            code,
            text(t("Отсканируйте камерой телефона с ryNet в той же сети Wi-Fi", "Scan with a phone that has ryNet on the same Wi-Fi"))
                .on(true),
        ]
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        let mut out = vec![btn("close", t("Закрыть", "Close"), "soft")];
        if !self.failed.is_empty() {
            out.push(btn("again", t("Новый код", "New code"), "main"));
        }
        out
    }

    fn act(&mut self, _: &mut App, _: &str, _: &str) -> bool {
        *self = Pair::default();
        rt::later(0, start);
        true
    }

    fn closed(&mut self, app: &mut App) {
        app.pair_stop();
    }
}
