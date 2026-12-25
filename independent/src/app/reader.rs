use super::{model, AppWindow, Browser, ReadingRow};
use antariksa::{navigation, reading::{self, Article}, workspace};
use serde_json::{json, Value};
use slint::ModelRc;
use std::{ops::Range, sync::mpsc::{self, Receiver, TryRecvError}};

const PAGE: usize = 12;
enum Op { List, Save, Open, Mark, Remove }

#[derive(Default)]
pub(super) struct Reader {
    pending: Option<(Op, Receiver<Result<Value,String>>)>,
    article: Option<Article>,
    parts: Vec<Range<usize>>,
    part: usize,
    id: i64,
    revision: i64,
    query: String,
    offset: usize,
}

fn field(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

impl Reader {
    fn start(&mut self, ui: &AppWindow, op: Op, request: Value) {
        let (tx,rx) = mpsc::channel();
        self.pending = Some((op,rx));
        ui.set_reader_busy(true);
        std::thread::spawn(move || {
            let _ = tx.send(workspace::request(json!({"op":"reading","request":request})));
        });
    }

    fn list(&mut self, ui: &AppWindow, offset: usize) {
        self.start(ui, Op::List, json!({"action":"list", "query":self.query,
            "filter":ui.get_read_filter().as_str(), "offset":offset}));
    }

    fn paging(&self, ui: &AppWindow) {
        let text = self.article.as_ref().zip(self.parts.get(self.part))
            .map(|(a,r)| a.body[r.clone()].trim()).unwrap_or("");
        ui.set_read_body(text.into());
        ui.set_read_page((self.part + 1) as i32);
        ui.set_read_pages(self.parts.len() as i32);
        ui.set_read_scroll(0.);
    }

    fn flags(&mut self, ui: &AppWindow, data: &Value) {
        self.id = data["id"].as_i64().unwrap_or(0);
        self.revision = data["revision"].as_i64().unwrap_or(0);
        ui.set_read_id(if self.id > 0 { self.id.to_string().into() } else { "".into() });
        ui.set_read_starred(data["starred"] == true);
        ui.set_read_finished(data["finished"] == true);
    }

    pub(super) fn display(&mut self, ui: &AppWindow, article: Option<Article>, data: &Value) {
        self.flags(ui, data);
        self.article = article;
        self.part = 0;
        self.parts.clear();
        ui.set_read_confirm(false);
        if let Some(a) = &self.article {
            self.parts = reading::pages(&a.body);
            ui.set_read_title(a.title.as_str().into());
            ui.set_read_url(a.source.as_str().into());
            ui.set_read_clipped(a.clipped);
            ui.set_read_words(a.body.split_whitespace().count() as i32);
        } else {
            ui.set_read_title("".into());
            ui.set_read_url("".into());
            ui.set_read_clipped(false);
            ui.set_read_words(0);
            ui.set_read_focus(false);
        }
        self.paging(ui);
    }

    pub(super) fn results(&mut self, ui: &AppWindow, data: &Value) {
        let rows: Vec<_> = data["items"].as_array().into_iter().flatten().take(PAGE)
            .map(|v| ReadingRow {
                key: v["id"].to_string().into(), heading: field(v,"title").into(),
                host: field(v,"host").into(), excerpt: field(v,"snippet").into(),
                starred: v["starred"] == true, finished: v["finished"] == true,
            }).collect();
        self.offset = data["offset"].as_u64().unwrap_or(0) as usize;
        ui.set_read_list_page((self.offset/PAGE + 1) as i32);
        ui.set_read_more(data["more"] == true);
        ui.set_read_results(model(rows));
        ui.set_read_list_scroll(0.);
    }

    pub(super) fn poll(&mut self, ui: &AppWindow) {
        let Some((_,rx)) = &self.pending else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(_) => Err("Reader helper stopped.".into()),
        };
        let (op,_) = self.pending.take().unwrap();
        ui.set_reader_busy(false);
        let data = match result {
            Ok(r) => r,
            Err(e) => {
                ui.set_read_message(e.into());
                return;
            }
        };
        match op {
            Op::List => {
                // Deleting or marking the final entry on a filtered page can empty it.
                let empty = data["items"].as_array().is_some_and(Vec::is_empty);
                if empty && self.offset > 0 && data["offset"].as_u64().unwrap_or(0) > 0 {
                    self.list(ui,0);
                } else {
                    self.results(ui,&data);
                }
            }
            Op::Save => {
                self.flags(ui,&data);
                ui.set_read_message(if data["duplicate"] == true {
                    "Already saved. Kept your reading status."
                } else { "Saved on this device." }.into());
                self.query.clear();
                ui.set_read_query("".into());
                ui.set_read_filter("all".into());
                self.list(ui,0);
            }
            Op::Open => {
                let source = field(&data,"source");
                if navigation::http_url(&source).is_none() {
                    ui.set_read_message("Invalid saved source.".into());
                    return;
                }
                let item = Article { source, title:field(&data,"title"), body:field(&data,"body"),
                    clipped:data["clipped"] == true };
                self.display(ui,Some(item),&data);
            }
            Op::Mark => {
                self.flags(ui,&data);
                self.list(ui,self.offset);
            }
            Op::Remove => {
                self.display(ui,None,&Value::Null);
                ui.set_read_message("Removed from your reading list.".into());
                self.list(ui,self.offset);
            }
        }
    }

    fn close(&mut self, ui: &AppWindow) {
        self.display(ui,None,&Value::Null);
        *self = Self::default();
        ui.set_reader_open(false);
        ui.set_read_results(ModelRc::default());
        ui.set_read_filter("all".into());
        ui.set_read_query("".into());
        ui.set_read_more(false);
        ui.set_read_list_page(1);
        ui.set_read_message("".into());
    }
}

impl Browser {
    pub(super) fn reader_action(&mut self, ui: &AppWindow, action: &str, key: &str) {
        if ui.get_desk_open() || self.reader.pending.is_some() { return; }
        let confirmed = ui.get_read_confirm();
        ui.set_read_confirm(false);
        ui.set_read_message("".into());
        let reader = &mut self.reader;
        match action {
            "show" | "preview" => {
                let article = self.page.as_ref().and_then(|p| reading::extract(&p.url,&p.document));
                if self.page.is_some() && article.is_none() {
                    ui.set_read_message("This page has no readable HTTP(S) text.".into());
                }
                reader.display(ui,article,&Value::Null);
                if action == "show" {
                    self.suggest_dismissed = true;
                    ui.set_suggestions(ModelRc::default());
                    ui.set_reader_open(true);
                    reader.list(ui,0);
                }
            }
            "hide" => {
                reader.close(ui);
                ui.invoke_focus_address();
            }
            "search" | "filter" => {
                reader.query = ui.get_read_query().to_string();
                if action == "filter" && matches!(key,"all"|"starred"|"unread") {
                    ui.set_read_filter(key.into());
                }
                reader.list(ui,0);
            }
            "older" if ui.get_read_more() => reader.list(ui,reader.offset+PAGE),
            "newer" => reader.list(ui,reader.offset.saturating_sub(PAGE)),
            "save" if reader.id == 0 => {
                if let Some(a) = &reader.article {
                    let request = json!({"action":"save","source":a.source,"title":a.title,
                        "body":a.body,"clipped":a.clipped});
                    reader.start(ui, Op::Save, request);
                }
            }
            "open" => {
                if let Ok(id) = key.parse::<i64>() {
                    reader.start(ui, Op::Open, json!({"action":"open","id":id}));
                }
            }
            "star" | "finish" if reader.id > 0 => {
                reader.start(ui, Op::Mark, json!({
                    "action":"mark","id":reader.id,"revision":reader.revision,
                    "starred":ui.get_read_starred() ^ (action == "star"),
                    "finished":ui.get_read_finished() ^ (action == "finish"),
                }));
            }
            "remove" if reader.id > 0 => {
                if confirmed {
                    reader.start(ui, Op::Remove, json!({"action":"remove","id":reader.id,
                        "revision":reader.revision}));
                } else {
                    ui.set_read_confirm(true);
                }
            }
            "previous" | "next" => {
                if action == "previous" { reader.part = reader.part.saturating_sub(1); }
                else if reader.part+1 < reader.parts.len() { reader.part += 1; }
                reader.paging(ui);
            }
            "source" if reader.id > 0 => {
                let url = reader.article.as_ref().and_then(|a| navigation::http_url(&a.source));
                if let Some(url) = url {
                    reader.close(ui);
                    self.navigate(url.to_string(),true,ui);
                }
            }
            _ => {}
        }
    }
}
