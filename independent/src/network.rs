//! Direct Rust HTTP/TLS, no embedded browser networking. Explicit navigation only.
use crate::{
    document::{self, Document, MAX_BODY, MAX_CSS},
    navigation::{http_url, resolve},
};
use reqwest::blocking::{Client, Response};
use reqwest::header::{CONTENT_TYPE, LOCATION};
use std::{io::Read, time::Duration};
use url::Url;
pub struct Page {
    pub url: String,
    pub document: Document,
    pub status: String,
    pub bytes: usize,
    pub stylesheet_count: usize,
}
fn content_type(r: &Response) -> String {
    r.headers()
        .get(CONTENT_TYPE)
        .and_then(|x| x.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}
fn bounded(r: Response, max: usize) -> Result<String, String> {
    let mut out = Vec::new();
    r.take((max + 1) as u64)
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    if out.len() > max {
        return Err(format!(
            "Response exceeds the {} KiB resource limit.",
            max / 1024
        ));
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub fn demo() -> Page {
    let source = include_str!("../assets/demo.html").to_owned();
    let bytes = source.len();
    Page {
        url: "antariksa:demo".into(),
        document: document::parse(
            source,
            &Url::parse("https://example.invalid/").unwrap(),
            &[],
        ),
        status: "Built-in document · HTML/CSS test".into(),
        bytes,
        stylesheet_count: 0,
    }
}
pub fn fetch(input: &str) -> Result<Page, String> {
    let mut url = http_url(input).ok_or("Invalid HTTP(S) URL")?;
    let client = Client::builder()
        .user_agent(concat!("Antariksa/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
        .no_proxy()
        .build()
        .map_err(|e| e.to_string())?;
    // Follow only same-host redirects (including HTTP->HTTPS); cross-host redirect links require user action.
    let mut count = 0;
    let response = loop {
        let r = client.get(url.clone()).send().map_err(|e| e.to_string())?;
        if !r.status().is_redirection() {
            break r;
        }
        let next = r
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| resolve(&url, s))
            .ok_or("Redirect without a valid HTTP(S) destination")?;
        if url.scheme() == "https" && next.scheme() != "https" {
            return Err("Blocked HTTPS downgrade redirect.".into());
        }
        if next.host_str() != url.host_str()
            || url.port_or_known_default() != next.port_or_known_default()
                && !(url.scheme() == "http"
                    && next.scheme() == "https"
                    && url.port().is_none()
                    && next.port().is_none())
        {
            let markup = format!(
                "<title>Redirect</title><h1>Redirect not followed</h1><p><a href=\"{}\">{}</a></p>",
                escape(next.as_str()),
                escape(next.as_str())
            );
            return Ok(Page {
                url: url.to_string(),
                bytes: 0,
                stylesheet_count: 0,
                status: "Cross-origin redirect: click to continue".into(),
                document: document::parse(markup, &url, &[]),
            });
        }
        count += 1;
        if count > 4 {
            return Err("Too many redirects.".into());
        }
        url = next;
    };
    let code = response.status();
    let ty = content_type(&response);
    let mut source = bounded(response, MAX_BODY)?;
    let bytes = source.len();
    if ty == "text/plain" {
        source = format!("<title>Text document</title><pre>{}</pre>", escape(&source));
    } else if !matches!(ty.as_str(), "text/html" | "application/xhtml+xml") {
        return Err(format!("Unsupported document type: {ty}"));
    }
    let mut sheets = Vec::new();
    for css_url in document::stylesheet_urls(&source, &url) {
        if let Ok(r) = client.get(css_url).send() {
            if r.status().is_success() && content_type(&r) == "text/css" {
                if let Ok(s) = bounded(r, MAX_CSS) {
                    sheets.push(s)
                }
            }
        }
    }
    Ok(Page {
        url: url.to_string(),
        document: document::parse(source, &url, &sheets),
        status: format!("HTTP {code}"),
        bytes,
        stylesheet_count: sheets.len(),
    })
}
