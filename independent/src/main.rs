#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(feature = "desktop")]
mod app;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--js-worker") {
        #[cfg(feature = "javascript")]
        std::process::exit(antariksa::script::worker());
        #[cfg(not(feature = "javascript"))]
        std::process::exit(1);
    }
    if args.get(1).map(String::as_str) == Some("--self-test") {
        let page = antariksa::network::demo();
        let layout = antariksa::layout::build(&page.document, 640., |text, size| {
            text.chars().count() as f32 * size * 0.55
        });
        let valid=page.document.rule_count>=4&&layout.commands.iter().any(|c|matches!(c,antariksa::layout::Command::Text{link:Some(_),..}))&&
            !layout.commands.iter().any(|c|matches!(c,antariksa::layout::Command::Text{text,..} if text=="hidden"||text=="must"));
        #[cfg(feature = "javascript")]
        let valid = valid && antariksa::script::isolated("6*7").is_ok_and(|s| s == "42");
        std::process::exit(if valid { 0 } else { 1 });
    }
    if args.get(1).map(String::as_str) == Some("--test-url") {
        let okay = args
            .get(2)
            .and_then(|url| antariksa::network::fetch(url).ok())
            .is_some_and(|p| p.document.node_count > 2 && p.bytes > 0);
        std::process::exit(if okay { 0 } else { 1 });
    }
    #[cfg(feature = "desktop")]
    {
        let options = eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_inner_size([1180., 800.])
                .with_min_inner_size([780., 520.]),
            ..Default::default()
        };
        if let Err(e) = eframe::run_native(
            "Antarikṣa",
            options,
            Box::new(|cc| Ok(Box::new(app::Browser::new(cc)))),
        ) {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
    #[cfg(not(feature = "desktop"))]
    eprintln!("Build with the desktop feature to open the browser.");
}
