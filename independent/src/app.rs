//! Native Slint chrome; Antariksa owns navigation, HTML/CSS layout and display lists.
mod desk;
mod reader;
use antariksa::{
    document::{Element, Node},
    layout::{self, Command as Draw},
    navigation,
    network::{self, Page},
};
use slint::{Color, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
slint::include_modules!();
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};
const MAX_TABS: usize = 8;
const HOME: &str = "antariksa:home";
const DEMO: &str = "antariksa:demo";
struct Tab {
    history: Vec<String>,
    pos: usize,
    title: String,
}
impl Tab {
    fn new() -> Self {
        Self {
            history: vec![HOME.into()],
            pos: 0,
            title: "New tab".into(),
        }
    }
    fn url(&self) -> &str {
        &self.history[self.pos]
    }
    fn record(&mut self, url: String) {
        if self.url() == url {
            return;
        }
        self.history.truncate(self.pos + 1);
        self.history.push(url);
        if self.history.len() > 32 {
            self.history.remove(0);
        }
        self.pos = self.history.len() - 1;
    }
}
struct Search {
    child: Child,
}
impl Drop for Search {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn search_start() -> Result<(Search, Receiver<Option<String>>), String> {
    let dir = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("Executable directory unavailable")?
        .to_path_buf();
    let exe = dir.join(if cfg!(windows) {
        "akshaya-search.exe"
    } else {
        "akshaya-search"
    });
    if !exe.is_file() {
        return Err("Akṣaya binary not bundled. Direct browsing is available.".into());
    }
    let data = antariksa::workspace::data_folder()?;
    std::fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    let db = data.join("search.sqlite");
    let starter = dir.join("starter.sqlite");
    if !db.exists() && starter.is_file() {
        std::fs::copy(starter, &db).map_err(|e| e.to_string())?;
    }
    let mut cmd = Command::new(exe);
    cmd.arg("--db")
        .arg(db)
        .args(["--memory", "ultra", "serve", "127.0.0.1:0"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let output = child
        .stdout
        .take()
        .ok_or("Akṣaya startup output unavailable")?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let mut reader = BufReader::new(output);
        let root = if reader.read_line(&mut line).is_ok() {
            line.split_whitespace().find_map(|part| {
                navigation::http_url(part)
                    .filter(|u| u.host_str() == Some("127.0.0.1") && u.port().is_some())
                    .map(|u| u.origin().ascii_serialization())
            })
        } else {
            None
        };
        let _ = tx.send(root);
        // Drain subsequent output until process exit.
        while reader.read_line(&mut line).is_ok_and(|n| n > 0) {
            line.clear();
        }
    });
    Ok((Search { child }, rx))
}
pub struct Browser {
    desk: desk::Desk,
    reader: reader::Reader,
    tabs: Vec<Tab>,
    active: usize,
    address: String,
    page: Option<Page>,
    layout: Option<(f32, layout::Layout)>,
    pending: Option<Receiver<(u64, Result<Page, String>)>>,
    cancel: Option<Arc<AtomicBool>>,
    queued: Option<(u64, String)>,
    generation: u64,
    loading: bool,
    error: Option<String>,
    search: Option<Search>,
    startup: Option<Receiver<Option<String>>>,
    root: Option<String>,
    search_status: String,
    console_log: Vec<String>,
    js: Option<Receiver<Result<String, String>>>,
    reset_scroll: bool,
    form_index: usize,
    band: Option<(f32, f32, String)>,
    inspector_dirty: bool,
    inspector_mode: i32,
    band_clipped: bool,
    zoom: f32,
    images: HashMap<usize, Image>,
    find_query: String,
    find_index: Option<usize>,
    suggest_key: String,
    suggest_since: Instant,
    suggest_sent: bool,
    suggest_dismissed: bool,
    suggest_pending: Option<Receiver<(String, Vec<String>)>>,
}
impl Browser {
    fn new(start_search: bool) -> Self {
        let (search, startup, search_status) = match if start_search {
            search_start()
        } else {
            Err("Local test".into())
        } {
            Ok((s, r)) => (Some(s), Some(r), "Starting Akṣaya…".into()),
            Err(e) => (None, None, e),
        };
        Self {
            desk: desk::Desk::default(),
            reader: reader::Reader::default(),
            tabs: vec![Tab::new()],
            active: 0,
            address: String::new(),
            page: None,
            layout: None,
            pending: None,
            cancel: None,
            queued: None,
            generation: 0,
            loading: false,
            error: None,
            search,
            startup,
            root: None,
            search_status,
            console_log: vec![],
            js: None,
            reset_scroll: false,
            form_index: 0,
            band: None,
            inspector_dirty: true,
            inspector_mode: -1,
            band_clipped: false,
            zoom: 1.,
            images: HashMap::new(),
            find_query: String::new(),
            find_index: None,
            suggest_key: String::new(),
            suggest_since: Instant::now(),
            suggest_sent: false,
            suggest_dismissed: false,
            suggest_pending: None,
        }
    }
    fn poll_suggestions(&mut self, ui: &AppWindow) {
        let typed = ui.get_address();
        let key = if self.root.is_some()
            && !self.loading
            && typed.as_str() != self.address
            && network::suggestion_query(typed.as_str())
        {
            typed.to_string()
        } else {
            String::new()
        };
        if key != self.suggest_key {
            self.suggest_key = key;
            self.suggest_since = Instant::now();
            self.suggest_sent = false;
            self.suggest_dismissed = false;
            ui.set_suggestions(ModelRc::default());
        }
        match self.suggest_pending.as_ref().map(|r| r.try_recv()) {
            Some(Ok((key, items))) => {
                self.suggest_pending = None;
                if key == self.suggest_key && !self.suggest_dismissed {
                    ui.set_suggestions(model(items.into_iter().map(SharedString::from).collect()));
                }
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => self.suggest_pending = None,
            _ => {}
        }
        if self.suggest_pending.is_none()
            && !self.suggest_key.is_empty()
            && !self.suggest_sent
            && !self.suggest_dismissed
            && self.suggest_since.elapsed() >= Duration::from_millis(280)
        {
            if let Some(root) = self.root.clone() {
                let key = self.suggest_key.clone();
                let (tx, rx) = mpsc::channel();
                self.suggest_sent = true;
                self.suggest_pending = Some(rx);
                std::thread::spawn(move || {
                    let items = network::fetch_suggestions(&root, &key).unwrap_or_default();
                    let _ = tx.send((key, items));
                });
            }
        }
    }
    fn poll(&mut self, ui: &AppWindow) {
        if let Some(rx) = &self.startup {
            match rx.try_recv() {
                Ok(root) => {
                    self.root = root;
                    self.search_status = if self.root.is_some() {
                        "Akṣaya · local index ready".into()
                    } else {
                        "Akṣaya startup failed".into()
                    };
                    self.startup = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.startup = None;
                    self.search_status = "Akṣaya startup failed".into();
                }
                _ => {}
            }
        }
        if self
            .search
            .as_mut()
            .is_some_and(|s| s.child.try_wait().is_ok_and(|v| v.is_some()))
        {
            self.search = None;
            self.root = None;
            self.search_status = "Akṣaya stopped".into();
        }
        let received = self.pending.as_ref().map(|r| r.try_recv());
        match received {
            Some(Ok((gen, result))) => {
                self.pending = None;
                self.cancel = None;
                if gen == self.generation {
                    self.loading = false;
                    match result {
                        Ok(page) => {
                            self.tabs[self.active].title = page.document.title.clone();
                            self.address = page.url.clone();
                            let tab = &mut self.tabs[self.active];
                            tab.history[tab.pos] = page.url.clone();
                            self.page = Some(page);
                            self.layout = None;
                            self.inspector_dirty = true;
                            self.reset_scroll = true;
                            self.form_index = 0;
                            ui.set_address(self.address.clone().into());
                            self.sync_forms(ui);
                            self.sync_tabs(ui);
                        }
                        Err(e) => {
                            self.error = Some(e);
                            self.tabs[self.active].title = "Load failed".into();
                            self.sync_tabs(ui);
                        }
                    }
                }
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.pending = None;
                self.cancel = None;
                if self.queued.is_none() && self.loading {
                    self.loading = false;
                    self.error = Some("Document worker terminated.".into());
                }
            }
            _ => {}
        }
        if self.pending.is_none() {
            if let Some((gen, url)) = self.queued.take() {
                self.launch(gen, url);
            }
        }
        if let Some(rx) = &self.js {
            match rx.try_recv() {
                Ok(result) => {
                    self.inspector_dirty = true;
                    self.console_log
                        .push(result.unwrap_or_else(|e| format!("Error: {e}")));
                    self.js = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.inspector_dirty = true;
                    self.console_log.push("Console worker terminated.".into());
                    self.js = None;
                }
                _ => {}
            }
        }
        self.desk.poll(ui);
        self.reader.poll(ui);
        if !ui.get_desk_open() && !ui.get_reader_open() {
            self.poll_suggestions(ui);
        }
        if self.console_log.len() > 32 {
            self.console_log.drain(..self.console_log.len() - 32);
        }
    }
    fn launch(&mut self, gen: u64, url: String) {
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        std::thread::spawn(move || {
            let result = network::fetch_with_cancel(&url, &cancel);
            let _ = tx.send((gen, result));
        });
    }
    fn navigate(&mut self, url: String, record: bool, ui: &AppWindow) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        self.generation = self.generation.wrapping_add(1);
        self.inspector_dirty = true;
        self.queued = None;
        self.page = None;
        self.suggest_key.clear();
        ui.set_suggestions(ModelRc::default());
        self.images.clear();
        self.find_index = None;
        self.layout = None;
        self.error = None;
        self.reset_scroll = true;
        self.band = None;
        self.form_index = 0;
        ui.set_paint_items(ModelRc::default());
        ui.set_content_height(1.);
        if record {
            self.tabs[self.active].record(url.clone());
        }
        self.address = if url == HOME {
            String::new()
        } else {
            url.clone()
        };
        ui.set_address(self.address.clone().into());
        if url == HOME {
            self.tabs[self.active].title = "New tab".into();
            self.loading = false;
            ui.invoke_focus_address();
            self.sync_forms(ui);
            self.sync_tabs(ui);
            return;
        }
        if url == DEMO {
            self.page = Some(network::demo());
            self.tabs[self.active].title = "Engine lab".into();
            self.loading = false;
            self.sync_forms(ui);
            self.sync_tabs(ui);
            return;
        }
        self.loading = true;
        self.tabs[self.active].title = "Loading…".into();
        if self.pending.is_some() {
            self.queued = Some((self.generation, url));
        } else {
            self.launch(self.generation, url);
        }
        self.sync_forms(ui);
        self.sync_tabs(ui);
    }
    fn submit(&mut self, text: &str, ui: &AppWindow) {
        match navigation::address(text, self.root.as_deref()) {
            Ok(url) => self.navigate(url, true, ui),
            Err(e) => self.error = Some(e),
        }
    }
    fn tab(&mut self, i: usize, ui: &AppWindow) {
        if i < self.tabs.len() && i != self.active {
            self.active = i;
            self.reload(ui);
        }
    }
    fn new_tab(&mut self, ui: &AppWindow) {
        if self.tabs.len() < MAX_TABS {
            self.tabs.push(Tab::new());
            self.active = self.tabs.len() - 1;
            self.navigate(HOME.into(), false, ui);
        }
    }
    fn close_tab(&mut self, i: usize, ui: &AppWindow) {
        if i >= self.tabs.len() {
            return;
        }
        self.tabs.remove(i);
        if i < self.active {
            self.active -= 1;
            self.sync_tabs(ui);
            return;
        }
        if i > self.active {
            self.sync_tabs(ui);
            return;
        }
        if self.tabs.is_empty() {
            self.tabs.push(Tab::new());
        }
        self.active = self.active.min(self.tabs.len() - 1);
        self.reload(ui);
    }
    fn stop(&mut self, ui: &AppWindow) {
        if !self.loading {
            return;
        }
        // Invalidate the outstanding result, but keep at most one blocking HTTP
        // worker alive until its bounded request completes.
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        self.generation = self.generation.wrapping_add(1);
        self.queued = None;
        self.loading = false;
        self.error = Some("Navigation stopped. Reload to retry.".into());
        self.tabs[self.active].title = "Stopped".into();
        self.sync_tabs(ui);
    }
    fn change_zoom(&mut self, delta: i32, ui: &AppWindow) {
        let percent = if delta == 0 {
            100
        } else {
            ((self.zoom * 100.).round() as i32 + delta * 10).clamp(60, 180)
        };
        self.zoom = percent as f32 / 100.;
        self.layout = None;
        self.band = None;
        self.find_index = None;
        self.reset_scroll = true;
        ui.set_zoom_percent(percent);
    }
    fn matches(&self, needle: &str) -> Vec<(f32, f32)> {
        if needle.is_empty() {
            return vec![];
        }
        let Some((_, display)) = &self.layout else {
            return vec![];
        };
        let mut result: Vec<_> = display
            .commands
            .iter()
            .filter_map(|c| match c {
                Draw::Text { rect, text, .. } if text.to_lowercase().contains(needle) => {
                    Some((rect.y, rect.x))
                }
                _ => None,
            })
            .collect();
        result.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        result
    }
    fn jump_find(&mut self, direction: i32, ui: &AppWindow) {
        let needle = ui
            .get_needle()
            .chars()
            .take(128)
            .collect::<String>()
            .to_lowercase();
        if needle != self.find_query {
            self.find_query = needle.clone();
            self.find_index = None;
        }
        let matches = self.matches(&needle);
        if matches.is_empty() {
            self.find_index = None;
            return;
        }
        let n = matches.len();
        let i = match self.find_index {
            Some(i) if direction < 0 => (i + n - 1) % n,
            Some(i) => (i + 1) % n,
            None if direction < 0 => n - 1,
            None => 0,
        };
        self.find_index = Some(i);
        let max_scroll = (ui.get_content_height() - ui.get_page_height()).max(0.);
        ui.set_page_offset(-(matches[i].0 * self.zoom - 24.).clamp(0., max_scroll));
        self.band = None;
    }
    fn reload(&mut self, ui: &AppWindow) {
        let u = self.tabs[self.active].url().to_owned();
        self.navigate(u, false, ui);
    }
    fn back(&mut self, ui: &AppWindow, forward: bool) {
        let tab = &mut self.tabs[self.active];
        if forward {
            if tab.pos + 1 >= tab.history.len() {
                return;
            }
            tab.pos += 1;
        } else {
            if tab.pos == 0 {
                return;
            }
            tab.pos -= 1;
        }
        self.reload(ui);
    }
    fn run_js(&mut self, s: String, ui: &AppWindow) {
        if self.js.is_some() || s.trim().is_empty() {
            return;
        }
        ui.set_console_input("".into());
        self.inspector_dirty = true;
        if s.len() > 4096 {
            self.console_log.push("Expression exceeds 4 KiB.".into());
            return;
        }
        self.console_log.push(format!("> {s}"));
        #[cfg(feature = "javascript")]
        {
            let (tx, rx) = mpsc::channel();
            self.js = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(antariksa::script::isolated(&s));
            });
        }
        #[cfg(not(feature = "javascript"))]
        self.console_log
            .push("JavaScript feature not built.".into());
    }
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}
fn color(c: [u8; 3]) -> Color {
    Color::from_rgb_u8(c[0], c[1], c[2])
}
fn dom_tree(output: &mut String, e: &Element, depth: usize, remaining: &mut usize) {
    if *remaining == 0 || depth > 12 {
        return;
    }
    *remaining -= 1;
    output.push_str(&format!(
        "{}<{}{}>\n",
        "  ".repeat(depth),
        e.tag,
        e.id.as_ref().map(|id| format!("#{id}")).unwrap_or_default()
    ));
    for child in &e.children {
        if let Node::Element(e) = child {
            dom_tree(output, e, depth + 1, remaining);
        }
    }
}
impl Browser {
    fn sync_tabs(&self, ui: &AppWindow) {
        ui.set_tabs(model(
            self.tabs
                .iter()
                .enumerate()
                .map(|(i, t)| TabView {
                    title: t.title.chars().take(75).collect::<String>().into(),
                    active: i == self.active,
                })
                .collect(),
        ));
        let t = &self.tabs[self.active];
        ui.set_can_back(t.pos > 0);
        ui.set_can_forward(t.pos + 1 < t.history.len());
        ui.set_can_new(self.tabs.len() < MAX_TABS);
    }
    fn sync_forms(&self, ui: &AppWindow) {
        let forms = self
            .page
            .as_ref()
            .map(|p| p.document.forms.as_slice())
            .unwrap_or(&[]);
        ui.set_form_count(forms.len() as i32);
        ui.set_form_index(self.form_index as i32);
        let items = forms
            .get(self.form_index)
            .map(|form| {
                form.fields
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| !f.hidden)
                    .map(|(i, f)| FormField {
                        index: i as i32,
                        label: f.label.clone().into(),
                        value: f.value.clone().into(),
                        options: model(
                            f.options
                                .iter()
                                .map(|(_, l)| SharedString::from(l.as_str()))
                                .collect(),
                        ),
                        selected_index: f
                            .options
                            .iter()
                            .position(|(v, _)| *v == f.value)
                            .unwrap_or(0) as i32,
                    })
                    .collect()
            })
            .unwrap_or_default();
        ui.set_form_fields(model(items));
    }
    fn field(&mut self, index: i32) -> Option<&mut antariksa::document::Field> {
        self.page
            .as_mut()?
            .document
            .forms
            .get_mut(self.form_index)?
            .fields
            .get_mut(index as usize)
            .filter(|f| !f.hidden)
    }
    fn quick(&mut self, name: &str, ui: &AppWindow) {
        let url = match name {
            "demo" => Some(DEMO.into()),
            "example" => Some("https://example.org/".into()),
            _ => self.root.as_deref().and_then(|root| navigation::local_service_url(root, name)),
        };
        if let Some(url) = url {
            self.navigate(url, true, ui);
        }
    }
    fn inspector(&self, mode: i32) -> String {
        if mode == 3 {
            return format!("JavaScript console\nExplicit evaluation in a fresh Boa child process. No DOM, network or filesystem bindings. Not an OS sandbox.\n\n{}", self.console_log.join("\n"));
        }
        let Some(p) = &self.page else {
            return "No document.".into();
        };
        match mode {
            0 => {
                let mut out = format!("{} projected nodes\n\n", p.document.node_count);
                dom_tree(&mut out, &p.document.root, 0, &mut 512);
                out
            }
            1 => {
                let source = &p.document.source;
                let mut end = source.len().min(16384);
                while !source.is_char_boundary(end) { end -= 1; }
                format!("First 16 KiB of normalized source\n\n{}", &source[..end])
            }
            2 => format!("{}\n\n{}\nDocument bytes: {}\nSame-origin stylesheets: {}\nScripts not executed: {}\nDecoded images: {} ({} KiB)\nTruncated: {}\n\nDirect HTTP(S), no cookies or WebView.", p.url, p.status, p.bytes, p.stylesheet_count, p.document.scripts, p.document.image_count, p.document.image_bytes / 1024, p.document.truncated),
            _ => String::new()
        }
    }
    fn refresh(&mut self, ui: &AppWindow) {
        ui.set_is_home(self.tabs[self.active].url() == HOME);
        ui.set_has_page(self.page.is_some());
        ui.set_loading(self.loading);
        ui.set_search_ready(self.root.is_some());
        ui.set_search_status(self.search_status.clone().into());
        ui.set_error_message(self.error.clone().unwrap_or_default().into());
        ui.set_console_busy(self.js.is_some());
        let mode = ui.get_tool_mode();
        if mode >= 0 && (self.inspector_dirty || self.inspector_mode != mode) {
            self.inspector_mode = mode;
            self.inspector_dirty = false;
            let content = self.inspector(mode);
            if ui.get_inspector_text().as_str() != content {
                ui.set_inspector_text(content.into());
            }
        }
        if self.reset_scroll {
            ui.set_page_offset(0.);
            self.reset_scroll = false;
            self.band = None;
        }
        let mut status = if self.loading {
            "Fetching document…".to_owned()
        } else if let Some(error) = &self.error {
            error.clone()
        } else if let Some(p) = &self.page {
            format!(
                "{} · {} KiB · {} nodes · {} CSS rules",
                p.status,
                p.bytes / 1024,
                p.document.node_count,
                p.document.rule_count
            )
        } else {
            "Independent Rust engine".into()
        };
        if let Some(page) = &self.page {
            let zoom = self.zoom;
            let width = (ui.get_page_width() / zoom).max(200.);
            if self
                .layout
                .as_ref()
                .is_none_or(|(w, _)| (w - width).abs() > 1.)
            {
                let mut cache = HashMap::new();
                let display = layout::build(&page.document, width, |word, size| {
                    let key = (word.to_owned(), size.to_bits());
                    if let Some(&w) = cache.get(&key) {
                        return w;
                    }
                    ui.set_measure_word(word.into());
                    ui.set_measure_size(size * zoom);
                    let w = ui.get_measured_width() / zoom;
                    let w = if w.is_finite() && w > 0. {
                        w
                    } else {
                        word.chars().count() as f32 * size * 0.6
                    };
                    if cache.len() < 2048 {
                        cache.insert(key, w);
                    }
                    w
                });
                ui.set_content_height((display.height * zoom).max(1.));
                self.layout = Some((width, display));
                self.band = None;
            }
            if let Some((_, display)) = &self.layout {
                let top = (-ui.get_page_offset()).max(0.);
                let height = ui.get_page_height().max(1.);
                let needle = ui
                    .get_needle()
                    .chars()
                    .take(128)
                    .collect::<String>()
                    .to_lowercase();
                if needle != self.find_query {
                    self.find_query = needle.clone();
                    self.find_index = None;
                }
                if self.band.as_ref().is_none_or(|(_, _, n)| *n != needle) {
                    let count = display.commands.iter().filter(|c| matches!(c,Draw::Text {text,..} if !needle.is_empty() && text.to_lowercase().contains(&needle))).count();
                    ui.set_find_count(count as i32);
                }
                if self.band.as_ref().is_none_or(|(t, h, n)| {
                    (t - top).abs() > 128. || (h - height).abs() > 1. || *n != needle
                }) {
                    let (items, clipped) =
                        project(display, top, height, &needle, zoom, &mut self.images);
                    ui.set_paint_items(model(items));
                    self.band = Some((top, height, needle));
                    self.band_clipped = clipped;
                }
                if self.band_clipped {
                    status.push_str(" · paint band capped");
                }
                if display.limited {
                    status.push_str(" · layout capped");
                }
                status.push_str(&format!(
                    " · {} paint commands · {} images",
                    display.commands.len(),
                    page.document.image_count
                ));
            }
        }
        if self.page.is_none() {
            ui.set_find_count(0);
        }
        ui.set_status(status.into());
    }
}
// Retain only visible commands plus overscan inside the Slint model. Preserve
// original box/text ordering, and release the previous model on every reflow.
fn project(
    display: &layout::Layout,
    top: f32,
    height: f32,
    needle: &str,
    zoom: f32,
    images: &mut HashMap<usize, Image>,
) -> (Vec<PaintItem>, bool) {
    let mut items = Vec::new();
    for command in &display.commands {
        let rect = command.rect();
        let r = layout::Rect {
            x: rect.x * zoom,
            y: rect.y * zoom,
            w: rect.w * zoom,
            h: rect.h * zoom,
        };
        if r.y + r.h < top - 256. || r.y > top + height + 256. {
            continue;
        }
        if items.len() == 4096 {
            return (items, true);
        }
        let mut item = PaintItem {
            left: r.x,
            top: r.y,
            item_width: r.w,
            item_height: r.h,
            fill: Color::from_argb_u8(0, 0, 0, 0),
            ..Default::default()
        };
        match command {
            Draw::Box {
                background, border, ..
            } => {
                if background.is_none() && border.is_none() {
                    continue;
                }
                if let Some(c) = background {
                    item.fill = color(*c);
                }
                if let Some(c) = border {
                    item.stroke = color(*c);
                    item.bordered = true;
                }
            }
            Draw::Text {
                text, style, link, ..
            } => {
                item.text = text.as_str().into();
                item.ink = color(style.color);
                item.font_size = style.size * zoom;
                item.bold = style.bold;
                item.underline = style.underline;
                item.link = link.as_deref().unwrap_or("").into();
                if !needle.is_empty() && text.to_lowercase().contains(needle) {
                    item.fill = color([255, 228, 125]);
                }
            }
            Draw::Image {
                raster, alt, link, ..
            } => {
                let key = std::sync::Arc::as_ptr(raster) as usize;
                item.raster = images
                    .entry(key)
                    .or_insert_with(|| {
                        let pixels = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                            &raster.rgba,
                            raster.width,
                            raster.height,
                        );
                        Image::from_rgba8(pixels)
                    })
                    .clone();
                item.has_raster = true;
                item.alt = alt.as_str().into();
                item.link = link.as_deref().unwrap_or("").into();
            }
        }
        items.push(item);
    }
    (items, false)
}
pub fn run() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let browser = Rc::new(RefCell::new(Browser::new(true)));
    browser.borrow().sync_tabs(&ui);
    // Keep only weak window handles in callbacks to avoid component cycles.
    macro_rules! bind {
        ($method:ident, |$b:ident, $u:ident $(,$arg:ident)*| $body:block) => {{
            let state = browser.clone();
            let weak = ui.as_weak();
            ui.$method(move |$($arg),*| {
                if let Some($u) = weak.upgrade() {
                    let mut $b = state.borrow_mut();
                    $body
                    $b.refresh(&$u);
                }
            });
        }}
    }
    bind!(on_reader_action, |b,u,action,key| {
        b.reader_action(&u,action.as_str(),key.as_str());
    });
    bind!(on_office_action, |b, u, action, index| {
        b.office_action(&u, action.as_str(), index);
    });
    bind!(on_desk_action, |b, u, action, key| {
        b.desktop_action(&u, action.as_str(), key.as_str());
    });
    let weak = ui.as_weak();
    ui.window().on_close_requested(move || {
        if let Some(ui) = weak.upgrade() {
            if ui.get_reader_busy() {
                ui.set_read_message("Please wait for the reading list operation to finish.".into());
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            if ui.get_desk_open() && (ui.get_desk_dirty() || ui.get_desk_busy()) {
                ui.set_desk_message("Finish saving or discard edits before closing.".into());
                return slint::CloseRequestResponse::KeepWindowShown;
            }
        }
        slint::CloseRequestResponse::HideWindow
    });
    bind!(on_navigate, |b, u, s| {
        b.submit(s.as_str(), &u);
    });
    bind!(on_new_tab, |b, u| {
        b.new_tab(&u);
    });
    bind!(on_select_tab, |b, u, i| {
        b.tab(i as usize, &u);
    });
    bind!(on_close_tab, |b, u, i| {
        b.close_tab(i as usize, &u);
    });
    bind!(on_close_active, |b, u| {
        let i = b.active;
        b.close_tab(i, &u);
    });
    bind!(on_back, |b, u| {
        b.back(&u, false);
    });
    bind!(on_forward, |b, u| {
        b.back(&u, true);
    });
    bind!(on_dismiss_suggestions, |b, u| {
        b.suggest_dismissed = true;
        u.set_suggestions(ModelRc::default());
    });
    bind!(on_stop, |b, u| {
        b.stop(&u);
    });
    bind!(on_zoom, |b, u, d| {
        b.change_zoom(d, &u);
    });
    bind!(on_find_jump, |b, u, d| {
        b.jump_find(d, &u);
    });
    bind!(on_reload, |b, u| {
        b.reload(&u);
    });
    bind!(on_home, |b, u| {
        b.navigate(HOME.into(), true, &u);
    });
    bind!(on_quick_link, |b, u, s| {
        b.quick(s.as_str(), &u);
    });
    bind!(on_form_select, |b, u, i| {
        if b.page
            .as_ref()
            .is_some_and(|p| (i as usize) < p.document.forms.len())
        {
            b.form_index = i as usize;
            b.sync_forms(&u);
        }
    });
    bind!(on_form_edit, |b, u, i, s| {
        if let Some(f) = b.field(i).filter(|f| f.options.is_empty()) {
            f.value = s.chars().take(512).collect();
        }
    });
    bind!(on_form_option, |b, u, i, k| {
        if let Some(f) = b.field(i) {
            if let Some((v, _)) = f.options.get(k as usize) {
                f.value = v.clone();
            }
        }
    });
    bind!(on_form_submit, |b, u| {
        if let Some(url) = b
            .page
            .as_ref()
            .and_then(|p| p.document.forms.get(b.form_index))
            .and_then(|f| f.target())
        {
            b.navigate(url, true, &u);
        }
    });
    bind!(on_run_console, |b, u, s| {
        b.run_js(s.to_string(), &u);
    });
    bind!(on_clear_console, |b, u| {
        b.console_log.clear();
        b.inspector_dirty = true;
    });
    let timer = slint::Timer::default();
    let weak = ui.as_weak();
    let state = browser.clone();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(80),
        move || {
            if let Some(ui) = weak.upgrade() {
                let mut b = state.borrow_mut();
                b.poll(&ui);
                b.refresh(&ui);
            }
        },
    );
    browser.borrow_mut().refresh(&ui);
    ui.invoke_focus_address();
    ui.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn software_window_renders_home_and_document() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
            Platform, WindowAdapter,
        };
        use slint::Rgb8Pixel;
        struct Headless(Rc<MinimalSoftwareWindow>);
        impl Platform for Headless {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
        }
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Headless(window.clone())))
            .expect("headless platform");
        let ui = AppWindow::new().unwrap();
        window.set_size(slint::PhysicalSize::new(1000, 720));
        let mut browser = Browser::new(false);
        browser.sync_tabs(&ui);
        browser.refresh(&ui);
        ui.show().unwrap();
        window.set_size(slint::PhysicalSize::new(1000, 720));
        browser.refresh(&ui);
        let mut pixels = vec![Rgb8Pixel::default(); 1000 * 720];
        window.request_redraw();
        assert!(window.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, 1000);
        }));
        assert!(pixels.iter().any(|p| *p != pixels[0]));
        let home_pixel = pixels[1000 * 350 + 10];
        browser.navigate(DEMO.into(), true, &ui);
        browser.refresh(&ui);
        assert!(slint::Model::row_count(&ui.get_paint_items()) > 8);
        assert!(slint::Model::iter(&ui.get_paint_items()).any(|item| item.has_raster));
        assert_eq!(browser.images.len(), 1);
        browser.change_zoom(2, &ui);
        browser.refresh(&ui);
        assert_eq!(ui.get_zoom_percent(), 120);
        ui.set_needle("native".into());
        browser.refresh(&ui);
        assert!(ui.get_find_count() > 0);
        browser.jump_find(1, &ui);
        assert!(browser.find_index.is_some());
        browser.change_zoom(0, &ui);
        browser.refresh(&ui);
        window.request_redraw();
        assert!(window.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, 1000);
        }));
        assert_ne!(home_pixel, pixels[1000 * 350 + 10]);
        ui.set_desk_open(true);
        browser.desktop_action(&ui, "clip", "");
        assert!(ui.get_desk_message().contains("HTTP"));
        browser.page.as_mut().unwrap().url = "https://example.org/article?private=yes".into();
        browser.desktop_action(&ui, "clip", "");
        assert!(ui.get_desk_dirty());
        assert!(ui.get_desk_body().starts_with("https://example.org/article\n"));
        assert!(!ui.get_desk_body().contains("private=yes"));
        browser.desktop_action(&ui, "hide", "");
        assert!(ui.get_desk_open());
        assert!(ui.get_desk_message().contains("discard"));
        window.request_redraw();
        assert!(window.draw_if_needed(|renderer| { renderer.render(&mut pixels, 1000); }));
        browser.desktop_action(&ui, "discard", "");
        assert!(!ui.get_desk_dirty());
        // Exercise the native controls and paint models without opening a personal database.
        let paint = |name: &str, pixels: &mut [Rgb8Pixel]| {
            window.request_redraw();
            assert!(window.draw_if_needed(|renderer| { renderer.render(pixels, 1000); }));
            if let Some(dir) = std::env::var_os("ANTARIKSA_PREVIEW_DIR") {
                let path = std::path::PathBuf::from(dir);
                std::fs::create_dir_all(&path).unwrap();
                let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r,p.g,p.b]).collect();
                image::save_buffer(path.join(format!("{name}.png")), &bytes, 1000, 720,
                    image::ColorType::Rgb8).unwrap();
            }
        };
        ui.set_desk_section("sheet".into());
        browser.desk.fill(&ui, &serde_json::json!({
            "title":"Workshop budget", "id":"sample-sheet", "revision":1,
            "content":{"kind":"spreadsheet","cells":[
                ["Item","Count","Rate","Cost"],["Boards","3","12","=B2*C2"],
                ["Cables","4","2","=B3*C3"],["Total","","","=SUM(D2:D3)"]
            ]}
        }));
        assert!(!ui.get_desk_dirty());
        assert_eq!(slint::Model::row_count(&ui.get_grid_cells()), 45);
        browser.office_action(&ui,"select",99);
        assert_eq!(ui.get_cell_name().as_str(), "D4");
        assert_eq!(ui.get_cell_input().as_str(), "=SUM(D2:D3)");
        browser.desk.test_values(&ui,serde_json::json!({"values":[
            ["Item","Count","Rate","Cost"],["Boards","3","12","36"],
            ["Cables","4","2","8"],["Total","","","44"]
        ]}));
        assert!(slint::Model::iter(&ui.get_grid_cells()).any(|c| c.selected && c.label.as_str() == "44"));
        ui.set_desk_rows(model(vec![DeskRow {
            key: "sample-sheet".into(), heading: "Workshop budget".into(), done: false,
        }]));
        paint("sheet", &mut pixels);
        ui.set_cell_input("=D2-D3".into());
        assert!(ui.get_desk_dirty());
        browser.office_action(&ui, "select", 4095);
        assert_eq!(ui.get_cell_name().as_str(), "AF128");
        assert!(!ui.get_showing_values());
        ui.set_cell_input("x".repeat(257).into());
        browser.office_action(&ui, "select", 0);
        assert_eq!(ui.get_cell_name().as_str(), "AF128");
        ui.set_cell_input("final".into());
        browser.office_action(&ui, "select", 99);
        assert_eq!(ui.get_cell_input().as_str(), "=D2-D3");
        browser.desktop_action(&ui, "discard", "");
        assert!(!ui.get_desk_dirty());
        assert_eq!(ui.get_cell_input().as_str(), "=SUM(D2:D3)");

        ui.set_desk_section("deck".into());
        browser.desk.fill(&ui, &serde_json::json!({
            "title":"Field guide", "id":"sample-deck", "revision":2,
            "content":{"kind":"presentation","slides":[
                {"title":"Independent search","bullets":["Fetch public pages","Index the text","Rank matching results"]},
                {"title":"Offline workspace","bullets":["Notes and tasks"]}
            ]}
        }));
        assert!(!ui.get_desk_dirty());
        ui.set_desk_rows(model(vec![DeskRow {
            key: "sample-deck".into(), heading: "Field guide".into(), done: false,
        }]));
        paint("slides", &mut pixels);
        browser.office_action(&ui,"present",0);
        assert!(ui.get_presenting());
        paint("present", &mut pixels);
        // The slide accent belongs at the left edge, never through the content.
        assert_ne!(pixels[400 * 1000 + 30], pixels[400 * 1000 + 60]);
        assert_eq!(pixels[400 * 1000 + 500], pixels[400 * 1000 + 600]);
        browser.office_action(&ui,"following",0);
        assert_eq!(ui.get_slide_heading().as_str(),"Offline workspace");
        browser.office_action(&ui,"finish",0);
        browser.office_action(&ui,"duplicate",0);
        assert_eq!(ui.get_slide_count(),3);
        ui.set_slide_heading("Reading list".into());
        ui.set_slide_body("Collect\nRead".into());
        browser.office_action(&ui,"earlier",0);
        assert_eq!(ui.get_slide_number(),2);
        assert_eq!(ui.get_slide_heading().as_str(),"Reading list");
        browser.office_action(&ui,"remove",0);
        assert_eq!(ui.get_slide_count(),2);
        assert!(!ui.get_desk_dirty());
        browser.office_action(&ui,"add",0);
        browser.desktop_action(&ui,"save","");
        assert!(ui.get_desk_message().contains("slide 3"));
        browser.desktop_action(&ui,"discard","");
        assert_eq!(ui.get_slide_count(),2);
        assert!(!ui.get_desk_dirty());
        browser.desktop_action(&ui, "hide", "");
        assert!(!ui.get_desk_open());
        ui.set_reader_open(true);
        let example = serde_json::json!({"id":2, "revision":1, "starred":true});
        let copy = antariksa::reading::Article {
            source: "https://field.example.org/sky".into(),
            title: "Finding your way around the night sky".into(),
            body: "Give your eyes a few minutes to adjust. From a dark corner of the garden, look for the brightest stars first. A familiar pattern makes a useful starting point.\n\nThe three stars in Orion’s belt form a short, almost straight line. Follow that line in one direction to find Sirius. In the other direction, it points toward the bright orange star Aldebaran.\n\nSketch the pattern you see, then return an hour later. The stars will have moved across the sky together.".into(),
            clipped: false,
        };
        browser.reader.display(&ui, Some(copy), &example);
        browser.reader.results(&ui, &serde_json::json!({"items":[
            {"id":3,"title":"Inside a seed library","host":"garden.example.org","snippet":"A paper envelope is enough to keep a small batch of seeds together."},
            {"id":2,"title":"Finding your way around the night sky","host":"field.example.org","snippet":"Give your eyes a few minutes to adjust. From a dark corner of the garden…","starred":true},
            {"id":1,"title":"Mapping the river on foot","host":"walks.example.org","snippet":"The first bend in the river comes just beyond the old stone bridge.","finished":true}
        ]}));
        assert_eq!(slint::Model::row_count(&ui.get_read_results()), 3);
        assert!(ui.get_read_starred());
        paint("reader", &mut pixels);
        browser.reader_action(&ui, "remove", "");
        assert!(ui.get_read_confirm());
        browser.reader_action(&ui, "cancel", "");
        assert!(!ui.get_read_confirm());
        let long = antariksa::reading::Article {
            source: "https://docs.example.org/".into(), title: "Unicode test".into(),
            body: "வணக்கம் ".repeat(600), clipped: true,
        };
        browser.reader.display(&ui, Some(long), &serde_json::Value::Null);
        assert!(ui.get_read_pages() > 1 && ui.get_read_clipped());
        browser.reader_action(&ui, "next", "");
        assert_eq!(ui.get_read_page(),2);
        ui.set_read_focus(true);
        window.request_redraw();
        assert!(window.draw_if_needed(|renderer| { renderer.render(&mut pixels, 1000); }));
        browser.reader_action(&ui, "hide", "");
        assert!(!ui.get_reader_open() && ui.get_read_body().is_empty());
        assert_eq!(slint::Model::row_count(&ui.get_read_results()), 0);
        window.request_redraw();
        window.draw_if_needed(|renderer| { renderer.render(&mut pixels, 1000); });
        // Optional local screenshot, not written by CI.
        if let Some(path) = std::env::var_os("ANTARIKSA_SMOKE_PPM") {
            let mut out = std::fs::File::create(path).unwrap();
            use std::io::Write;
            write!(out, "P6\n1000 720\n255\n").unwrap();
            for p in pixels {
                out.write_all(&[p.r, p.g, p.b]).unwrap();
            }
        }
        ui.hide().unwrap();
    }
    #[test]
    fn paint_projection_is_bounded_and_overscanned() {
        let page = network::demo();
        let display = layout::build(&page.document, 640., |s, size| {
            s.chars().count() as f32 * size * 0.6
        });
        let (items, limited) = project(&display, 0., 300., "", 1., &mut HashMap::new());
        assert!(!items.is_empty() && !limited);
        assert!(items.iter().all(|i| i.top <= 556.));
        assert!(project(
            &display,
            display.height + 1000.,
            300.,
            "",
            1.,
            &mut HashMap::new()
        )
        .0
        .is_empty());
    }
}
