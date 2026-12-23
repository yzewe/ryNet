use serde_json::{Value, json};

use crate::app::{App, DIALOG};
use crate::model::Settings;
use crate::re;
use crate::util::*;

const LOAD_MS: i64 = 20 * 60_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub url: String,
}

pub fn json_of(list: &[Source]) -> Value {
    list.iter().map(|s| json!({"id": s.id, "name": s.name, "url": s.url})).collect()
}

pub fn read(o: &Obj) -> Option<Source> {
    let s = Source { id: str_of(o, "id"), name: left(str_of(o, "name").trim(), 80), url: str_of(o, "url") };
    let http = s.url.is_empty() || starts_ci(&s.url, "https://") || starts_ci(&s.url, "http://");
    (re!("^s[0-9a-f]{8}$").is_match(&s.id) && http).then_some(s)
}

pub fn sources(v: Option<&Value>) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    for s in array(v).iter().filter_map(Value::as_object).filter_map(read) {
        if out.iter().all(|x| x.id != s.id) {
            out.push(s);
        }
    }
    out
}

impl App {
    pub fn geodat(&mut self, op: &str, arg: Value, done: impl FnOnce(&mut App, Result<Value, String>) + 'static) {
        self.core.request_in(LOAD_MS, json!({"cmd": "geodat", "op": op, "arg": arg}), |app, r| {
            let got = match text_of(&r, "error") {
                Some(e) => Err(e),
                None => Ok(r.get("result").cloned().unwrap_or_default()),
            };
            done(app, got);
            app.mark(DIALOG);
        });
    }

    pub fn geo_names(&mut self, kind: &str, done: impl FnOnce(&mut App, Vec<(String, i64)>) + 'static) {
        let arg = json!({"geo": json_of(&self.settings.geo_sources), "kind": kind});
        self.geodat("names", arg, |app, r| {
            let list = r.unwrap_or_default();
            let one = |v: &Value| Some((v[0].as_str()?.to_string(), num(&v[1])?));
            done(app, array(Some(&list)).iter().filter_map(one).collect());
        });
    }

    pub fn set_geo(&mut self, list: Vec<Source>) {
        let used = self.settings.all_rules().to_lowercase().contains("geo");
        self.apply(Settings { geo_sources: list, ..self.settings.clone() }, used);
    }

    pub fn update_geo(&mut self) {
        let text = self.settings.all_rules();
        let geo = json_of(&self.settings.geo_sources);
        self.core.send_quiet(json!({"cmd": "geo", "text": text, "geo": geo}));
    }
}
