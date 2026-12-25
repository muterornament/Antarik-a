# Antarikṣa

**Independent Rust browser · Akṣaya Search · Experimental preview v0.11.0**

Antarikṣa is being developed into an independent browser, rather than a shell around an existing web browser. The primary Windows package now builds the original Rust desktop application in `independent/`. It does not link to or embed Edge, WebView2, Chromium, Gecko, or WebKit. The legacy C++ compatibility browser remains available separately in the [v0.4 release](https://github.com/muterornament/Antarik-a/releases/tag/v0.4.0-preview).

## Download

The new v0.11.0 prerelease is published by GitHub Actions only after Windows smoke tests pass. [Previous tested v0.10.1 preview](https://github.com/muterornament/Antarik-a/releases/tag/v0.10.1-preview).

[Independent Windows x64 preview](https://github.com/muterornament/Antarik-a/releases/tag/v0.11.0-preview) · [Build status](https://github.com/muterornament/Antarik-a/actions/workflows/independent.yml)

Extract the whole ZIP, then run **Antariksa.exe**. Akṣaya runs from the included search executable on a randomly assigned loopback port, with an ultra-profile starter index. Direct HTTP(S) navigation still works if the local engine is unavailable. Open **Engine lab** on the new tab page to test the independent document engine. F12 opens developer tools. Ctrl+F finds words; Ctrl+- and Ctrl++ change page zoom and Ctrl+0 resets it. Esc stops an in-progress navigation or closes local suggestions. Stop invalidates stale results and checks for cancellation between requests; an in-flight blocking read still ends at its request timeout.

## Offline Reader

Open an HTTP(S) page and select **Reader** or press Ctrl+Shift+Y. Review the text,
then choose **Save offline**. Opening Reader from a new tab shows the saved list.
Use **Current page** to return to the preview. Focus mode hides the list and
the A− and A+ controls adjust reading size. Long articles have page controls.

* Choose All, Unread or Starred, then search the list with Find. Try a quoted
  phrase, `site:example.org`, `intitle:rust`, `borrow*`, or `past:week`.
  Clear the query and choose Find to return to the unfiltered text search.
* Selecting a saved page loads only the local snapshot. **Open source** makes
  a fresh request in the current tab. URLs omit queries and fragments, so the
  original may differ. **Mark read** is explicit. Remove requires confirmation.
* The native reader works from the browser's projected tree. It favors a
  main or article region, skips navigation, forms and sidebars, normalizes
  whitespace and omits images and scripts. Check the preview before saving.
  Some content can be missing or incomplete. A partial-text label indicates
  truncation in the document engine or at the 64 KiB snapshot limit.
* The personal workspace stores up to 2,000 unencrypted snapshots, subject to
  its disk quota. Text, titles and paths may contain sensitive content. The
  reader never submits saved text to the web search server. Identical saves
  keep the original record and flags. Changed text creates a separate copy.

## Local workspace

Open **Workspace** on the tab bar or press Ctrl+Shift+K. Choose Notes, Tasks,
Docs, Sheets, Slides or Drafts. Type a title and body, then choose **Save**. Select a
saved item to edit it. **Find** searches the current section by word prefixes.
Clear the query and run Find again to see all items, 24 per page.

* **Clip page** in Notes prepares a draft from the active HTTP(S) document.
  It removes the query and fragment from the source URL and adds up to 2 KiB of
  rendered text. Review the excerpt for private content before saving.
* Tasks have a completion checkbox. Use the CLI for due times. Documents use
  one paragraph per line and support static HTML export.
* **Sheets** shows 8 rows and 4 columns per page. Select a cell and enter a
  value or formula above the grid. Enter advances one row. Calculate updates
  the displayed results. Editing switches the grid back to source values.
  The page arrows cover A1 through AF128. Try 12 in A1, 3 in A2 and
  `=SUM(A1:A2)` in A3. Saving preserves formulas. Export CSV writes results.
* **Slides** uses a deck title, one heading per slide and one bullet per line.
  Add, duplicate, reorder or remove slides before saving. Present starts a
  local viewer with Previous, Next and End presentation controls. The editor
  accepts up to 64 slides and 24 bullet lines per slide.
* Search matches raw cells, slide text and titles. Exports require a saved,
  unchanged revision and go to the Exports folder beside personal.sqlite.
  The path is displayed after export. Existing files are never overwritten.
  These are local Office formats. Use the CLI for JSON and multiline cells.
  XLSX and PPTX import or export are not supported.
* Drafts require a simple ASCII address in each address field and an ASCII
  subject. Saving stores the message locally. No email is sent.
* If an item changes in another process, **Save a copy** keeps your edits under
  a new ID. **Discard edits** restores the original editor values. Reopen the
  item to see the latest saved version. Save or discard before closing.

The app opens the bundled Akṣaya executable on demand through local pipes.
Personal data is stored **unencrypted** in `%LOCALAPPDATA%/AntariksaRust/personal.sqlite`
on Windows and `$XDG_DATA_HOME/AntariksaRust/personal.sqlite` on Linux (default
`~/.local/share`). The web server, address suggestions and console do not receive
these requests. See `workspace.md` in the ZIP for limits and CLI integration.

## Local services

The native tab bar and home page open the Akṣaya service catalogue directly. Utilities, reference and routing shortcuts are enabled only when the bundled loopback service is ready. A fresh install includes explicitly fictional reference, news, road graph and listing fixtures for offline testing. The existing database is never overwritten with demo data. For additional Office and mailbox commands, read `office-mail.md` in the package. No private workspace is exposed in the browser search server.

## What is implemented

| Layer | Implementation |
|---|---|
| Desktop UI | Slint 1.15.1 native software-rendered widgets; eight individually closable tabs, address/search bar, back/forward, reload, home, light/dark mode, word highlighting with next/previous navigation, 60–180% page zoom, stop/reload, native Akṣaya autocomplete, status bar and About panel |
| HTML | HTML5 parser (scraper/html5ever) projected into a bounded Rust document tree; headings, paragraphs, links, lists, entities, preformatted whitespace, PNG/JPEG raster images and alt-text fallbacks |
| CSS | Limited original cascade using type/class/id, descendant and child selectors, specificity, inline styles, inline and same-origin external stylesheets; text alignment, line-height, percentage widths, simple equal-column flex rows |
| Layout and paint | First-party block/inline flow layout, measured text wrapping, margins, padding, widths, colors, borders, image display commands, display lists, link hit testing |
| Networking | reqwest/rustls, direct HTTP(S); TLS verification; bounded bodies, same-origin stylesheets, limited same-host redirects, cooperative cancellation, 20-second navigation request budget, no cookies/password submission |
| Forms | Native controls for simple same-origin GET forms, text/number/select and hidden fields; explicit user submission |
| DevTools | Projected DOM tree, source preview, network summary and explicit JavaScript console |
| JavaScript | Boa ECMAScript interpreter, in a fresh child process per evaluation with loop, stack and recursion limits and a three-second wall-clock timeout; no host bindings |
| Search | Akṣaya 0.12.0 local process and starter SQLite index, native search/address routing and contextual suggestions, index dashboard, Places, Shopping, service directory, utilities, references and directions |

The GUI toolkit is **not a browser engine**; Antarikṣa's own Rust display list renders the document. Only the current tab retains a fetched document/layout. Inactive tabs keep bounded navigation metadata and reload on selection. One document worker, one debounced loopback autocomplete worker and one optional console worker run at a time. Slint receives only display-list commands within the visible viewport plus 256 logical pixels of overscan, capped at 4,096 items. Text measurements are cached for a single reflow (up to 2,048 entries). Up to six unique same-origin PNG/JPEG resources are fetched sequentially per page, with a 256 KiB wire limit per image, 1,024 px maximum dimension and 4 MiB total retained RGBA data. Repeated URLs share raster buffers; Slint caches its own painted image handles, so this is not a whole-process RAM cap. Cross-origin images, other formats and failed images display alt text. Limits are design budgets, not measured whole-browser RAM or a hard OS process sandbox.

## Architecture

```text
Rust desktop chrome (Slint software renderer)
  | navigation, history, explicit GET forms
  +-- HTTP/TLS document worker (reqwest + rustls)
  |     -> HTML5 parser -> projected tree -> CSS cascade
  |     -> block/inline + limited flex layout -> display list -> native paint
  |     -> bounded same-origin raster decoder -> shared RGBA buffers
  +-- explicit JavaScript console -> bounded Boa child process
  +-- local Workspace -> one bounded JSON request per child -> personal SQLite database
  +-- local Akṣaya search process -> loopback HTTP -> SQLite index
```

Ladybird is an architectural reference: its independently implemented rendering engine, UI/WebContent separation, and [incremental Rust adoption](https://ladybird.org/posts/adopting-rust/) motivate separate layers and resource ownership. We do not copy or embed Ladybird's engine or interface. See its [source and architecture](https://github.com/LadybirdBrowser/ladybird). This preview has worker threads and a console process, **not** Ladybird-style sandboxed per-site renderer processes.

## Build and test

Install stable Rust. The desktop uses Slint’s winit software-rendering backend, not Qt, OpenGL, WebView2 or a browser engine. On Linux, install standard window-system/font dependencies for X11 or Wayland. On Windows, install the Visual Studio C++ build tools required by the Rust MSVC linker.

```sh
cargo test --manifest-path independent/Cargo.toml --locked
cargo run --manifest-path independent/Cargo.toml --release --locked
cargo test --manifest-path independent/Cargo.toml --locked --no-default-features
```

The last command tests the document engine without desktop or JavaScript dependencies. The Windows release workflow builds the Rust browser and Akṣaya, validates HTML/CSS layout, the console subprocess, headless Slint software rendering and live loopback retrieval/autocomplete, then packages the native executables. No WebView2 SDK or runtime is required. The included demo is compiled into the browser. Optional legacy C++ targets are documented in [README-legacy.md](README-legacy.md).

## Limitations and next milestones

- This is an **experimental independent engine**, not a security-audited replacement for a daily browser. CSS support is a subset: equal-width flex rows for 2–8 element-only children when space permits; other flex modes and complex positioning, grid, media queries, full cascade and remote fonts are not implemented. PNG and JPEG are supported only with strict limits; no SVG, animated images, video/audio, canvas, WebGL or browser extensions.
- JavaScript executes only explicitly entered console expressions. Website scripts, DOM bindings, event loops, JS networking and storage remain unimplemented. The console worker is time-limited, not a hardened OS sandbox; a malicious expression can still use memory.
- No cookies, login/POST forms, TLS certificate exceptions, downloads, automatic cross-origin redirects or persistence of history. Text is normalized as UTF-8, not full encoding sniffing. The document painter does not yet provide full accessibility or complex-script shaping. The desktop renderer does not require hardware OpenGL.
- Next: origin-separated render processes and platform sandboxing; stronger DOM and CSS style resolution, additional safe raster formats and reflow, JS/DOM binding behind a site-isolation boundary; Web Platform Tests and Test262 compatibility; RSS benchmarks on realistic pages.

Antarikṣa and Akṣaya are open-source projects; first-party code is MIT. Third-party libraries keep their licenses. Build packages include a dependency license inventory and available upstream license/notice files.

The Slint UI source is in `independent/ui/browser.slint`; Rust connects the native controls to the first-party browser engine. Slint uses its [royalty-free desktop license](https://slint.dev/terms-and-conditions); the About screen includes its official AboutSlint attribution widget.
