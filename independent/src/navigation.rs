use url::Url;

pub fn http_url(input: &str) -> Option<Url> {
    if input.len() > 4096 || input.chars().any(char::is_control) {
        return None;
    }
    let u = Url::parse(input).ok()?;
    (matches!(u.scheme(), "http" | "https")
        && u.host_str().is_some()
        && u.username().is_empty()
        && u.password().is_none())
    .then_some(u)
}
pub fn resolve(base: &Url, reference: &str) -> Option<Url> {
    if reference.len() > 4096 || reference.chars().any(char::is_control) {
        return None;
    }
    http_url(base.join(reference).ok()?.as_str())
}
/// Native service shortcuts may target only the bundled loopback server and
/// a fixed set of known read-only page paths.
pub fn local_service_url(root: &str, service: &str) -> Option<String> {
    let path = match service {
        "services" => "/services", "tools" => "/tools", "reference" => "/reference",
        "directions" => "/directions", "index" => "/index", "places" => "/places",
        "shopping" => "/shopping", _ => return None,
    };
    let mut url = http_url(root)?;
    if url.scheme() != "http" || url.host_str() != Some("127.0.0.1") || url.port().is_none() {
        return None;
    }
    url.set_path(path);
    url.set_query(None);
    url.set_fragment(None);
    Some(url.to_string())
}
pub fn address(input: &str, search: Option<&str>) -> Result<String, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("Enter a URL or search term.".into());
    }
    if matches!(s, "antariksa:home" | "antariksa:demo") {
        return Ok(s.into());
    }
    if let Some(url) = http_url(s) {
        return Ok(url.to_string());
    }
    if s.contains("://")
        || s.to_ascii_lowercase().starts_with("javascript:")
        || s.to_ascii_lowercase().starts_with("file:")
        || s.to_ascii_lowercase().starts_with("data:")
    {
        return Err("Only HTTP(S) navigation and built-in pages are supported.".into());
    }
    let forced = s.starts_with("? ");
    if !forced
        && !s.chars().any(char::is_whitespace)
        && (s.contains('.') || s.starts_with("localhost:") || s.starts_with("localhost/"))
    {
        if let Some(url) = http_url(&format!("https://{s}")) {
            return Ok(url.to_string());
        }
    }
    let query = s.strip_prefix("? ").unwrap_or(s);
    if query.chars().count() > 512 {
        return Err("Search terms are limited to 512 characters.".into());
    }
    let root = search.ok_or("Akṣaya is not ready. Enter a direct HTTPS address.")?;
    let mut url = http_url(root).ok_or("Invalid local search endpoint")?;
    url.set_path("/search");
    url.set_query(None);
    url.query_pairs_mut().append_pair("q", query);
    Ok(url.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn url_and_search_policy() {
        assert_eq!(local_service_url("http://127.0.0.1:3456","services").as_deref(),Some("http://127.0.0.1:3456/services"));
        assert_eq!(local_service_url("http://127.0.0.1:3456/a?x=1#old","directions").as_deref(),Some("http://127.0.0.1:3456/directions"));
        assert!(local_service_url("https://example.org","services").is_none());
        assert!(local_service_url("http://127.0.0.1:3456","../admin").is_none());
        assert!(http_url("https://user:pass@example.org/").is_none());
        assert!(http_url("file:///tmp/a").is_none());
        assert_eq!(
            address("rust memory", Some("http://127.0.0.1:3456")).unwrap(),
            "http://127.0.0.1:3456/search?q=rust+memory"
        );
        assert!(address("javascript:alert(1)", None).is_err());
        assert_eq!(
            resolve(&http_url("https://example.org/a/b").unwrap(), "../page")
                .unwrap()
                .as_str(),
            "https://example.org/page"
        );
    }
}
