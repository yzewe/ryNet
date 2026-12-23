use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;
use crate::geo::{self, Source};
use crate::rulesops::good_url;
use crate::{filepick, fmt};

fn categories(n: i64) -> String {
    plural_en(n, "категория", "категории", "категорий", "category", "categories")
}

#[derive(Default)]
pub struct Geo {
    infos: HashMap<String, (bool, i64, i64)>,
    ready: bool,
    busy: Vec<Source>,
    link: String,
    note: String,
}

pub fn geo(app: &mut App) {
    open(app, Geo::default());
    reload(app);
}

fn reload(app: &mut App) {
    let list = app.settings.geo_sources.clone();
    app.geodat("info", json!({"geo": geo::json_of(&list)}), move |app, r| {
        let Some(d) = app.dialogs.find::<Geo>() else { return };
        let all = r.unwrap_or_default();
        let info = |v: &Value| Some((v["kind"].as_str()? == "geosite", num(&v["count"])?, num(&v["updated"])? / 1000));
        d.infos = list.into_iter().zip(array(Some(&all))).filter_map(|(s, v)| Some((s.id, info(v)?))).collect();
        d.ready = true;
    });
}

fn fail(app: &mut App, e: String) {
    match app.dialogs.find::<Geo>() {
        Some(d) => d.note = e,
        None => app.say(e),
    }
}

fn load(app: &mut App, src: Source, file: &str) {
    let Some(d) = app.dialogs.find::<Geo>().filter(|d| d.busy.iter().all(|s| s.id != src.id)) else { return };
    d.note.clear();
    d.busy.push(src.clone());
    let arg = json!({"id": src.id, "name": src.name, "url": src.url, "file": file});
    app.geodat("fetch", arg, move |app, r| {
        let mut list = app.settings.geo_sources.clone();
        let new = list.iter().all(|s| s.id != src.id);
        if let Some(d) = app.dialogs.find::<Geo>() {
            d.busy.retain(|s| s.id != src.id);
            if r.is_err() && new && d.link.is_empty() {
                d.link = src.url.clone();
            }
        }
        if let Err(e) = r {
            return fail(app, e);
        }
        if new {
            list.push(src);
            app.set_geo(list);
        }
        reload(app);
    });
}

fn link(app: &mut App, url: &str) {
    app.geodat("source", json!({"url": url}), |app, r| match r.map(|v| geo::read(&object(v))) {
        Ok(Some(s)) if app.settings.geo_sources.iter().any(|x| x.id == s.id) => {
            fail(app, t("Этот файл уже добавлен", "This file is already added"));
        }
        Ok(Some(s)) => load(app, s, ""),
        Ok(None) => {}
        Err(e) => fail(app, e),
    });
}

impl Dlg for Geo {
    fn head(&self, _: &App) -> Head {
        Head { width: 520, ..Head::new(t("Geo-файлы", "Geo files")) }
    }

    fn rows(&self, app: &App) -> Vec<R> {
        let have = &app.settings.geo_sources;
        let mut out: Vec<R> = have
            .iter()
            .chain(self.busy.iter().filter(|b| have.iter().all(|s| s.id != b.id)))
            .map(|s| {
                let info = self.infos.get(&s.id);
                let wait = self.busy.iter().any(|b| b.id == s.id);
                let sub = match info {
                    _ if wait => t("Загружаем…", "Loading…"),
                    Some((sites, n, at)) => {
                        let kind = if *sites { t("Сайты", "Sites") } else { t("Сети", "Networks") };
                        format!("{kind} · {} · {}", categories(*n), fmt::ago(now_s() - at))
                    }
                    None if self.ready => t("Ещё не загружен", "Not loaded yet"),
                    None => String::new(),
                };
                let mut tools = Vec::new();
                if !wait {
                    if !s.url.is_empty() {
                        tools.push(item("update", "refresh", t("Обновить", "Update")));
                    }
                    tools.push(item("delete", "delete", t("Удалить", "Delete")));
                }
                let glyph = info.map_or("language", |i| if i.0 { "language" } else { "conversion_path" });
                row("entry", format!("src:{}", s.id), s.name.clone()).sub(sub).icon(glyph).opts(tools)
            })
            .collect();
        if out.is_empty() {
            out.push(text(t("Категории из файлов .dat можно указывать в маршрутах", "Use categories from .dat files in your routes")));
        }
        out.push(row("gap", "g", ""));
        out.push(btns("more", vec![btn("file", t("Из файла", "From file"), "soft")]));
        out.push(row("gap", "g2", ""));
        let url = self.link.trim();
        let wrong = if url.is_empty() || "https://".starts_with(url) || good_url(url) {
            String::new()
        } else {
            t("Неверная ссылка", "Invalid link")
        };
        out.push(field("link", "https://example.com/geosite.dat", self.link.clone()).error(wrong));
        if !self.note.is_empty() {
            out.push(text(self.note.clone()).tone(BAD));
        }
        out
    }

    fn buttons(&self, _: &App) -> Vec<O> {
        vec![btn("close", t("Готово", "Done"), "soft"), btn("add", t("Добавить", "Add"), "main").off(!good_url(self.link.trim()))]
    }

    fn act(&mut self, app: &mut App, id: &str, v: &str) -> bool {
        self.note.clear();
        match id {
            "link" => self.link = v.into(),
            "add" => link(app, std::mem::take(&mut self.link).trim()),
            "more" => {
                let ask = filepick::Ask { save: false, name: String::new(), title: t("Файл .dat", ".dat file"), ext: "dat" };
                filepick::pick(ask, |app, file| {
                    if !file.is_empty() {
                        let name = file.rsplit(['/', '\\']).next().unwrap_or_default().to_string();
                        load(app, Source { id: format!("s{}", random_id(8)), name, url: String::new() }, &file);
                    }
                });
            }
            _ => {
                let Some(src) = id.strip_prefix("src:").and_then(|k| app.settings.geo_sources.iter().find(|s| s.id == k)).cloned() else {
                    return true;
                };
                if v == "update" {
                    crate::rt::later(0, move |app| load(app, src, ""));
                } else {
                    let about = t(
                        "Маршруты возьмут категории с такими же именами из стандартного набора. Остальные категории этого файла перестанут работать.",
                        "Routes will use categories with the same names from the standard set. Other categories from this file will stop working.",
                    );
                    let title = t("Удалить «%1»?", "Delete “%1”?").replace("%1", &src.name);
                    let ask = Confirm::new(title, about, t("Удалить", "Delete"), move |app| {
                        let left = app.settings.geo_sources.iter().filter(|s| s.id != src.id).cloned().collect();
                        app.set_geo(left);
                        app.geodat("remove", json!({"tag": src.id}), |app, _| reload(app));
                        app.update_geo();
                    });
                    confirm(app, ask.bad());
                }
            }
        }
        true
    }
}
