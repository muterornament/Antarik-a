//! A small flow layout and display list, independent of the desktop toolkit.
use crate::document::{Color, Display, Document, Element, Node, Style};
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
}
impl Flow {
    fn new(x: f32, y: f32, width: f32) -> Self {
        Self {
            left: x,
            right: x + width,
            x,
            y,
            line: 0.,
            pending_space: false,
        }
    }
    fn newline(&mut self, minimum: f32) {
        self.y += self.line.max(minimum);
        self.x = self.left;
        self.line = 0.;
        self.pending_space = false;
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
    fn text(&mut self, flow: &mut Flow, text: &str, style: Style, link: Option<&Arc<str>>) {
        // Collapse HTML whitespace across inline nodes; split huge unbroken tokens to bound paint work.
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
                self.word(flow, &chunk, style, link)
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
            flow.newline(style.size * 1.3)
        } else {
            flow.x += space
        }
        flow.pending_space = false;
        let height = style.size * 1.35;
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
    fn children(&mut self, e: &Element, flow: &mut Flow, inherited_link: Option<&Arc<str>>) {
        let link = e.href.as_ref().or(inherited_link);
        for child in &e.children {
            if self.limited {
                break;
            }
            match child {
                Node::Text(text) => self.text(flow, text, e.style, link),
                Node::Break => flow.newline(e.style.size * 1.35),
                Node::Element(el) => match el.style.display {
                    Display::Block => {
                        flow.newline(0.);
                        self.block(el, flow, link);
                    }
                    Display::Inline => self.children(el, flow, link),
                    Display::None => {}
                },
            }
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
        let mut inner = Flow::new(x + padding, y + padding, (width - 2. * padding).max(10.));
        self.children(e, &mut inner, link);
        inner.newline(0.);
        let height = (inner.y - y + padding).max(if s.background.is_some() {
            padding * 2. + 4.
        } else {
            0.
        });
        if let Command::Box { rect, .. } = &mut self.commands[marker] {
            rect.h = height;
        }
        outer.y = y + height + margin;
    }
}
pub fn build<F: FnMut(&str, f32) -> f32>(doc: &Document, width: f32, measure: F) -> Layout {
    let width = width.clamp(200., 4096.);
    let mut engine = Engine {
        commands: Vec::new(),
        measure,
        limited: false,
    };
    let mut flow = Flow::new(14., 14., width - 28.);
    engine.block(&doc.root, &mut flow, None);
    Layout {
        commands: engine.commands,
        height: (flow.y + 14.).max(100.),
        limited: engine.limited,
    }
}
