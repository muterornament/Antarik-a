//! A single-use pipe to the local workspace CLI. No web or script bindings.
use crate::navigation;
use serde_json::Value;
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub fn data_folder() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
        .filter(|p| p.is_absolute())
        .ok_or("Local data folder unavailable.")?;
    Ok(base.join("AntariksaRust"))
}

pub fn request(input: Value) -> Result<Value, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name(
        if cfg!(windows) { "akshaya-search.exe" } else { "akshaya-search" },
    );
    exchange(&exe, &data_folder()?.join("personal.sqlite"), input)
}

fn exchange(exe: &Path, db: &Path, input: Value) -> Result<Value, String> {
    if !exe.is_file() {
        return Err("Extract the complete package with the Akṣaya 0.12 executable.".into());
    }
    let json = serde_json::to_vec(&input).map_err(|e| e.to_string())?;
    if json.len() > 512 * 1024 {
        return Err("Workspace request exceeds 512 KiB.".into());
    }
    let mut cmd = Command::new(exe);
    cmd.arg("workspace").arg(db).arg("desktop")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    // Close the input before waiting. The bundled engine emits just one reply at EOF.
    let sent = child.stdin.take().expect("piped stdin").write_all(&json);
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        if text.contains("revision conflict") {
            return Err("Changed elsewhere. Save a copy, or discard and reopen the latest version.".into());
        }
        return Err(text.trim().chars().take(200).collect());
    }
    sent.map_err(|e| e.to_string())?;
    serde_json::from_slice(&output.stdout).map_err(|_| "Invalid workspace response.".into())
}

/// Build an unsaved, editable excerpt. Never use the address field's unfinished input.
pub fn clip<'a>(
    url: &str, title: &str, words: impl Iterator<Item = &'a str>,
) -> Option<(String, String)> {
    let mut url = navigation::http_url(url)?;
    url.set_query(None);
    url.set_fragment(None);
    let mut name: String = title.chars().filter(|c| !c.is_control()).take(256).collect();
    if name.trim().is_empty() {
        name = url.host_str()?.to_owned();
    }
    while name.len() > 256 { name.pop(); }
    let mut body = format!("{url}\n\n");
    let start = body.len();
    for word in words.flat_map(str::split_whitespace) {
        if body.len() > start { body.push(' '); }
        for ch in word.chars().filter(|c| !c.is_control()) {
            if body.len() - start + ch.len_utf8() > 2048 {
                body.push('…');
                return Some((name, body));
            }
            body.push(ch);
        }
    }
    Some((name, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn clipping_bounds_and_source_policy() {
        let words = "எழுத்து ".repeat(500);
        let (name, body) = clip("https://example.org/path?q=secret#key",
            &"ந".repeat(200), [words.as_str()].into_iter()).unwrap();
        assert!(name.len() <= 256 && body.len() < 2100);
        assert!(body.starts_with("https://example.org/path\n\nஎழுத்து"));
        assert!(!body.contains("secret") && body.ends_with('…'));
        for url in ["file:///secret", "javascript:alert(1)", "https://a:b@example.org"] {
            assert!(clip(url, "Title", std::iter::empty()).is_none());
        }
    }

    // Invoked by the Windows packaging workflow after building the pinned engine.
    #[test]
    #[ignore = "requires AKSHAYA_TEST_EXE"]
    fn real_workspace_pipe() {
        let exe = PathBuf::from(std::env::var_os("AKSHAYA_TEST_EXE").unwrap());
        let dir = std::env::temp_dir().join(format!("antariksa workspace {}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let db = dir.join("personal.sqlite");
        let call = |request| exchange(&exe, &db, request);
        for section in ["note", "task", "document", "draft"] {
            let mut item = json!({"section":section,"title":"Local test","body":"சோதனை\nOffline"});
            if section == "draft" {
                item["from"] = json!("a@example.org");
                item["to"] = json!("b@example.org");
            }
            let save = |item: &Value| call(json!({"op":"save","item":item}));
            let saved = save(&item).unwrap();
            let list = call(json!({"op":"list","section":section,"query":"offl"})).unwrap();
            assert_eq!(list["items"][0]["id"], saved["id"]);
            let mut opened = call(json!({"op":"open","section":section,"id":saved["id"]})).unwrap();
            assert_eq!(opened, saved);
            opened["body"] = json!("Revised");
            assert_eq!(save(&opened).unwrap()["revision"], 2);
            assert!(save(&saved).unwrap_err().contains("Changed elsewhere"));
        }
        let cells = json!([["Offline","5"],["Total","=B1*3"]]);
        let result = call(json!({"op":"calculate","cells":cells})).unwrap();
        assert_eq!(result["values"][1][1], "15");
        for (section, content, format, expected) in [
            ("sheet", json!({"kind":"spreadsheet","cells":cells}), "csv", "15"),
            ("deck", json!({"kind":"presentation","slides":[{"title":"Slide","bullets":["Offline"]}]}), "html", "<li>Offline</li>"),
        ] {
            let item = json!({"title":"Demo","section":section,"content":content});
            let saved = call(json!({"op":"save","item":item})).unwrap();
            let id = &saved["id"];
            let opened = call(json!({"op":"open","section":section,"id":id})).unwrap();
            assert_eq!(opened["content"],content);
            let list = call(json!({"op":"list","section":section,"query":"offl"})).unwrap();
            assert_eq!(list["items"][0]["id"],*id);
            let export = json!({"op":"export","section":section,"id":id,"revision":1,"format":format});
            let reply = call(export.clone()).unwrap();
            let file = std::fs::read_to_string(reply["path"].as_str().unwrap()).unwrap();
            assert!(file.contains(expected));
            assert!(call(export).is_err());
            let update = json!({"op":"save","item":opened});
            assert_eq!(call(update.clone()).unwrap()["revision"],2);
            assert!(call(update).unwrap_err().contains("Changed elsewhere"));
        }
        let read = |request:Value| call(json!({"op":"reading","request":request}));
        let save = json!({"action":"save","title":"Offline guide",
            "source":"https://docs.example.org/reader?private=yes#section",
            "body":"வணக்கம்! Rust memory safety and reference counting."});
        let article = read(save.clone()).unwrap();
        assert_eq!(article["source"], "https://docs.example.org/reader");
        let id = &article["id"];
        let hits = read(json!({"action":"list","query":"site:example.org \"memory safety\""})).unwrap();
        assert_eq!(hits["items"][0]["id"], *id);
        assert!(hits["items"][0].get("body").is_none());
        let mark = json!({"action":"mark","id":id,"revision":1,"starred":true,"finished":true});
        assert_eq!(read(mark.clone()).unwrap()["revision"],2);
        assert!(read(mark).is_err());
        assert_eq!(read(save).unwrap()["duplicate"],true);
        let open = json!({"action":"open","id":id});
        assert_eq!(read(open.clone()).unwrap()["body"],article["body"]);
        read(json!({"action":"remove","id":id,"revision":2})).unwrap();
        assert!(read(open).is_err());
        assert!(!dir.join("search.sqlite").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
