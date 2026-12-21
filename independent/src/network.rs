//! Direct Rust HTTP/TLS, no embedded browser networking. Explicit navigation only.
use crate::{
    document::{self, Document, MAX_BODY, MAX_CSS},
    navigation::{http_url, resolve},
};
use reqwest::blocking::{Client, Response};
use reqwest::header::{CONTENT_TYPE, LOCATION};
use std::{
    io::{Cursor, Read},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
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
fn bounded_bytes(r: Response, max: usize) -> Result<Vec<u8>, String> {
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
    Ok(out)
}
fn bounded(r: Response, max: usize) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&bounded_bytes(r, max)?).into_owned())
}
pub const MAX_IMAGE_WIRE: usize = 256 * 1024;
pub const MAX_IMAGE_MEMORY: usize = 4 * 1024 * 1024;
const MAX_IMAGE_DIMENSION: u32 = 1024;
const MAX_IMAGES: usize = 6;
pub fn decode_raster(bytes: &[u8], mime: &str, remaining: usize) -> Option<Arc<document::Raster>> {
    use image::{ImageFormat, ImageReader, Limits};
    if bytes.len() > MAX_IMAGE_WIRE {
        return None;
    }
    let format = match mime {
        "image/png" => ImageFormat::Png,
        "image/jpeg" => ImageFormat::Jpeg,
        _ => return None,
    };
    // Probe dimensions before allocating a pixel buffer; never guess another format.
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(8 * 1024 * 1024);
    reader.limits(limits.clone());
    let (w, h) = reader.into_dimensions().ok()?;
    let pixels = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if w == 0 || h == 0 || w > MAX_IMAGE_DIMENSION || h > MAX_IMAGE_DIMENSION || pixels > remaining
    {
        return None;
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let rgba = reader.decode().ok()?.into_rgba8();
    if rgba.dimensions() != (w, h) {
        return None;
    }
    Some(Arc::new(document::Raster {
        width: w,
        height: h,
        rgba: rgba.into_raw(),
    }))
}
fn load_images(
    client: &Client,
    document: &mut Document,
    cancel: &AtomicBool,
    navigation_deadline: Instant,
) {
    // A single sequential worker, a total deadline, strict same-origin URL
    // discovery in the visible document and no image redirect following.
    let deadline = (Instant::now() + Duration::from_secs(5)).min(navigation_deadline);
    for url in document.image_urls(MAX_IMAGES) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let remaining = MAX_IMAGE_MEMORY.saturating_sub(document.image_bytes);
        let timeout = deadline.saturating_duration_since(Instant::now());
        if remaining == 0 || timeout.is_zero() {
            break;
        }
        let Ok(response) = client.get(url.as_ref()).timeout(timeout).send() else {
            continue;
        };
        if !response.status().is_success() {
            continue;
        }
        let mime = content_type(&response);
        if !matches!(mime.as_str(), "image/png" | "image/jpeg") {
            continue;
        }
        if let Ok(bytes) = bounded_bytes(response, MAX_IMAGE_WIRE) {
            if let Some(raster) = decode_raster(&bytes, &mime, remaining) {
                document.attach_image(&url, raster);
            }
        }
    }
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
    let mut document = document::parse(
        source,
        &Url::parse("https://example.invalid/").unwrap(),
        &[],
    );
    // Small original procedural color swatch for the offline engine lab.
    let (width, height) = (160u32, 64u32);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let light = ((x / 20 + y / 16) % 2) as u8 * 35;
            rgba.extend_from_slice(&[
                20 + light,
                96 + light + (x / 8) as u8,
                83 + light + (y / 3) as u8,
                255,
            ]);
        }
    }
    document.attach_image(
        "https://example.invalid/engine-raster.png",
        Arc::new(document::Raster {
            width,
            height,
            rgba,
        }),
    );
    Page {
        url: "antariksa:demo".into(),
        document,
        status: "Built-in document · HTML/CSS test".into(),
        bytes,
        stylesheet_count: 0,
    }
}
pub fn fetch(input: &str) -> Result<Page, String> {
    fetch_with_cancel(input, &AtomicBool::new(false))
}
fn request_time(cancel: &AtomicBool, deadline: Instant) -> Result<Duration, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Navigation stopped.".into());
    }
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err("Navigation time budget exhausted.".into());
    }
    Ok(remaining.min(Duration::from_secs(12)))
}
pub fn fetch_with_cancel(input: &str, cancel: &AtomicBool) -> Result<Page, String> {
    let deadline = Instant::now() + Duration::from_secs(20);
    request_time(cancel, deadline)?;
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
        let r = client
            .get(url.clone())
            .timeout(request_time(cancel, deadline)?)
            .send()
            .map_err(|e| e.to_string())?;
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
    if matches!(ty.as_str(), "image/png" | "image/jpeg") {
        let data = bounded_bytes(response, MAX_IMAGE_WIRE)?;
        let raster = decode_raster(&data, &ty, MAX_IMAGE_MEMORY)
            .ok_or("Unsupported or oversized raster image.")?;
        let mut doc = document::parse(
            format!(
                "<title>Image</title><img src=\"{}\" alt=\"Image\">",
                escape(url.as_str())
            ),
            &url,
            &[],
        );
        doc.attach_image(url.as_str(), raster);
        return Ok(Page {
            url: url.to_string(),
            document: doc,
            status: format!("HTTP {code} · image"),
            bytes: data.len(),
            stylesheet_count: 0,
        });
    }
    let mut source = bounded(response, MAX_BODY)?;
    let bytes = source.len();
    if ty == "text/plain" {
        source = format!("<title>Text document</title><pre>{}</pre>", escape(&source));
    } else if !matches!(ty.as_str(), "text/html" | "application/xhtml+xml") {
        return Err(format!("Unsupported document type: {ty}"));
    }
    let mut sheets = Vec::new();
    for css_url in document::stylesheet_urls(&source, &url) {
        let Ok(timeout) = request_time(cancel, deadline) else {
            break;
        };
        if let Ok(r) = client.get(css_url).timeout(timeout).send() {
            if r.status().is_success() && content_type(&r) == "text/css" {
                if let Ok(s) = bounded(r, MAX_CSS) {
                    sheets.push(s)
                }
            }
        }
    }
    let mut doc = document::parse(source, &url, &sheets);
    load_images(&client, &mut doc, cancel, deadline);
    if cancel.load(Ordering::Relaxed) {
        return Err("Navigation stopped.".into());
    }
    Ok(Page {
        url: url.to_string(),
        document: doc,
        status: format!("HTTP {code}"),
        bytes,
        stylesheet_count: sheets.len(),
    })
}

/// Only simple search queries are eligible for the bundled loopback completion service.
pub fn suggestion_query(input: &str) -> bool {
    if input.len() > 256 || input.ends_with(char::is_whitespace) {
        return false;
    }
    let words: Vec<_> = input.split_whitespace().collect();
    (1..=6).contains(&words.len())
        && words.last().is_some_and(|w| w.chars().count() >= 2)
        && words
            .iter()
            .all(|w| w.chars().count() <= 64 && w.chars().all(char::is_alphanumeric))
}
pub fn fetch_suggestions(root: &str, query: &str) -> Result<Vec<String>, String> {
    if !suggestion_query(query) {
        return Ok(vec![]);
    }
    let mut url = http_url(root)
        .filter(|u| u.scheme() == "http" && u.host_str() == Some("127.0.0.1") && u.port().is_some())
        .ok_or("Invalid local search endpoint.")?;
    url.set_path("/api/v1/suggest");
    url.set_query(None);
    url.set_fragment(None);
    url.query_pairs_mut().append_pair("q", query);
    let client = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(1500))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client.get(url).send().map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Ok(vec![]);
    }
    let data: serde_json::Value =
        serde_json::from_slice(&bounded_bytes(response, 16 * 1024)?).map_err(|e| e.to_string())?;
    Ok(data
        .get("suggestions")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
        .filter(|s| suggestion_query(s))
        .take(6)
        .map(str::to_owned)
        .collect())
}
