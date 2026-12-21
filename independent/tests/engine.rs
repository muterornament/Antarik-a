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
