//! Bounded HTML5 tree projection and an intentionally limited CSS cascade.
use crate::navigation::resolve;
use scraper::{node::Node as HtmlNode, ElementRef, Html, Selector};
use std::sync::Arc;
use url::Url;

pub const MAX_BODY: usize = 512 * 1024;
pub const MAX_CSS: usize = 64 * 1024;
pub const MAX_NODES: usize = 4096;
pub const MAX_DEPTH: usize = 64;
pub const MAX_RULES: usize = 128;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    Block,
    Inline,
    Flex,
    None,
}
pub type Color = [u8; 3];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}
#[derive(Clone, Debug)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
#[derive(Clone, Debug)]
pub struct ImageRef {
    pub url: Option<Arc<str>>,
    pub alt: String,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub raster: Option<Arc<Raster>>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub display: Display,
    pub color: Color,
    pub background: Option<Color>,
    pub size: f32,
    pub bold: bool,
    pub underline: bool,
    pub margin: f32,
    pub padding: f32,
    pub width: Option<f32>,
    pub border: Option<Color>,
    pub percent_width: Option<f32>,
    pub align: Align,
    pub preserve_space: bool,
    pub line_height: f32,
    pub flex_column: bool,
    pub gap: f32,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            display: Display::Inline,
            color: [31, 38, 44],
            background: None,
            size: 16.,
            bold: false,
            underline: false,
            margin: 0.,
            padding: 0.,
            width: None,
            border: None,
            percent_width: None,
            align: Align::Left,
            preserve_space: false,
            line_height: 1.35,
            flex_column: false,
            gap: 0.,
        }
    }
}
#[derive(Clone, Debug)]
pub enum Node {
    Text(String),
    Break,
    Image(ImageRef),
    Element(Element),
}
#[derive(Clone, Debug)]
pub struct Element {
    pub tag: String,
    pub id: Option<String>,
    pub style: Style,
    pub href: Option<Arc<str>>,
    pub children: Vec<Node>,
}
#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub value: String,
    pub label: String,
    pub hidden: bool,
    pub options: Vec<(String, String)>,
}
#[derive(Clone, Debug)]
pub struct Form {
    pub action: String,
    pub fields: Vec<Field>,
}
impl Form {
    pub fn target(&self) -> Option<String> {
        let mut url = crate::navigation::http_url(&self.action)?;
        url.set_query(None);
        {
            let mut q = url.query_pairs_mut();
            for f in &self.fields {
                q.append_pair(&f.name, &f.value);
            }
        }
        (url.as_str().len() <= 4096).then(|| url.to_string())
    }
}
#[derive(Debug)]
pub struct Document {
    pub title: String,
    pub root: Element,
    pub node_count: usize,
    pub rule_count: usize,
    pub truncated: bool,
    pub forms: Vec<Form>,
    pub source: String,
    pub scripts: usize,
    pub image_count: usize,
    pub image_bytes: usize,
}
struct Rule {
    selector: Selector,
    specificity: u32,
    declarations: String,
}
fn color(s: &str) -> Option<Color> {
    let s = s.trim().to_ascii_lowercase();
    if let Some(hex) = s.strip_prefix('#') {
        let n = u32::from_str_radix(hex, 16).ok()?;
        return match hex.len() {
            3 => Some([
                ((n >> 8) & 15) as u8 * 17,
                ((n >> 4) & 15) as u8 * 17,
                (n & 15) as u8 * 17,
            ]),
            6 => Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]),
            _ => None,
        };
    }
    match s.as_str() {
        "black" => Some([0, 0, 0]),
        "white" => Some([255, 255, 255]),
        "red" => Some([230, 30, 30]),
        "blue" => Some([0, 0, 255]),
        "green" => Some([0, 128, 0]),
        "gray" | "grey" => Some([128, 128, 128]),
        "navy" => Some([0, 0, 128]),
        "teal" => Some([0, 128, 128]),
        _ => None,
    }
}
fn px(s: &str, max: f32) -> Option<f32> {
    let s = s.trim();
    if s == "0" {
        return Some(0.);
    }
    let n = s.strip_suffix("px")?.trim().parse::<f32>().ok()?;
    (n.is_finite() && n >= 0. && n <= max).then_some(n)
}
fn declarations(style: &mut Style, css: &str) {
    for decl in css.split(';').take(64) {
        let Some((key, val)) = decl.split_once(':') else {
            continue;
        };
        let v = val.trim();
        // Unsupported important declarations and complex values are ignored, rather than misinterpreted.
        if v.contains("!important") {
            continue;
        }
        match key.trim().to_ascii_lowercase().as_str() {
            "display" => match v {
                "none" => style.display = Display::None,
                "block" => style.display = Display::Block,
                "flex" => style.display = Display::Flex,
                "inline" | "inline-block" => style.display = Display::Inline,
                _ => {}
            },
            "color" => {
                if let Some(c) = color(v) {
                    style.color = c
                }
            }
            "background" | "background-color" => {
                if v == "transparent" {
                    style.background = None
                } else if let Some(c) = color(v) {
                    style.background = Some(c)
                }
            }
            "font-size" => {
                if let Some(n) = px(v, 72.).filter(|n| *n >= 8.) {
                    style.size = n
                }
            }
            "font-weight" => match v {
                "bold" | "600" | "700" | "800" | "900" => style.bold = true,
                "normal" | "400" => style.bold = false,
                _ => {}
            },
            "text-decoration" => match v {
                "underline" => style.underline = true,
                "none" => style.underline = false,
                _ => {}
            },
            "margin" => {
                if let Some(n) = px(v, 64.) {
                    style.margin = n
                }
            }
            "padding" => {
                if let Some(n) = px(v, 64.) {
                    style.padding = n
                }
            }
            "width" | "max-width" => {
                if v == "auto" {
                    style.width = None;
                    style.percent_width = None;
                } else if let Some(n) = px(v, 4096.).filter(|n| *n >= 20.) {
                    style.width = Some(n);
                    style.percent_width = None;
                } else if let Some(n) = v
                    .strip_suffix('%')
                    .and_then(|n| n.parse::<f32>().ok())
                    .filter(|n| n.is_finite() && *n > 0. && *n <= 100.)
                {
                    style.percent_width = Some(n / 100.);
                    style.width = None;
                }
            }
            "text-align" => match v {
                "left" | "start" => style.align = Align::Left,
                "center" => style.align = Align::Center,
                "right" | "end" => style.align = Align::Right,
                _ => {}
            },
            "white-space" => match v {
                "pre" | "pre-wrap" | "break-spaces" => style.preserve_space = true,
                "normal" => style.preserve_space = false,
                _ => {}
            },
            "line-height" => {
                if v == "normal" {
                    style.line_height = 1.35;
                } else if let Ok(n) = v.parse::<f32>() {
                    if n.is_finite() && (1.0..=3.0).contains(&n) {
                        style.line_height = n;
                    }
                } else if let Some(n) = px(v, 216.) {
                    style.line_height = (n / style.size).clamp(1., 3.);
                }
            }
            "flex-direction" => match v {
                "row" => style.flex_column = false,
                "column" => style.flex_column = true,
                _ => {}
            },
            "gap" | "column-gap" => {
                if let Some(n) = px(v, 48.) {
                    style.gap = n;
                }
            }
            "border-color" => {
                if let Some(c) = color(v) {
                    style.border = Some(c)
                }
            }
            "border" => {
                if let Some(c) = v.split_whitespace().last().and_then(color) {
                    style.border = Some(c)
                }
            }
            _ => {}
        }
    }
}
// Restrict selector syntax to type/class/id, descendant and child combinations.
// Specificity is exact for this subset; unsupported selectors are not broadened.
fn specificity(s: &str) -> Option<u32> {
    if s.len() > 160
        || !s.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(
                    c,
                    '#' | '.' | '_' | '-' | '*' | '>' | ' ' | '\t' | '\n' | '\r'
                )
        })
    {
        return None;
    }
    let mut rank = 0;
    for part in s
        .split(|c: char| c.is_whitespace() || c == '>')
        .filter(|s| !s.is_empty())
    {
        rank += part.bytes().filter(|&c| c == b'#').count() as u32 * 10000;
        rank += part.bytes().filter(|&c| c == b'.').count() as u32 * 100;
        if part.as_bytes()[0].is_ascii_alphabetic() {
            rank += 1;
        }
    }
    Some(rank)
}
fn rules(css: &str, out: &mut Vec<Rule>) {
    // Remove CSS comments, and reject nested/at-rules instead of treating them as ordinary rules.
    let mut clean = String::new();
    let mut rest = css;
    while let Some(i) = rest.find("/*") {
        clean.push_str(&rest[..i]);
        let Some(end) = rest[i + 2..].find("*/") else {
            rest = "";
            break;
        };
        rest = &rest[i + 2 + end + 2..];
    }
    clean.push_str(rest);
    let mut start = 0;
    let mut depth = 0usize;
    let mut open = 0;
    let mut nested = false;
    for (i, c) in clean.char_indices() {
        match c {
            '{' => {
                if depth == 0 {
                    open = i;
                    nested = false
                } else {
                    nested = true
                }
                depth += 1;
            }
            '}' => {
                if depth == 0 {
                    start = i + 1;
                    continue;
                }
                depth -= 1;
                if depth == 0 {
                    let head = clean[start..open].trim();
                    if !nested && !head.starts_with('@') {
                        for s in head.split(',').map(str::trim) {
                            if out.len() >= MAX_RULES {
                                return;
                            }
                            let Some(rank) = specificity(s) else { continue };
                            if let Ok(selector) = Selector::parse(s) {
                                out.push(Rule {
                                    selector,
                                    specificity: rank,
                                    declarations: clean[open + 1..i].to_owned(),
                                });
                            }
                        }
                    }
                    start = i + 1;
                }
            }
            _ => {}
        }
    }
}
fn default_style(tag: &str, parent: Style) -> Style {
    let mut s = Style {
        color: parent.color,
        size: parent.size,
        bold: parent.bold,
        underline: parent.underline,
        align: parent.align,
        preserve_space: parent.preserve_space,
        line_height: parent.line_height,
        ..Style::default()
    };
    if matches!(
        tag,
        "html"
            | "body"
            | "main"
            | "section"
            | "article"
            | "div"
            | "header"
            | "footer"
            | "nav"
            | "aside"
            | "p"
            | "blockquote"
            | "ul"
            | "ol"
            | "li"
            | "pre"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "hr"
            | "table"
            | "tr"
            | "td"
            | "th"
            | "form"
            | "figure"
            | "figcaption"
            | "dl"
            | "dt"
            | "dd"
    ) {
        s.display = Display::Block;
    }
    match tag {
        "h1" => {
            s.size = 32.;
            s.bold = true;
            s.margin = 10.
        }
        "h2" => {
            s.size = 26.;
            s.bold = true;
            s.margin = 8.
        }
        "h3" | "h4" | "h5" | "h6" => {
            s.size = 20.;
            s.bold = true;
            s.margin = 6.
        }
        "pre" => {
            s.margin = 6.;
            s.preserve_space = true;
        }
        "p" | "blockquote" | "ul" | "ol" => s.margin = 6.,
        "strong" | "b" | "th" => s.bold = true,
        "small" => s.size = (s.size - 2.).max(10.),
        "a" => {
            s.color = [22, 92, 163];
            s.underline = true;
        }
        "head" | "script" | "style" | "template" | "noscript" | "iframe" | "object" | "svg"
        | "video" | "audio" | "input" | "select" | "button" | "textarea" => {
            s.display = Display::None
        }
        _ => {}
    }
    s
}
struct Builder<'a> {
    rules: &'a [Rule],
    base: &'a Url,
    count: usize,
    truncated: bool,
}
impl Builder<'_> {
    fn element(&mut self, e: ElementRef, parent: Style, depth: usize) -> Option<Element> {
        if self.count >= MAX_NODES || depth > MAX_DEPTH {
            self.truncated = true;
            return None;
        }
        self.count += 1;
        let tag = e.value().name();
        let mut style = default_style(tag, parent);
        let mut matched: Vec<(u32, usize)> = self
            .rules
            .iter()
            .enumerate()
            .filter(|(_, r)| r.selector.matches(&e))
            .map(|(i, r)| (r.specificity, i))
            .collect();
        matched.sort_unstable();
        for (_, i) in matched {
            declarations(&mut style, &self.rules[i].declarations)
        }
        if let Some(css) = e.attr("style").filter(|x| x.len() <= 4096) {
            declarations(&mut style, css)
        }
        if style.display == Display::None
            || matches!(
                tag,
                "script"
                    | "style"
                    | "iframe"
                    | "object"
                    | "head"
                    | "template"
                    | "svg"
                    | "input"
                    | "select"
                    | "button"
                    | "textarea"
            )
            || e.attr("hidden").is_some()
        {
            return None;
        }
        let mut children = Vec::new();
        if tag == "img" {
            let dimension = |name| {
                e.attr(name)
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|n| n.is_finite() && *n >= 1. && *n <= 4096.)
            };
            children.push(Node::Image(ImageRef {
                url: e
                    .attr("src")
                    .and_then(|s| resolve(self.base, s))
                    .filter(|u| u.origin() == self.base.origin())
                    .map(|u| Arc::from(u.as_str())),
                alt: e
                    .attr("alt")
                    .unwrap_or("Image unavailable")
                    .chars()
                    .take(160)
                    .collect(),
                width: style.width.or_else(|| dimension("width")),
                height: dimension("height"),
                raster: None,
            }));
        }
        if tag == "li" {
            children.push(Node::Text("• ".into()))
        }
        if tag == "hr" {
            children.push(Node::Text("────────────".into()))
        }
        let href = e
            .attr("href")
            .and_then(|h| resolve(self.base, h))
            .map(|u| Arc::<str>::from(u.as_str()))
            .filter(|_| tag == "a");
        for child in e.children() {
            if self.count >= MAX_NODES {
                self.truncated = true;
                break;
            }
            match child.value() {
                HtmlNode::Text(t) => {
                    self.count += 1;
                    children.push(Node::Text(t.text.to_string()));
                }
                HtmlNode::Element(_) => {
                    if let Some(el) = ElementRef::wrap(child) {
                        if el.value().name() == "br" {
                            self.count += 1;
                            children.push(Node::Break)
                        } else if let Some(n) = self.element(el, style, depth + 1) {
                            children.push(Node::Element(n))
                        }
                    }
                }
                _ => {}
            }
        }
        Some(Element {
            tag: tag.into(),
            id: e.attr("id").map(|s| s.chars().take(128).collect()),
            style,
            href,
            children,
        })
    }
}
fn forms(html: &Html, base: &Url) -> Vec<Form> {
    let form_selector = Selector::parse("form").unwrap();
    let input_selector = Selector::parse("input, select").unwrap();
    let option_selector = Selector::parse("option").unwrap();
    html.select(&form_selector)
        .take(8)
        .filter_map(|f| {
            if !f
                .attr("method")
                .unwrap_or("get")
                .eq_ignore_ascii_case("get")
            {
                return None;
            }
            let action = resolve(base, f.attr("action").unwrap_or(base.as_str()))?;
            if action.origin() != base.origin() {
                return None;
            }
            let fields = f
                .select(&input_selector)
                .filter_map(|e| {
                    let name = e.attr("name")?.chars().take(128).collect::<String>();
                    if name.is_empty() || e.attr("disabled").is_some() {
                        return None;
                    }
                    let typ = e.attr("type").unwrap_or("text").to_ascii_lowercase();
                    if !matches!(
                        typ.as_str(),
                        "text" | "search" | "number" | "hidden" | "email" | "url"
                    ) {
                        return None;
                    }
                    let options: Vec<(String, String)> = if e.value().name() == "select" {
                        e.select(&option_selector)
                            .take(32)
                            .map(|o| {
                                let label = o
                                    .text()
                                    .collect::<String>()
                                    .chars()
                                    .take(128)
                                    .collect::<String>();
                                (
                                    o.attr("value")
                                        .unwrap_or(&label)
                                        .chars()
                                        .take(256)
                                        .collect(),
                                    label,
                                )
                            })
                            .collect()
                    } else {
                        vec![]
                    };
                    let value = if e.value().name() == "select" {
                        e.select(&option_selector)
                            .find(|o| o.attr("selected").is_some())
                            .map(|o| {
                                o.attr("value")
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| o.text().collect())
                            })
                            .or_else(|| options.first().map(|o| o.0.clone()))
                            .unwrap_or_default()
                    } else {
                        e.attr("value").unwrap_or("").to_owned()
                    };
                    Some(Field {
                        label: e
                            .attr("aria-label")
                            .unwrap_or(&name)
                            .chars()
                            .take(128)
                            .collect(),
                        name,
                        value: value.chars().take(512).collect(),
                        hidden: typ == "hidden",
                        options,
                    })
                })
                .take(16)
                .collect::<Vec<_>>();
            (!fields.is_empty()).then_some(Form {
                action: action.to_string(),
                fields,
            })
        })
        .collect()
}
pub fn stylesheet_urls(source: &str, base: &Url) -> Vec<Url> {
    let mut end = source.len().min(MAX_BODY);
    while !source.is_char_boundary(end) {
        end -= 1
    }
    let html = Html::parse_document(&source[..end]);
    html.select(&Selector::parse("link[rel=stylesheet][href]").unwrap())
        .filter_map(|e| resolve(base, e.attr("href")?))
        .filter(|u| u.origin() == base.origin())
        .take(2)
        .collect()
}
pub fn parse(source: String, base: &Url, external_css: &[String]) -> Document {
    let mut end = source.len().min(MAX_BODY);
    while !source.is_char_boundary(end) {
        end -= 1
    }
    let truncated = end < source.len();
    let mut source = source;
    source.truncate(end);
    let html = Html::parse_document(&source);
    let title = html
        .select(&Selector::parse("title").unwrap())
        .next()
        .map(|e| {
            e.text()
                .collect::<String>()
                .trim()
                .chars()
                .take(160)
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| base.host_str().unwrap_or("Document").into());
    let mut all_rules = Vec::new();
    for css in external_css.iter().take(2) {
        if css.len() <= MAX_CSS {
            rules(css, &mut all_rules)
        }
    }
    let mut css_left = MAX_CSS;
    for el in html.select(&Selector::parse("style").unwrap()).take(8) {
        let css = el.text().collect::<String>();
        if css.len() > css_left {
            break;
        }
        css_left -= css.len();
        rules(&css, &mut all_rules);
    }
    let mut builder = Builder {
        rules: &all_rules,
        base,
        count: 0,
        truncated,
    };
    let root = builder
        .element(html.root_element(), Style::default(), 0)
        .unwrap_or_else(|| Element {
            tag: "html".into(),
            id: None,
            style: Style {
                display: Display::Block,
                ..Style::default()
            },
            href: None,
            children: vec![],
        });
    Document {
        title,
        root,
        node_count: builder.count,
        rule_count: all_rules.len(),
        truncated: builder.truncated,
        forms: forms(&html, base),
        source,
        scripts: html.select(&Selector::parse("script").unwrap()).count(),
        image_count: 0,
        image_bytes: 0,
    }
}

impl Document {
    pub fn image_urls(&self, limit: usize) -> Vec<Arc<str>> {
        fn visit(e: &Element, out: &mut Vec<Arc<str>>, limit: usize) {
            for node in &e.children {
                if out.len() >= limit {
                    return;
                }
                match node {
                    Node::Image(img) => {
                        if let Some(url) = &img.url {
                            if !out.contains(url) {
                                out.push(url.clone());
                            }
                        }
                    }
                    Node::Element(e) => visit(e, out, limit),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        visit(&self.root, &mut out, limit);
        out
    }
    pub fn attach_image(&mut self, url: &str, raster: Arc<Raster>) {
        fn visit(e: &mut Element, url: &str, raster: &Arc<Raster>) {
            for node in &mut e.children {
                match node {
                    Node::Image(img) if img.url.as_deref() == Some(url) => {
                        img.raster = Some(raster.clone())
                    }
                    Node::Element(el) => visit(el, url, raster),
                    _ => {}
                }
            }
        }
        visit(&mut self.root, url, &raster);
        self.image_count += 1;
        self.image_bytes += raster.rgba.len();
    }
}
