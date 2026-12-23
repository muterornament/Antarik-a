//! Only the current page of cells and the current slide enter Slint's model.
use super::super::{model, AppWindow, GridCell};
use serde_json::{json, Value};
use slint::{ModelRc, SharedString};

const ROWS: usize = 128;
const COLS: usize = 32;
const HEIGHT: usize = 8;
const WIDTH: usize = 4;
const MAX_SLIDES: usize = 64;
type Cells = Vec<Vec<String>>;

#[derive(Clone, Default, PartialEq)]
struct Slide {
    title: String,
    bullets: Vec<String>,
}

#[derive(Clone, Default, PartialEq)]
enum Source {
    #[default]
    Plain,
    Sheet(Cells),
    Deck(Vec<Slide>),
}

#[derive(Default)]
pub(super) struct Office {
    source: Source,
    baseline: Source,
    values: Option<Cells>,
    row: usize,
    col: usize,
    slide: usize,
}

fn column(col: usize) -> String {
    let letter = char::from(b'A' + (col % 26) as u8);
    if col < 26 { letter.to_string() } else { format!("A{letter}") }
}

fn get(cells: &[Vec<String>], row: usize, col: usize) -> &str {
    cells.get(row).and_then(|r| r.get(col)).map(String::as_str).unwrap_or("")
}

impl Office {
    pub(super) fn load(&mut self, ui: &AppWindow, data: &Value) {
        let source = match ui.get_desk_section().as_str() {
            "sheet" => Source::Sheet(serde_json::from_value(data["cells"].clone())
                .unwrap_or_else(|_| vec![vec![]])),
            "deck" => {
                let mut slides: Vec<Slide> = data["slides"].as_array().into_iter().flatten()
                    .map(|s| Slide {
                        title: super::string(s, "title"),
                        bullets: serde_json::from_value(s["bullets"].clone()).unwrap_or_default(),
                    }).collect();
                if slides.is_empty() { slides.push(Slide::default()); }
                Source::Deck(slides)
            }
            _ => Source::Plain,
        };
        *self = Self { baseline: source.clone(), source, ..Default::default() };
        ui.set_cell_input("".into());
        ui.set_cell_original("".into());
        ui.set_slide_heading("".into());
        ui.set_slide_body("".into());
        ui.set_original_heading("".into());
        ui.set_original_bullets("".into());
        ui.set_presenting(false);
        ui.set_grid_cells(ModelRc::default());
        ui.set_slide_points(ModelRc::default());
        self.sync(ui);
    }

    pub(super) fn untitled_slide(&self) -> Option<usize> {
        match &self.source {
            Source::Deck(slides) => slides.iter().position(|s| s.title.trim().is_empty()).map(|i| i+1),
            _ => None,
        }
    }

    pub(super) fn saved(&mut self, ui: &AppWindow) {
        self.baseline.clone_from(&self.source);
        self.sync(ui);
    }

    pub(super) fn discard(&mut self, ui: &AppWindow) {
        self.source.clone_from(&self.baseline);
        self.slide = 0;
        self.values = None;
        self.sync(ui);
    }

    pub(super) fn content(&self) -> Option<Value> {
        match &self.source {
            Source::Sheet(cells) => Some(json!({"kind":"spreadsheet","cells":cells})),
            Source::Deck(slides) => Some(json!({"kind":"presentation","slides":slides.iter()
                .map(|s| json!({"title":s.title,"bullets":s.bullets})).collect::<Vec<_>>()})),
            Source::Plain => None,
        }
    }

    pub(super) fn calculate(&self, force: bool) -> Option<Value> {
        if let Source::Sheet(cells) = &self.source {
            if force || cells.iter().flatten().any(|v| v.starts_with('=')) {
                return Some(json!({"op":"calculate","cells":cells}));
            }
        }
        None
    }

    pub(super) fn calculated(&mut self, ui: &AppWindow, mut data: Value) {
        self.values = serde_json::from_value(data["values"].take()).ok();
        self.sync(ui);
        if self.values.is_none() {
            ui.set_desk_message("Could not read calculated values. Formulas are preserved.".into());
        }
    }

    // Commit the active field before *every* selection, navigation and save.
    pub(super) fn commit(&mut self, ui: &AppWindow) -> Result<(), &'static str> {
        match &mut self.source {
            Source::Sheet(cells) => {
                let value = ui.get_cell_input().to_string();
                if value.len() > 256 || value.contains(['\r', '\n', '\0']) {
                    return Err("A cell supports one line of up to 256 UTF-8 bytes.");
                }
                if value != get(cells, self.row, self.col) {
                    if cells.len() <= self.row { cells.resize_with(self.row + 1, Vec::new); }
                    let row = &mut cells[self.row];
                    if row.len() <= self.col { row.resize_with(self.col + 1, String::new); }
                    row[self.col] = value;
                    self.values = None;
                }
            }
            Source::Deck(slides) => {
                let slide = &mut slides[self.slide];
                let title = ui.get_slide_heading().to_string();
                let body = ui.get_slide_body().to_string().replace("\r\n", "\n");
                if title.len() > 256 || title.contains(['\r', '\n', '\0']) {
                    return Err("Use a single slide title of up to 256 UTF-8 bytes.");
                }
                if body.contains(['\r','\0']) || body.split('\n').count() > 24 ||
                    body.split('\n').any(|line| line.len() > 1024) {
                    return Err("Use up to 24 bullet lines, each up to 1,024 UTF-8 bytes.");
                }
                slide.title = title;
                if body != slide.bullets.join("\n") {
                    slide.bullets = if body.is_empty() { vec![] }
                        else { body.split('\n').map(str::to_owned).collect() };
                }
            }
            Source::Plain => {}
        }
        Ok(())
    }

    pub(super) fn action(&mut self, ui: &AppWindow, action: &str, index: i32) -> bool {
        if let Err(message) = self.commit(ui) {
            ui.set_desk_message(message.into());
            return false;
        }
        ui.set_desk_message("".into());
        match &mut self.source {
            Source::Sheet(_) => match action {
                "select" if (0..(ROWS * COLS) as i32).contains(&index) => {
                    self.row = index as usize / COLS;
                    self.col = index as usize % COLS;
                }
                "enter" => self.row = (self.row + 1).min(ROWS - 1),
                "up" => self.row = self.row.saturating_sub(HEIGHT),
                "down" => self.row = (self.row + HEIGHT).min(ROWS - 1),
                "left" => self.col = self.col.saturating_sub(WIDTH),
                "right" => self.col = (self.col + WIDTH).min(COLS - 1),
                _ => {}
            },
            Source::Deck(slides) => {
                let i = self.slide;
                let n = slides.len();
                match action {
                    "previous" if i > 0 => self.slide -= 1,
                    "following" if i + 1 < n => self.slide += 1,
                    "earlier" if i > 0 => { slides.swap(i, i-1); self.slide -= 1; }
                    "later" if i + 1 < n => { slides.swap(i, i+1); self.slide += 1; }
                    "add" | "duplicate" if n < MAX_SLIDES => {
                        let next = if action == "add" { Slide::default() } else { slides[i].clone() };
                        slides.insert(i + 1, next);
                        self.slide += 1;
                    }
                    "remove" if n > 1 => {
                        slides.remove(i);
                        self.slide = i.min(n - 2);
                    }
                    "present" => ui.set_presenting(true),
                    "finish" => ui.set_presenting(false),
                    _ => {}
                }
            }
            Source::Plain => {}
        }
        self.sync(ui);
        true
    }

    fn sync(&self, ui: &AppWindow) {
        ui.set_office_modified(self.source != self.baseline);
        match &self.source {
            Source::Sheet(cells) => {
                let top = self.row / HEIGHT * HEIGHT;
                let left = self.col / WIDTH * WIDTH;
                ui.set_cell_name(format!("{}{}",column(self.col),self.row+1).into());
                let input = get(cells, self.row, self.col);
                ui.set_cell_input(input.into());
                ui.set_cell_original(input.into());
                ui.set_row_base(top as i32);
                ui.set_col_base(left as i32);
                ui.set_showing_values(self.values.is_some());
                ui.set_grid_range(format!("{}{} – {}{}", column(left),top+1,
                    column(left+WIDTH-1),top+HEIGHT).into());
                let mut grid = Vec::with_capacity((WIDTH + 1) * (HEIGHT + 1));
                for y in 0..=HEIGHT {
                    for x in 0..=WIDTH {
                        let r = top + y.saturating_sub(1);
                        let c = left + x.saturating_sub(1);
                        let header = x == 0 || y == 0;
                        let raw = get(cells, r, c);
                        let formula = !header && raw.starts_with('=');
                        let value = if formula {
                            self.values.as_ref().map(|v| get(v, r, c)).unwrap_or(raw)
                        } else { raw };
                        let label = match (x,y) {
                            (0,0) => String::new(),
                            (0,_) => (r+1).to_string(),
                            (_,0) => column(c),
                            _ => value.to_owned(),
                        };
                        grid.push(GridCell {
                            label: label.into(), row: y as i32, col: x as i32,
                            index: (r * COLS + c) as i32, header,
                            selected: !header && self.row == r && self.col == c,
                            formula, failed: formula && value.starts_with('#'),
                        });
                    }
                }
                ui.set_grid_cells(model(grid));
            }
            Source::Deck(slides) => {
                let active = &slides[self.slide];
                ui.set_slide_number((self.slide+1) as i32);
                ui.set_slide_count(slides.len() as i32);
                ui.set_slide_heading(active.title.as_str().into());
                ui.set_slide_body(active.bullets.join("\n").into());
                ui.set_original_heading(ui.get_slide_heading());
                ui.set_original_bullets(ui.get_slide_body());
                ui.set_slide_points(model(active.bullets.iter()
                    .map(|s| SharedString::from(s.as_str())).collect()));
            }
            Source::Plain => {}
        }
    }
}
