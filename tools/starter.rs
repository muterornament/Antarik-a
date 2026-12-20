//! Generates the explicitly labeled demonstration index from original summaries.
use akshaya_search::index::{Index,Page};
fn main()->anyhow::Result<()>{
    let path=std::env::args().nth(1).expect("starter.sqlite path");
    let mut index=Index::open(path)?;
    let pages=[
      ("https://github.com/muterornament/Ak-aya/tree/akshaya-search","Akṣaya Search — project","Starter index: Akṣaya is an independent Rust C C++ web search engine. Crawl permitted websites to expand the index."),
      ("https://github.com/muterornament/Antarik-a","Antarikṣa browser — project","Starter index: Antarikṣa is a native Windows browser with local Akṣaya search, tabs, HTML CSS JavaScript and developer tools."),
      ("https://developer.mozilla.org/en-US/docs/Web/HTML","HTML — web documentation","Starter index: HTML defines document structure, headings, links, forms, images and semantic elements."),
      ("https://developer.mozilla.org/en-US/docs/Web/CSS","CSS — web documentation","Starter index: CSS controls the appearance, responsive layout, selectors, typography and animation of web documents."),
      ("https://developer.mozilla.org/en-US/docs/Web/JavaScript","JavaScript — web documentation","Starter index: JavaScript adds interaction, functions, events, promises and DOM programming to web pages."),
      ("https://www.rust-lang.org/","Rust programming language","Starter index: Rust is a systems programming language supporting memory safe ownership and native performance."),
      ("https://learn.microsoft.com/microsoft-edge/devtools-guide-chromium/","Chromium developer tools — documentation","Starter index: Developer tools include the DOM inspector, JavaScript console, debugger, network monitoring and performance analysis."),
      ("https://www.sqlite.org/fts5.html","SQLite FTS5 — documentation","Starter index: SQLite full text search uses a disk-backed inverted index, queries, BM25 relevance and tokenization."),
    ];
    for (url,title,body) in pages { index.upsert(&Page{url:url.into(),title:title.into(),body:body.into(),links:vec![]})?; }
    index.rebuild_signals()?;
    assert!(!index.search("HTML",20)?.is_empty());
    assert!(!index.search("Akṣaya",20)?.is_empty());
    index.check_index()?;
    println!("Starter index: {} original summaries",index.count()?);
    Ok(())
}
