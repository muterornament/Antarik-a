mod office;
use super::{model, AppWindow, Browser, DeskFields, DeskRow, Draw};
use antariksa::workspace;
use serde_json::{json, Value};
use slint::ModelRc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

enum Operation { List, Open, Save, Calculate, Export }

#[derive(Default)]
pub(super) struct Desk {
    pending: Option<(Operation, Receiver<Result<Value, String>>)>,
    office: office::Office,
    id: String,
    revision: i64,
    query: String,
    offset: usize,
}

fn string(data: &Value, key: &str) -> String {
    data[key].as_str().unwrap_or_default().to_owned()
}

impl Desk {
    fn start(&mut self, ui: &AppWindow, op: Operation, data: Value) {
        let (tx, rx) = mpsc::channel();
        self.pending = Some((op, rx));
        ui.set_desk_busy(true);
        std::thread::spawn(move || {
            let _ = tx.send(workspace::request(data));
        });
    }

    fn list(&mut self, ui: &AppWindow, offset: usize) {
        self.start(ui, Operation::List, json!({
            "op":"list", "section":ui.get_desk_section().as_str(),
            "query":self.query, "offset":offset,
        }));
    }

    #[cfg(test)]
    pub(super) fn test_values(&mut self, ui: &AppWindow, data: Value) {
        self.office.calculated(ui, data);
    }

    pub(super) fn fill(&mut self, ui: &AppWindow, item: &Value) {
        self.office.load(ui, &item["content"]);
        ui.set_export_path("".into());
        self.update_fields(ui,item);
    }

    fn update_fields(&mut self, ui: &AppWindow, item: &Value) {
        self.id = string(item, "id");
        self.revision = item["revision"].as_i64().unwrap_or(0);
        let fields = DeskFields {
            heading: string(item, "title").into(),
            body: string(item, "body").into(),
            sender: string(item, "from").into(),
            recipient: string(item, "to").into(),
            done: item["done"].as_bool().unwrap_or(false),
        };
        ui.set_desk_id(self.id.as_str().into());
        ui.set_desk_title(fields.heading.clone());
        ui.set_desk_body(fields.body.clone());
        ui.set_desk_sender(fields.sender.clone());
        ui.set_desk_recipient(fields.recipient.clone());
        ui.set_desk_done(fields.done);
        ui.set_desk_baseline(fields);
        ui.set_desk_message("".into());
    }

    fn section(&mut self, ui: &AppWindow, section: &str) {
        ui.set_desk_section(section.into());
        self.fill(ui, &Value::Null);
        self.query.clear();
        self.offset = 0;
        ui.set_desk_query("".into());
        ui.set_desk_rows(ModelRc::default());
        ui.set_desk_page(1);
        ui.set_desk_more(false);
        self.list(ui, 0);
    }

    pub(super) fn poll(&mut self, ui: &AppWindow) {
        let Some((_, rx)) = &self.pending else { return };
        let response = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(_) => Err("Workspace helper stopped.".into()),
        };
        let (op, _) = self.pending.take().unwrap();
        ui.set_desk_busy(false);
        let data = match response {
            Ok(value) => value,
            Err(message) => {
                ui.set_desk_message(message.into());
                return;
            }
        };
        match op {
            Operation::List => {
                self.offset = data["offset"].as_u64().unwrap_or(0) as usize;
                ui.set_desk_page((self.offset / 24 + 1) as i32);
                ui.set_desk_more(data["more"].as_bool().unwrap_or(false));
                let rows = data["items"].as_array().into_iter().flatten().take(24)
                    .map(|row| DeskRow {
                        key: string(row, "id").into(),
                        heading: string(row, "title").into(),
                        done: row["done"].as_bool().unwrap_or(false),
                    }).collect();
                ui.set_desk_rows(model(rows));
                ui.set_desk_scroll(0.);
            }
            Operation::Open => {
                self.fill(ui, &data);
                if let Some(request) = self.office.calculate(false) {
                    self.start(ui, Operation::Calculate, request);
                }
            }
            Operation::Save => {
                self.update_fields(ui, &data);
                self.office.saved(ui);
                ui.set_export_path("".into());
                ui.set_desk_message(format!("Saved locally · revision {}", self.revision).into());
                self.query.clear();
                ui.set_desk_query("".into());
                self.list(ui, 0);
            }
            Operation::Calculate => self.office.calculated(ui, data),
            Operation::Export => {
                ui.set_export_path(string(&data, "path").into());
                ui.set_desk_message("Export saved locally. Copy the path below.".into());
            }
        }
    }
}

impl Browser {
    pub(super) fn office_action(&mut self, ui: &AppWindow, action: &str, index: i32) {
        if self.desk.pending.is_some() { return; }
        if !self.desk.office.action(ui, action, index) { return; }
        if matches!(action, "calculate" | "enter") {
            if let Some(request) = self.desk.office.calculate(action == "calculate") {
                self.desk.start(ui, Operation::Calculate, request);
            }
        }
    }

    pub(super) fn desktop_action(&mut self, ui: &AppWindow, action: &str, key: &str) {
        if self.desk.pending.is_some() { return; }
        if ui.get_desk_dirty() && !matches!(action, "save" | "copy" | "discard" | "search" | "prev" | "next") {
            ui.set_desk_message("Save or discard your edits before leaving this item.".into());
            return;
        }
        ui.set_desk_message("".into());
        match action {
            "show" => {
                self.suggest_dismissed = true;
                ui.set_suggestions(ModelRc::default());
                ui.set_desk_open(true);
                self.desk.section(ui, "note");
            }
            "hide" => {
                ui.set_desk_section("note".into());
                self.desk.fill(ui, &Value::Null);
                self.desk.query.clear();
                ui.set_desk_query("".into());
                ui.set_desk_rows(ModelRc::default());
                ui.set_desk_open(false);
                ui.invoke_focus_address();
            }
            "section" if matches!(key, "note" | "task" | "document" | "draft" | "sheet" | "deck") => {
                self.desk.section(ui, key);
            }
            "search" => {
                self.desk.query = ui.get_desk_query().to_string();
                self.desk.list(ui, 0);
            }
            "prev" => self.desk.list(ui, self.desk.offset.saturating_sub(24)),
            "next" if ui.get_desk_more() => self.desk.list(ui, self.desk.offset + 24),
            "open" => self.desk.start(ui, Operation::Open, json!({
                "op":"open", "section":ui.get_desk_section().as_str(), "id":key,
            })),
            "new" => self.desk.fill(ui, &Value::Null),
            "export" if !self.desk.id.is_empty() => {
                let section = ui.get_desk_section();
                let format = if section.as_str() == "sheet" { "csv" } else { "html" };
                self.desk.start(ui, Operation::Export, json!({
                    "op":"export", "section":section.as_str(), "format":format,
                    "id":self.desk.id, "revision": self.desk.revision,
                }));
            }
            "discard" => {
                self.desk.office.discard(ui);
                let old = ui.get_desk_baseline();
                ui.set_desk_title(old.heading);
                ui.set_desk_body(old.body);
                ui.set_desk_sender(old.sender);
                ui.set_desk_recipient(old.recipient);
                ui.set_desk_done(old.done);
            }
            "clip" => {
                let Some(page) = &self.page else { return };
                let words = self.layout.iter().flat_map(|(_, layout)| &layout.commands)
                    .filter_map(|cmd| match cmd {
                        Draw::Text { text, .. } => Some(text.as_str()),
                        _ => None,
                    });
                if let Some((title, body)) = workspace::clip(&page.url, &page.document.title, words) {
                    self.desk.fill(ui, &Value::Null);
                    ui.set_desk_title(title.into());
                    ui.set_desk_body(body.into());
                    ui.set_desk_message("Review the excerpt before saving.".into());
                } else {
                    ui.set_desk_message("Open an HTTP or HTTPS page to clip it.".into());
                }
            }
            "save" | "copy" => {
                if !self.desk.office.action(ui, "commit", 0) { return; }
                if let Some(n) = self.desk.office.untitled_slide() {
                    ui.set_desk_message(format!("Give slide {n} a title before saving.").into());
                    return;
                }
                let copy = action == "copy";
                let mut item = json!({
                    "id":if copy { "" } else { self.desk.id.as_str() },
                    "revision":if copy { 0 } else { self.desk.revision },
                    "section":ui.get_desk_section().as_str(),
                    "title":ui.get_desk_title().as_str(),
                    "body":ui.get_desk_body().as_str(),
                    "from":ui.get_desk_sender().as_str(),
                    "to":ui.get_desk_recipient().as_str(),
                    "done":ui.get_desk_done(),
                });
                if let Some(content) = self.desk.office.content() { item["content"] = content; }
                self.desk.start(ui, Operation::Save, json!({"op":"save","item":item}));
            }
            _ => {}
        }
    }
}
