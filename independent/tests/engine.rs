use antariksa::{
    document::{parse, Display, MAX_NODES},
    layout::{build, Command},
    navigation::http_url,
};
fn doc(html: &str) -> antariksa::document::Document {
    parse(
        html.to_owned(),
        &http_url("https://example.org/root/").unwrap(),
        &[],
    )
}
fn measure(s: &str, size: f32) -> f32 {
    s.chars().count() as f32 * size * 0.55
}
#[test]
fn css_cascade_hidden_nodes_links_and_wrap() {
    let d=doc("<style>p {color: #ff0000; font-size: 20px}.notice{color: #003399} #specific {color:#112233} .hidden {display:none} article {background:#efffff;padding:8px;border:1px solid #123456}</style><article><p class='notice' id='specific'>One two three four five six seven eight nine ten eleven twelve thirteen</p><p style='color:#445566'>Inline style</p><p class='hidden'>Invisible</p><a href='../path'>Link</a><a href='javascript:alert(1)'>Unsafe</a><script>forbidden</script></article>");
    let l = build(&d, 230., measure);
    let texts = l
        .commands
        .iter()
        .filter_map(|c| match c {
            Command::Text {
                rect,
                text,
                style,
                link,
            } => Some((rect, text, style, link)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(texts
        .iter()
        .any(|(_, t, s, _)| t.as_str() == "One" && s.color == [17, 34, 51] && s.size == 20.));
    assert!(texts
        .iter()
        .any(|(_, t, s, _)| t.as_str() == "Inline" && s.color == [68, 85, 102]));
    assert!(!texts
        .iter()
        .any(|(_, t, _, _)| t.as_str() == "Invisible" || t.as_str() == "forbidden"));
    assert!(texts.iter().any(|(_, t, _, link)| t.as_str() == "Link"
        && link.as_deref() == Some("https://example.org/path")));
    assert!(texts
        .iter()
        .any(|(_, t, _, link)| t.as_str() == "Unsafe" && link.is_none()));
    assert!(l.commands.iter().any(|c| matches!(
        c,
        Command::Box {
            background: Some([239, 255, 255]),
            border: Some([18, 52, 86]),
            ..
        }
    )));
    assert!(build(&d, 900., measure).height < l.height);
    assert_eq!(d.root.style.display, Display::Block);
}
#[test]
fn bounded_projection_and_forms() {
    let d=doc(&format!("<form action='/search' method='get'><input name='q' value='rust &amp; c'><input name='token' type='hidden' value='7'><select name='tab'><option value='web'>Web</option><option selected value='images'>Images</option></select><input type='password' name='p'></form><form action='https://other.org/'><input name='bad'></form>{}","<div>word</div>".repeat(MAX_NODES+20)));
    assert!(d.truncated && d.node_count <= MAX_NODES);
    assert_eq!(d.forms.len(), 1);
    assert_eq!(d.forms[0].fields.len(), 3);
    assert_eq!(
        d.forms[0].target().unwrap(),
        "https://example.org/search?q=rust+%26+c&token=7&tab=images"
    );
}
#[test]
fn http_and_same_origin_stylesheet() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let t = thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let n = stream.read(&mut request).unwrap();
            let line = String::from_utf8_lossy(&request[..n]);
            let css = line.starts_with("GET /style.css ");
            let (mime, body) = if css {
                ("text/css", "p{color:#123456}")
            } else {
                ("text/html","<title>Loopback</title><link rel='stylesheet' href='/style.css'><p>Styled page</p>")
            };
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    let p = antariksa::network::fetch(&format!("http://{addr}/")).unwrap();
    assert_eq!(p.stylesheet_count, 1);
    assert_eq!(p.document.title, "Loopback");
    assert!(build(&p.document, 600., measure).commands.iter().any(
        |c| matches!(c,Command::Text{text,style,..}if text=="Styled"&&style.color==[18,52,86])
    ));
    t.join().unwrap();
}

#[test]
fn aligned_text_and_responsive_flex_and_pre() {
    let d = doc("<style>.row{display:flex;gap:12px}.card{background:#112233;padding:4px}.center{text-align:center;width:50%}</style><div class='row'><div class='card'>Left</div><div class='card'>Right</div></div><p class='center'>Center</p><pre>  one\n    two</pre>");
    let layout = build(&d, 600., measure);
    let at = |needle: &str| {
        layout
            .commands
            .iter()
            .find_map(|c| match c {
                Command::Text { rect, text, .. } if text == needle => Some(*rect),
                _ => None,
            })
            .unwrap()
    };
    let left = at("Left");
    let right = at("Right");
    assert_eq!(left.y, right.y);
    assert!(right.x > left.x + 100.);
    assert!(at("Center").x > 80.);
    let one = at("  one");
    let two = at("    two");
    assert!(two.y > one.y);
    // Narrow containers fall back to ordinary flow.
    let narrow = doc("<style>.row{display:flex;gap:48px}</style><div class='row'><div>A</div><div>B</div><div>C</div><div>D</div></div>");
    let l = build(&narrow, 200., measure);
    let ys: Vec<_> = l
        .commands
        .iter()
        .filter_map(|c| match c {
            Command::Text { rect, .. } => Some(rect.y),
            _ => None,
        })
        .collect();
    assert!(ys.windows(2).all(|w| w[1] > w[0]));
}

fn png(width: u32, height: u32) -> Vec<u8> {
    use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(
            &vec![120; width as usize * height as usize * 4],
            width,
            height,
            ExtendedColorType::Rgba8,
        )
        .unwrap();
    bytes
}

#[test]
fn raster_decode_limits_and_same_origin_reuse() {
    use antariksa::network::{decode_raster, MAX_IMAGE_MEMORY};
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::Arc,
        thread,
    };
    let bytes = png(20, 10);
    assert!(decode_raster(&bytes, "image/png", MAX_IMAGE_MEMORY).is_some());
    assert!(decode_raster(&bytes, "image/png", 799).is_none());
    assert!(decode_raster(&bytes, "image/jpeg", MAX_IMAGE_MEMORY).is_none());
    assert!(decode_raster(&png(1025, 1), "image/png", MAX_IMAGE_MEMORY).is_none());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let t = thread::spawn(move || {
        for i in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let n = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..n]);
            let (mime, body) = if i == 0 {
                let source = format!("<title>Raster test</title><a href='/next'><img src='/a.png' width='40'></a><img src='/a.png'><img src='http://localhost:{}/tracking.png' alt='blocked'><img hidden src='/hidden.png'>",addr.port());
                ("text/html", source.into_bytes())
            } else {
                assert!(request.starts_with("GET /a.png "));
                ("image/png", bytes.clone())
            };
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).unwrap();
            stream.write_all(&body).unwrap();
        }
    });
    let p = antariksa::network::fetch(&format!("http://{addr}/")).unwrap();
    assert_eq!(p.document.image_count, 1);
    assert_eq!(p.document.image_bytes, 800);
    let display = build(&p.document, 600., measure);
    let items: Vec<_> = display
        .commands
        .iter()
        .filter_map(|c| match c {
            Command::Image {
                rect, raster, link, ..
            } => Some((rect, raster, link)),
            _ => None,
        })
        .collect();
    assert_eq!(items.len(), 2);
    assert!(Arc::ptr_eq(items[0].1, items[1].1));
    assert_eq!(items[0].0.w, 40.);
    assert_eq!(items[0].0.h, 20.);
    assert!(items[0].2.is_some());
    assert!(display
        .commands
        .iter()
        .any(|c| matches!(c,Command::Text{text,..} if text.contains("blocked"))));
    t.join().unwrap();
}

#[test]
fn cancellation_before_request() {
    use std::sync::atomic::AtomicBool;
    let stopped = AtomicBool::new(true);
    assert!(
        matches!(antariksa::network::fetch_with_cancel("http://127.0.0.1:1/",&stopped),Err(e) if e.contains("stopped"))
    );
}

#[test]
fn suggestions_only_use_bounded_loopback_requests() {
    use antariksa::network::{fetch_suggestions, suggestion_query};
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };
    assert!(suggestion_query("rust mem"));
    assert!(!suggestion_query("https://example.org"));
    assert!(!suggestion_query("rust "));
    assert!(fetch_suggestions("https://example.org", "rust mem").is_err());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let t = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buffer = [0; 4096];
        let len = stream.read(&mut buffer).unwrap();
        assert!(
            String::from_utf8_lossy(&buffer[..len]).starts_with("GET /api/v1/suggest?q=rust+mem ")
        );
        let body = r#"{"suggestions":["rust memory","http://example.org","rust member"]}"#;
        write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
    });
    assert_eq!(
        fetch_suggestions(&format!("http://{addr}"), "rust mem").unwrap(),
        vec!["rust memory", "rust member"]
    );
    t.join().unwrap();
}
