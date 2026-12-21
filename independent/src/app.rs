//! Native Rust desktop chrome. egui paints widgets and our document display list.
use antariksa::{
    document::{Element, Node},
    layout::{self, Command as Draw},
    navigation,
    network::{self, Page},
};
use eframe::egui::{self, Color32, FontId, Frame, Key, Margin, RichText, Vec2};
use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::Duration,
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
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
        .ok_or("Data directory unavailable")?;
    let data = base.join("AntariksaRust");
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
#[derive(PartialEq, Eq, Clone, Copy)]
enum Tools {
    Closed,
    Dom,
    Source,
    Network,
    Console,
}
pub struct Browser {
    tabs: Vec<Tab>,
    active: usize,
    address: String,
    page: Option<Page>,
    layout: Option<(f32, layout::Layout)>,
    pending: Option<Receiver<(u64, Result<Page, String>)>>,
    queued: Option<(u64, String)>,
    generation: u64,
    loading: bool,
    error: Option<String>,
    search: Option<Search>,
    startup: Option<Receiver<Option<String>>>,
    root: Option<String>,
    search_status: String,
    dark: bool,
    tools: Tools,
    find: bool,
    needle: String,
    console_input: String,
    console_log: Vec<String>,
    js: Option<Receiver<Result<String, String>>>,
    focus_address: bool,
    reset_scroll: bool,
}
impl Browser {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut style = (*cc.egui_ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(8., 8.);
        cc.egui_ctx.set_style(style);
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let (search, startup, search_status) = match search_start() {
            Ok((s, r)) => (Some(s), Some(r), "Starting Akṣaya…".into()),
            Err(e) => (None, None, e),
        };
        Self {
            tabs: vec![Tab::new()],
            active: 0,
            address: String::new(),
            page: None,
            layout: None,
            pending: None,
            queued: None,
            generation: 0,
            loading: false,
            error: None,
            search,
            startup,
            root: None,
            search_status,
            dark: true,
            tools: Tools::Closed,
            find: false,
            needle: String::new(),
            console_input: String::new(),
            console_log: vec![],
            js: None,
            focus_address: true,
            reset_scroll: false,
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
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
                if gen == self.generation {
                    self.loading = false;
                    match result {
                        Ok(page) => {
                            self.tabs[self.active].title = page.document.title.clone();
                            self.address = page.url.clone();
                            self.page = Some(page);
                            self.layout = None;
                            self.reset_scroll = true;
                        }
                        Err(e) => {
                            self.error = Some(e);
                            self.tabs[self.active].title = "Load failed".into();
                        }
                    }
                }
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.pending = None;
                if self.queued.is_none() {
                    self.loading = false;
                    self.error = Some("Document worker terminated.".into());
                }
            }
            _ => {}
        }
        if self.pending.is_none() {
            if let Some((gen, url)) = self.queued.take() {
                self.launch(gen, url, ctx.clone());
            }
        }
        if let Some(rx) = &self.js {
            match rx.try_recv() {
                Ok(result) => {
                    self.console_log
                        .push(result.unwrap_or_else(|e| format!("Error: {e}")));
                    self.js = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.console_log.push("Console worker terminated.".into());
                    self.js = None;
                }
                _ => {}
            }
        }
        if self.console_log.len() > 32 {
            self.console_log.drain(..self.console_log.len() - 32);
        }
        if self.pending.is_some() || self.startup.is_some() || self.js.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
    fn launch(&mut self, gen: u64, url: String, ctx: egui::Context) {
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let result = network::fetch(&url);
            let _ = tx.send((gen, result));
            ctx.request_repaint();
        });
    }
    fn navigate(&mut self, url: String, record: bool, ctx: &egui::Context) {
        self.generation = self.generation.wrapping_add(1);
        self.queued = None;
        self.page = None;
        self.layout = None;
        self.error = None;
        self.reset_scroll = true;
        if record {
            self.tabs[self.active].record(url.clone());
        }
        self.address = if url == HOME {
            String::new()
        } else {
            url.clone()
        };
        if url == HOME {
            self.tabs[self.active].title = "New tab".into();
            self.loading = false;
            self.focus_address = true;
            return;
        }
        if url == DEMO {
            self.page = Some(network::demo());
            self.tabs[self.active].title = "Engine lab".into();
            self.loading = false;
            return;
        }
        self.loading = true;
        self.tabs[self.active].title = "Loading…".into();
        if self.pending.is_some() {
            self.queued = Some((self.generation, url));
        } else {
            self.launch(self.generation, url, ctx.clone());
        }
    }
    fn submit(&mut self, ctx: &egui::Context) {
        match navigation::address(&self.address, self.root.as_deref()) {
            Ok(url) => self.navigate(url, true, ctx),
            Err(e) => self.error = Some(e),
        }
    }
    fn tab(&mut self, i: usize, ctx: &egui::Context) {
        if i < self.tabs.len() && i != self.active {
            self.active = i;
            self.reload(ctx);
        }
    }
    fn new_tab(&mut self, ctx: &egui::Context) {
        if self.tabs.len() < MAX_TABS {
            self.tabs.push(Tab::new());
            self.active = self.tabs.len() - 1;
            self.navigate(HOME.into(), false, ctx);
        }
    }
    fn close_tab(&mut self, ctx: &egui::Context) {
        self.tabs.remove(self.active);
        if self.tabs.is_empty() {
            self.tabs.push(Tab::new());
        }
        self.active = self.active.min(self.tabs.len() - 1);
        self.reload(ctx);
    }
    fn reload(&mut self, ctx: &egui::Context) {
        let u = self.tabs[self.active].url().to_owned();
        self.navigate(u, false, ctx);
    }
    fn back(&mut self, ctx: &egui::Context, forward: bool) {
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
        self.reload(ctx);
    }
    fn key(ctx: &egui::Context, key: Key) -> bool {
        ctx.input(|i| i.modifiers.ctrl && i.key_pressed(key))
    }
    fn run_js(&mut self, ctx: &egui::Context) {
        if self.js.is_some() || self.console_input.trim().is_empty() {
            return;
        }
        let s = std::mem::take(&mut self.console_input);
        if s.len() > 4096 {
            self.console_log.push("Expression exceeds 4 KiB.".into());
            return;
        }
        self.console_log.push(format!("> {s}"));
        #[cfg(feature = "javascript")]
        {
            let (tx, rx) = mpsc::channel();
            let ctx = ctx.clone();
            self.js = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(antariksa::script::isolated(&s));
                ctx.request_repaint();
            });
        }
        #[cfg(not(feature = "javascript"))]
        self.console_log
            .push("JavaScript feature not built.".into());
    }
}
fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
fn to_rect(origin: egui::Pos2, r: layout::Rect) -> egui::Rect {
    egui::Rect::from_min_size(origin + egui::vec2(r.x, r.y), egui::vec2(r.w, r.h))
}
fn dom_tree(ui: &mut egui::Ui, e: &Element, depth: usize, remaining: &mut usize) {
    if *remaining == 0 || depth > 12 {
        return;
    }
    *remaining -= 1;
    ui.horizontal(|ui| {
        ui.add_space(depth as f32 * 9.);
        ui.monospace(format!(
            "<{}{}>",
            e.tag,
            e.id.as_ref().map(|id| format!("#{id}")).unwrap_or_default()
        ));
    });
    for child in &e.children {
        if let Node::Element(e) = child {
            dom_tree(ui, e, depth + 1, remaining)
        }
    }
}
impl eframe::App for Browser {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll(ctx);
        if Self::key(ctx, Key::T) {
            self.new_tab(ctx)
        }
        if Self::key(ctx, Key::W) {
            self.close_tab(ctx)
        }
        if Self::key(ctx, Key::R) {
            self.reload(ctx)
        }
        if Self::key(ctx, Key::L) {
            self.focus_address = true
        }
        if Self::key(ctx, Key::F) {
            self.find = !self.find
        }
        if ctx.input(|i| i.key_pressed(Key::F12)) {
            self.tools = if self.tools == Tools::Closed {
                Tools::Dom
            } else {
                Tools::Closed
            }
        }
        let chrome = if self.dark {
            Color32::from_rgb(24, 32, 36)
        } else {
            Color32::from_rgb(232, 239, 236)
        };
        egui::TopBottomPanel::top("tabs")
            .frame(Frame::default().fill(chrome).inner_margin(Margin::same(8)))
            .show(ctx, |ui| {
                let mut selection = None;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("A")
                            .strong()
                            .size(21.)
                            .color(Color32::from_rgb(78, 187, 150)),
                    );
                    egui::ScrollArea::horizontal()
                        .id_salt("tab_strip")
                        .max_width((ui.available_width() - 65.).max(80.))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (i, t) in self.tabs.iter().enumerate() {
                                    let title: String = t.title.chars().take(24).collect();
                                    if ui.selectable_label(i == self.active, title).clicked() {
                                        selection = Some(i)
                                    }
                                }
                            });
                        });
                    if ui
                        .small_button("+")
                        .on_hover_text("New tab · Ctrl+T")
                        .clicked()
                    {
                        self.new_tab(ctx)
                    }
                    if ui
                        .small_button("×")
                        .on_hover_text("Close tab · Ctrl+W")
                        .clicked()
                    {
                        self.close_tab(ctx)
                    }
                });
                if let Some(i) = selection {
                    self.tab(i, ctx);
                }
            });
        egui::TopBottomPanel::top("navigation")
            .frame(Frame::default().fill(chrome).inner_margin(Margin::same(8)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(self.tabs[self.active].pos > 0, egui::Button::new("‹ Back"))
                        .clicked()
                    {
                        self.back(ctx, false)
                    }
                    if ui
                        .add_enabled(
                            self.tabs[self.active].pos + 1 < self.tabs[self.active].history.len(),
                            egui::Button::new("›"),
                        )
                        .on_hover_text("Forward")
                        .clicked()
                    {
                        self.back(ctx, true)
                    }
                    if ui.button("↻").on_hover_text("Reload").clicked() {
                        self.reload(ctx)
                    }
                    if ui.button("Home").clicked() {
                        self.navigate(HOME.into(), true, ctx)
                    }
                    let response = ui.add_sized(
                        [(ui.available_width() - 183.).max(90.), 32.],
                        egui::TextEdit::singleline(&mut self.address)
                            .hint_text("Search Akṣaya or enter an HTTPS address")
                            .char_limit(4096),
                    );
                    if self.focus_address {
                        response.request_focus();
                        self.focus_address = false;
                    }
                    if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        self.submit(ctx)
                    }
                    if ui.button("Go").clicked() {
                        self.submit(ctx)
                    }
                    if ui.button("Find").clicked() {
                        self.find = !self.find
                    }
                    if ui
                        .button("Dev")
                        .on_hover_text("Developer tools · F12")
                        .clicked()
                    {
                        self.tools = if self.tools == Tools::Closed {
                            Tools::Dom
                        } else {
                            Tools::Closed
                        }
                    }
                    if ui
                        .button(if self.dark { "Light" } else { "Dark" })
                        .clicked()
                    {
                        self.dark = !self.dark;
                        ctx.set_visuals(if self.dark {
                            egui::Visuals::dark()
                        } else {
                            egui::Visuals::light()
                        });
                    }
                });
                if self.find {
                    ui.horizontal(|ui| {
                        ui.label("Highlight words");
                        ui.text_edit_singleline(&mut self.needle);
                        if ui.button("Clear").clicked() {
                            self.needle.clear();
                        }
                        if ui.button("Close").clicked() {
                            self.find = false;
                            self.needle.clear();
                        }
                    });
                }
            });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&self.search_status).size(12.));
                ui.separator();
                ui.label(
                    RichText::new(if self.loading {
                        "Loading document…".into()
                    } else {
                        self.page
                            .as_ref()
                            .map(|p| {
                                format!(
                                    "{} · {} KiB · {} nodes · {} CSS rules",
                                    p.status,
                                    p.bytes / 1024,
                                    p.document.node_count,
                                    p.document.rule_count
                                )
                            })
                            .unwrap_or_else(|| "Independent Rust engine".into())
                    })
                    .size(12.),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("0.5.0 preview").size(12.));
                });
            });
        });
        if self.tools != Tools::Closed {
            egui::SidePanel::right("developer").default_width(330.).min_width(240.).show(ctx,|ui|{
            ui.horizontal(|ui|{ui.heading("Developer tools");if ui.button("×").clicked(){self.tools=Tools::Closed;}});
            ui.horizontal_wrapped(|ui|{for (t,name) in [(Tools::Dom,"DOM"),(Tools::Source,"Source"),(Tools::Network,"Network"),(Tools::Console,"Console")]{ui.selectable_value(&mut self.tools,t,name);}});
            ui.separator();
            match self.tools{
                Tools::Dom=>{if let Some(p)=&self.page{ui.label(format!("{} nodes projected",p.document.node_count));egui::ScrollArea::vertical().show(ui,|ui|{let mut limit=512;dom_tree(ui,&p.document.root,0,&mut limit);});}else{ui.label("No document.");}}
                Tools::Source=>{if let Some(p)=&self.page{ui.label("First 16 KiB of received/normalized source");let source=&p.document.source;let mut end=source.len().min(16384);while !source.is_char_boundary(end){end-=1}egui::ScrollArea::both().show(ui,|ui|{ui.monospace(&source[..end]);});}}
                Tools::Network=>{if let Some(p)=&self.page{ui.label(&p.url);ui.label(&p.status);ui.label(format!("Document bytes: {}\nSame-origin CSS sheets: {}\nScripts not executed: {}",p.bytes,p.stylesheet_count,p.document.scripts));if p.document.truncated{ui.colored_label(Color32::YELLOW,"Document projection was capped.");}}ui.separator();ui.label("No cookies, WebView or automatic cross-origin redirects.");}
                Tools::Console=>{ui.label("JavaScript sandbox preview");ui.small("Explicit evaluation only. Fresh Boa runtime in a child process; no DOM, fetch or filesystem bindings. Not an OS sandbox.");
                    egui::ScrollArea::vertical().max_height((ui.available_height()-90.).max(50.)).stick_to_bottom(true).show(ui,|ui|{for line in &self.console_log{ui.monospace(line);}});
                    let edit=ui.add(egui::TextEdit::singleline(&mut self.console_input).hint_text("6 * 7").char_limit(4096));
                    if ui.add_enabled(self.js.is_none(),egui::Button::new("Run JavaScript")).clicked()||edit.lost_focus()&&ui.input(|i|i.key_pressed(Key::Enter)){self.run_js(ctx);}
                    if ui.button("Clear log").clicked(){self.console_log.clear();}
                }
                Tools::Closed=>{}
            }
        });
        }
        let mut follow = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(error) = &self.error {
                ui.colored_label(Color32::from_rgb(230, 135, 105), error);
            }
            if self.loading {
                ui.spinner();
                ui.label("Fetching the document directly over HTTP(S)…");
                return;
            }
            if self.page.is_none() {
                if self.tabs[self.active].url() == HOME {
                    ui.add_space(65.);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Antarikṣa").size(46.).strong().color(
                            if self.dark {
                                Color32::from_rgb(119, 211, 178)
                            } else {
                                Color32::from_rgb(20, 100, 82)
                            },
                        ));
                        ui.label("An independent browser, built in Rust.");
                        ui.add_space(22.);
                        let response = ui.add_sized(
                            [ui.available_width().min(560.), 42.],
                            egui::TextEdit::singleline(&mut self.address)
                                .hint_text("Search the Akṣaya index")
                                .char_limit(4096)
                                .id_salt("home_search"),
                        );
                        if ui.button("Search").clicked()
                            || response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            self.submit(ctx);
                        }
                        ui.add_space(22.);
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Engine lab").clicked() {
                                follow = Some(DEMO.into());
                            }
                            if let Some(root) = &self.root {
                                if ui.button("Akṣaya index").clicked() {
                                    follow = Some(format!("{root}/index"));
                                }
                                if ui.button("Places").clicked() {
                                    follow = Some(format!("{root}/places"));
                                }
                                if ui.button("Shopping").clicked() {
                                    follow = Some(format!("{root}/shopping"));
                                }
                            }
                            if ui.button("Example website").clicked() {
                                follow = Some("https://example.org/".into());
                            }
                        });
                    });
                } else if self.error.is_some() {
                    if ui.button("Retry").clicked() {
                        self.reload(ctx);
                    }
                }
                return;
            }
            let page = self.page.as_mut().unwrap();
            if !page.document.forms.is_empty() {
                egui::CollapsingHeader::new("Page forms · GET only")
                    .default_open(true)
                    .show(ui, |ui| {
                        for (i, form) in page.document.forms.iter_mut().enumerate() {
                            ui.push_id(i, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for field in form.fields.iter_mut().filter(|f| !f.hidden) {
                                        ui.label(&field.label);
                                        if field.options.is_empty() {
                                            ui.add(
                                                egui::TextEdit::singleline(&mut field.value)
                                                    .desired_width(130.)
                                                    .char_limit(512),
                                            );
                                        } else {
                                            egui::ComboBox::from_id_salt(&field.name)
                                                .selected_text(&field.value)
                                                .show_ui(ui, |ui| {
                                                    for (value, label) in &field.options {
                                                        ui.selectable_value(
                                                            &mut field.value,
                                                            value.clone(),
                                                            label,
                                                        );
                                                    }
                                                });
                                        }
                                    }
                                    if ui.button("Submit").clicked() {
                                        follow = form.target();
                                    }
                                });
                            });
                        }
                    });
            }
            let width = ui.available_width().max(200.);
            if self
                .layout
                .as_ref()
                .is_none_or(|(w, _)| (w - width).abs() > 1.)
            {
                let layout = layout::build(&page.document, width, |text, size| {
                    ui.fonts(|f| {
                        f.layout_no_wrap(
                            text.to_owned(),
                            FontId::proportional(size),
                            Color32::WHITE,
                        )
                        .size()
                        .x
                    })
                });
                self.layout = Some((width, layout));
            }
            let display = &self.layout.as_ref().unwrap().1;
            let needle = self.needle.to_lowercase();
            let mut scroll = egui::ScrollArea::vertical().id_salt("document");
            if self.reset_scroll {
                scroll = scroll.vertical_scroll_offset(0.);
                self.reset_scroll = false;
            }
            scroll.show(ui, |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(width, display.height), egui::Sense::hover());
                let painter = ui.painter().with_clip_rect(ui.clip_rect());
                painter.rect_filled(rect, 0., Color32::WHITE);
                for (i, cmd) in display.commands.iter().enumerate() {
                    match cmd {
                        Draw::Box {
                            rect: r,
                            background,
                            border,
                        } => {
                            let r = to_rect(rect.min, *r);
                            if !r.intersects(ui.clip_rect()) {
                                continue;
                            }
                            if let Some(c) = background {
                                painter.rect_filled(r, 0., rgb(*c));
                            }
                            if let Some(c) = border {
                                painter.rect_stroke(
                                    r,
                                    0.,
                                    egui::Stroke::new(1., rgb(*c)),
                                    egui::StrokeKind::Inside,
                                );
                            }
                        }
                        Draw::Text {
                            rect: r,
                            text,
                            style,
                            link,
                        } => {
                            let r = to_rect(rect.min, *r);
                            if !r.intersects(ui.clip_rect()) {
                                continue;
                            }
                            if !needle.is_empty() && text.to_lowercase().contains(&needle) {
                                painter.rect_filled(r, 2., Color32::from_rgb(255, 228, 125));
                            }
                            painter.text(
                                r.min,
                                egui::Align2::LEFT_TOP,
                                text,
                                FontId::proportional(style.size),
                                rgb(style.color),
                            );
                            if style.bold {
                                painter.text(
                                    r.min + egui::vec2(0.4, 0.),
                                    egui::Align2::LEFT_TOP,
                                    text,
                                    FontId::proportional(style.size),
                                    rgb(style.color),
                                );
                            }
                            if style.underline {
                                painter.line_segment(
                                    [
                                        egui::pos2(r.left(), r.top() + style.size + 2.),
                                        egui::pos2(r.right(), r.top() + style.size + 2.),
                                    ],
                                    egui::Stroke::new(1., rgb(style.color)),
                                );
                            }
                            if let Some(href) = link {
                                if ui
                                    .interact(r, ui.id().with(i), egui::Sense::click())
                                    .on_hover_text(href.as_ref())
                                    .clicked()
                                {
                                    follow = Some(href.to_string());
                                }
                            }
                        }
                    }
                }
                if display.limited {
                    ui.label("Layout limit reached.");
                }
            });
        });
        if let Some(url) = follow {
            self.navigate(url, true, ctx)
        }
    }
}
