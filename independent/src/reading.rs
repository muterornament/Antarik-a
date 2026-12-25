//! Extract readable plain text from the already projected tree. No network requests.
use crate::{
    document::{Display, Document, Element, Node},
    navigation::http_url,
};
use std::ops::Range;

pub const MAX_BYTES: usize = 64 * 1024;

pub struct Article {
    pub source: String,
    pub title: String,
    pub body: String,
    pub clipped: bool,
}

fn skip(el: &Element) -> bool {
    el.style.display == Display::None || matches!(el.tag.as_str(),
        "nav" | "aside" | "footer" | "form" | "script" | "style" | "template"
        | "input" | "textarea" | "select" | "button" | "dialog" | "iframe")
}

// Count prose once per node. Prefer the longest coherent main/article region,
// ignoring links when scoring so a menu does not win over the article.
fn candidate<'a>(el: &'a Element, best: &mut Option<(usize, &'a Element)>) -> usize {
    if skip(el) || el.tag == "a" { return 0; }
    let mut size = 0;
    for node in &el.children {
        size += match node {
            Node::Element(e) => candidate(e, best),
            Node::Text(text) => text.trim().len(),
            _ => 0,
        };
    }
    if matches!(el.tag.as_str(), "article" | "main") && size > 0
        && best.as_ref().is_none_or(|(n, _)| size > *n) {
        *best = Some((size, el));
    }
    size
}

#[derive(Default)]
struct Text {
    body: String,
    space: bool,
    paragraph: bool,
    clipped: bool,
}

impl Text {
    fn push(&mut self, ch: char) {
        if self.body.len() + ch.len_utf8() > MAX_BYTES {
            self.clipped = true;
        } else {
            self.body.push(ch);
        }
    }

    fn collect(&mut self, el: &Element) {
        if skip(el) { return; }
        let block = matches!(el.style.display, Display::Block | Display::Flex);
        self.paragraph |= block;
        for node in &el.children {
            if self.clipped { break; }
            match node {
                Node::Element(child) => self.collect(child),
                Node::Break => self.paragraph = true,
                Node::Image(_) => {}
                Node::Text(text) => for ch in text.chars() {
                    if ch.is_whitespace() {
                        self.space = true;
                        continue;
                    }
                    if ch.is_control() { continue; }
                    if !self.body.is_empty() {
                        if self.paragraph {
                            self.push('\n');
                            self.push('\n');
                        } else if self.space {
                            self.push(' ');
                        }
                    }
                    self.paragraph = false;
                    self.space = false;
                    self.push(ch);
                    if self.clipped { break; }
                },
            }
        }
        self.paragraph |= block;
    }
}

pub fn extract(url: &str, document: &Document) -> Option<Article> {
    let mut source = http_url(url)?;
    source.set_query(None);
    source.set_fragment(None);
    let mut best = None;
    candidate(&document.root, &mut best);
    let mut text = Text::default();
    text.collect(best.map_or(&document.root, |(_, region)| region));
    if text.body.trim().is_empty() { return None; }
    let mut title = document.title.split_whitespace().collect::<Vec<_>>().join(" ");
    title.retain(|c| !c.is_control());
    if title.is_empty() { title = source.host_str()?.to_owned(); }
    while title.len() > 512 { title.pop(); }
    if let Some(remainder) = text.body.strip_prefix(&title).and_then(|s| s.strip_prefix("\n\n")) {
        if !remainder.trim().is_empty() {
            text.body.drain(..title.len()+2);
        }
    }
    Some(Article {
        source: source.to_string(), title, body: text.body,
        clipped: text.clipped || document.truncated,
    })
}

/// Bound text sent to a native paint operation. Prefer paragraph breaks, then
/// whitespace. Even an unbroken token is split on a valid UTF-8 boundary.
pub fn pages(body: &str) -> Vec<Range<usize>> {
    const BUDGET: usize = 4096;
    let mut ranges = Vec::new();
    let mut start = 0;
    while start < body.len() {
        let mut end = (start + BUDGET).min(body.len());
        if end < body.len() {
            while !body.is_char_boundary(end) { end -= 1; }
            let chunk = &body[start..end];
            let split = chunk.rfind("\n\n").map(|n| n+2).filter(|&n| n >= BUDGET/2)
                .or_else(|| chunk.char_indices().rev().find(|(_, c)| c.is_whitespace())
                    .map(|(n, c)| n + c.len_utf8()).filter(|&n| n >= BUDGET/2));
            if let Some(n) = split { end = start+n; }
        }
        ranges.push(start..end);
        start = end;
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::parse;
    use url::Url;

    fn article(html: &str) -> Option<Article> {
        let source = Url::parse("https://example.org/post?q=private#frag").unwrap();
        extract(source.as_str(), &parse(html.into(), &source, &[]))
    }

    #[test]
    fn article_omits_forms_navigation_and_hidden_elements() {
        let a = article(r#"<title>Guide</title><header>Header</header>
            <nav><article>Many site links</article></nav>
            <main><article><h1>Guide</h1><p>Hello <b>world</b>!</p>
            <p>வணக்கம் <a href="/guide">தமிழ்</a></p>
            <form>Do not store<input value="secret"></form><aside>Extra</aside>
            <p hidden>Hidden</p><p style="display:none">More hidden</p>
            <script>network()</script><footer>Footer</footer></article></main>"#).unwrap();
        assert_eq!(a.source, "https://example.org/post");
        assert_eq!(a.title, "Guide");
        assert_eq!(a.body, "Hello world!\n\nவணக்கம் தமிழ்");
        assert!(!a.clipped);
        assert!(article("<nav>Just links</nav>").is_none());
        assert_eq!(article("<p>Standalone</p>").unwrap().body, "Standalone");
    }

    #[test]
    fn page_boundaries_are_lossless_and_bounded() {
        let a = article(&format!("<article>{}</article>", "界".repeat(30_000))).unwrap();
        assert!(a.clipped);
        assert!((MAX_BYTES-3..=MAX_BYTES).contains(&a.body.len()));
        for body in [a.body, "அறிவியல்\n\nmore words here\n\n".repeat(500)] {
            let ranges = pages(&body);
            assert!(ranges.iter().all(|r| !r.is_empty() && r.len() <= 4096));
            assert_eq!(ranges.iter().map(|r| &body[r.clone()]).collect::<String>(), body);
        }
    }
}
