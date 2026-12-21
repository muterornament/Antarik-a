//! Bounded, toolkit-independent flow layout and display list.
use crate::document::{Align, Color, Display, Document, Element, ImageRef, Node, Raster, Style};
use std::sync::Arc;
const MAX_COMMANDS: usize = 16_384;
#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
#[derive(Clone, Debug)]
pub enum Command {
    Box {
        rect: Rect,
        background: Option<Color>,
        border: Option<Color>,
    },
    Text {
        rect: Rect,
        text: String,
        style: Style,
        link: Option<Arc<str>>,
    },
    Image {
        rect: Rect,
        raster: Arc<Raster>,
        alt: String,
        link: Option<Arc<str>>,
    },
}
impl Command {
    pub fn rect(&self) -> &Rect {
        match self {
            Self::Box { rect, .. } | Self::Text { rect, .. } | Self::Image { rect, .. } => rect,
        }
    }
    fn rect_mut(&mut self) -> &mut Rect {
        match self {
            Self::Box { rect, .. } | Self::Text { rect, .. } | Self::Image { rect, .. } => rect,
        }
    }
}
#[derive(Debug)]
pub struct Layout {
    pub commands: Vec<Command>,
    pub height: f32,
    pub limited: bool,
}
struct Flow {
    left: f32,
    right: f32,
    x: f32,
    y: f32,
    line: f32,
    pending_space: bool,
    line_start: usize,
    align: Align,
}
impl Flow {
    fn new(x: f32, y: f32, width: f32, start: usize, align: Align) -> Self {
        Self {
            left: x,
            right: x + width,
            x,
            y,
            line: 0.,
            pending_space: false,
            line_start: start,
            align,
        }
    }
    fn newline(&mut self, minimum: f32, commands: &mut [Command]) {
        if self.line > 0. {
            let free = (self.right - self.x).max(0.);
            let shift = match self.align {
                Align::Left => 0.,
                Align::Center => free / 2.,
                Align::Right => free,
            };
            if shift > 0. {
                for c in &mut commands[self.line_start..] {
                    c.rect_mut().x += shift;
                }
            }
        }
        self.y += self.line.max(minimum);
        self.x = self.left;
        self.line = 0.;
        self.pending_space = false;
        self.line_start = commands.len();
    }
}
struct Engine<F> {
    commands: Vec<Command>,
    measure: F,
    limited: bool,
}
impl<F: FnMut(&str, f32) -> f32> Engine<F> {
    fn room(&mut self) -> bool {
        if self.commands.len() >= MAX_COMMANDS {
            self.limited = true;
            false
        } else {
            true
        }
    }
    fn newline(&mut self, f: &mut Flow, min: f32) {
        f.newline(min, &mut self.commands);
    }
    fn text(&mut self, flow: &mut Flow, text: &str, style: Style, link: Option<&Arc<str>>) {
        if style.preserve_space {
            // Preserve newlines, tabs and indentation. Long lines wrap to the bounded viewport.
            let mut chunk = String::new();
            for ch in text.chars() {
                if ch == '\n' || ch == '\r' {
                    if ch == '\r' {
                        continue;
                    }
                    if !chunk.is_empty() {
                        self.word(flow, &chunk, style, link);
                        chunk.clear();
                    }
                    self.newline(flow, style.size * style.line_height);
                } else {
                    if ch == '\t' {
                        chunk.push_str("    ");
                    } else {
                        chunk.push(ch);
                    }
                    if chunk.chars().count() >= 16 {
                        self.word(flow, &chunk, style, link);
                        chunk.clear();
                    }
                }
                if self.limited {
                    return;
                }
            }
            if !chunk.is_empty() {
                self.word(flow, &chunk, style, link);
            }
            return;
        }
        for part in text.split_inclusive(char::is_whitespace) {
            let word = part.trim_end_matches(char::is_whitespace);
            if word.is_empty() {
                flow.pending_space = true;
                continue;
            }
            let mut chunk = String::new();
            for ch in word.chars() {
                chunk.push(ch);
                if chunk.chars().count() >= 48 {
                    self.word(flow, &chunk, style, link);
                    chunk.clear();
                    if self.limited {
                        return;
                    }
                }
            }
            if !chunk.is_empty() {
                self.word(flow, &chunk, style, link);
            }
            if self.limited {
                return;
            }
            flow.pending_space = part.chars().last().is_some_and(char::is_whitespace);
        }
    }
    fn word(&mut self, flow: &mut Flow, word: &str, style: Style, link: Option<&Arc<str>>) {
        if !self.room() {
            return;
        }
        let width = (self.measure)(word, style.size).max(1.);
        let space = if flow.pending_space && flow.x > flow.left {
            (self.measure)(" ", style.size)
        } else {
            0.
        };
        if flow.x + space + width > flow.right && flow.x > flow.left {
            self.newline(flow, style.size * style.line_height);
        } else {
            flow.x += space;
        }
        flow.pending_space = false;
        let height = style.size * style.line_height;
        self.commands.push(Command::Text {
            rect: Rect {
                x: flow.x,
                y: flow.y,
                w: width,
                h: height,
            },
            text: word.to_owned(),
            style,
            link: link.cloned(),
        });
        flow.x += width;
        flow.line = flow.line.max(height);
    }
    fn image(&mut self, flow: &mut Flow, image: &ImageRef, style: Style, link: Option<&Arc<str>>) {
        let Some(raster) = &image.raster else {
            self.text(flow, &format!("[{}]", image.alt), style, link);
            return;
        };
        if !self.room() {
            return;
        }
        let ratio = raster.width as f32 / raster.height.max(1) as f32;
        let mut w = image
            .width
            .or_else(|| style.percent_width.map(|p| (flow.right - flow.left) * p))
            .or_else(|| image.height.map(|h| h * ratio))
            .unwrap_or(raster.width as f32);
        let mut h = image.height.unwrap_or(w / ratio);
        let shrink = ((flow.right - flow.left).max(1.) / w).min(1.);
        w *= shrink;
        h *= shrink;
        if flow.x + w > flow.right && flow.x > flow.left {
            self.newline(flow, 0.);
        }
        self.commands.push(Command::Image {
            rect: Rect {
                x: flow.x,
                y: flow.y,
                w,
                h,
            },
            raster: raster.clone(),
            alt: image.alt.clone(),
            link: link.cloned(),
        });
        flow.x += w;
        flow.line = flow.line.max(h);
        flow.pending_space = false;
    }
    fn child(&mut self, child: &Node, owner: &Element, flow: &mut Flow, link: Option<&Arc<str>>) {
        match child {
            Node::Text(t) => self.text(flow, t, owner.style, link),
            Node::Break => self.newline(flow, owner.style.size * owner.style.line_height),
            Node::Image(img) => self.image(flow, img, owner.style, link),
            Node::Element(el) => match el.style.display {
                Display::Block | Display::Flex => {
                    self.newline(flow, 0.);
                    self.block(el, flow, link);
                    flow.line_start = self.commands.len();
                }
                Display::Inline => self.children(el, flow, link),
                Display::None => {}
            },
        }
    }
    fn children(&mut self, e: &Element, flow: &mut Flow, inherited_link: Option<&Arc<str>>) {
        let link = e.href.as_ref().or(inherited_link);
        // A conservative equal-width flex-row subset for element-only containers.
        // Mixed text, column flex and narrow containers fall back to normal flow.
        let flex = e.style.display == Display::Flex
            && !e.style.flex_column
            && e.children.iter().all(|n| {
                matches!(n, Node::Element(_)) || matches!(n,Node::Text(t) if t.trim().is_empty())
            });
        let count = e
            .children
            .iter()
            .filter(|n| matches!(n, Node::Element(_)))
            .count();
        if flex && (2..=8).contains(&count) {
            let gap = e.style.gap;
            let width = (flow.right - flow.left - gap * (count - 1) as f32) / count as f32;
            if width >= 60. {
                let mut bottom = flow.y;
                for (i, child) in e
                    .children
                    .iter()
                    .filter(|n| matches!(n, Node::Element(_)))
                    .enumerate()
                {
                    let Node::Element(el) = child else { continue };
                    let mut column = Flow::new(
                        flow.left + i as f32 * (width + gap),
                        flow.y,
                        width,
                        self.commands.len(),
                        el.style.align,
                    );
                    self.block(el, &mut column, link);
                    bottom = bottom.max(column.y);
                    if self.limited {
                        break;
                    }
                }
                flow.y = bottom;
                flow.line_start = self.commands.len();
                return;
            }
        }
        for child in &e.children {
            if self.limited {
                break;
            }
            self.child(child, e, flow, link);
        }
    }
    fn block(&mut self, e: &Element, outer: &mut Flow, link: Option<&Arc<str>>) {
        if !self.room() {
            return;
        }
        let s = e.style;
        let available = (outer.right - outer.left).max(20.);
        let margin = s.margin.min((available - 20.) / 2.).max(0.);
        let width = s
            .width
            .or_else(|| s.percent_width.map(|p| available * p))
            .unwrap_or(available - 2. * margin)
            .min(available - 2. * margin)
            .max(20.);
        let padding = s.padding.min((width - 10.) / 2.).max(0.);
        let x = outer.left + margin;
        let y = outer.y + margin;
        let marker = self.commands.len();
        self.commands.push(Command::Box {
            rect: Rect {
                x,
                y,
                w: width,
                h: 0.,
            },
            background: s.background,
            border: s.border,
        });
        let mut inner = Flow::new(
            x + padding,
            y + padding,
            (width - 2. * padding).max(10.),
            self.commands.len(),
            s.align,
        );
        self.children(e, &mut inner, link);
        self.newline(&mut inner, 0.);
        let height = (inner.y - y + padding).max(if s.background.is_some() {
            padding * 2. + 4.
        } else {
            0.
        });
        if let Command::Box { rect, .. } = &mut self.commands[marker] {
            rect.h = height;
        }
        outer.y = y + height + margin;
        outer.line_start = self.commands.len();
    }
}
pub fn build<F: FnMut(&str, f32) -> f32>(doc: &Document, width: f32, measure: F) -> Layout {
    let width = width.clamp(200., 4096.);
    let mut engine = Engine {
        commands: Vec::new(),
        measure,
        limited: false,
    };
    let mut flow = Flow::new(14., 14., width - 28., 0, Align::Left);
    engine.block(&doc.root, &mut flow, None);
    Layout {
        commands: engine.commands,
        height: (flow.y + 14.).max(100.),
        limited: engine.limited,
    }
}
