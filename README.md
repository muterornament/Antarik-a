# Antarikṣa

**An independent browser shell for the Akṣaya ecosystem.**

Antarikṣa is an original native C++17 Windows browser prototype (v0.4.0). The compatibility browser uses the installed Microsoft Evergreen WebView2 Runtime (Chromium-based) to render real websites. The separate **Antarikṣa Lite** executable is a first-party C++ document reader with its own HTML subset parser, native rendering and OS networking; it runs without WebView2 or Chromium. Akṣaya is the default search engine, running locally as a separate Rust/C/C++ child process on an OS-assigned loopback port.

## Two browser modes

| | Antariksa.exe | AntariksaLite.exe |
|---|---|---|
| Rendering | WebView2 (Chromium) | Native C++ text layout and HTML subset parser |
| HTML/CSS/JavaScript | Modern standards through WebView2 | HTML text, title, basic paragraph boundaries, entities and links; no CSS or JavaScript |
| Developer tools | Docked console, DOM/source/resource previews, full F12 DevTools | Native document inspector, fetched source and link list |
| Networking | WebView2 | Windows WinHTTP, TLS validation by Windows |
| Search | Bundled local Akṣaya | Bundled local Akṣaya, ultra profile |
| Runtime | Evergreen WebView2 required | Standard Windows 10/11 x64 APIs only |

The full archive contains both browsers. The Lite-only archive omits WebView2 and the compatibility executable. Lite starts a separate local Akṣaya index at `%LOCALAPPDATA%\AntariksaLite`, seeded with the included starter database. It does not share the full browser's index, history, or bookmarks. Both remain usable for direct URLs if the search executable is absent.

## Download and test

[Windows x64 preview release](https://github.com/muterornament/Antarik-a/releases/tag/v0.4.0-preview) · [Builds and artifacts](https://github.com/muterornament/Antarik-a/actions/workflows/build.yml)

1. Download the Windows x64 ZIP and optionally verify its SHA-256 against `SHA256SUMS.txt`.
2. Extract **all** files into the same folder, not just the EXE.
3. For the full browser, ensure the [Evergreen WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/#download-section) is installed (commonly preinstalled on Windows 11). The runtime is Microsoft's component, not part of this project's MIT source.
4. Open `Antariksa.exe` for full compatibility, or `AntariksaLite.exe` for native reader mode with no WebView2. If Windows displays an unknown-publisher prompt, verify the downloaded file and its checksum; this preview is unsigned.
5. Type `HTML`, `Rust`, or `Akṣaya` in the address bar and press Enter. Search queries stay on the bundled local engine; full web addresses load through WebView2.
6. In the full browser, select **Open** and open the included `web-test.html`. Click its JavaScript button, press **Console** (Ctrl+Shift+J), enter `6*7` and press Enter. Use DOM, Source and Resources for compact diagnostics. Press **F12** for complete DOM, CSS, scripts, network, performance and storage inspection.
7. In Lite, open the same HTML file. Text and links appear, but scripts and CSS are intentionally not executed. Use **Source** to toggle the received document, **Info** to inspect status and double-click a link to navigate. Use a public text-heavy HTTPS page to test network browsing.
8. To expand the sample index, navigate to a public website, click **Index** and confirm. The crawler defaults to 12 pages and the ultra memory profile; the Akṣaya menu lets you choose 12/50/100 pages and ultra/low/balanced. It obeys same-origin and robots rules.

The starter database contains eight explicitly labeled, original project/documentation summaries, not an internet-sized corpus or a live search feed. No third-party search provider fallback is configured. Browser and search data live under `%LOCALAPPDATA%\Antariksa`. On first launch, the starter database is copied only when no existing index is present.

## New in v0.4.0

- **Find in page:** Ctrl+F opens a compact search row. Previous/Next and F3/Shift+F3 wrap in the active document. Full mode uses the renderer's nonstandard `window.find`; pages that override or lack it may not support this feature. Lite performs bounded literal search (ASCII case-insensitive, other characters exact) over displayed text or source.
- **Lite document outline:** switch between links and up to 64 parsed headings, then double-click a heading to jump to its text. The **Index** button opens the local index dashboard; the reader still does not execute forms or scripts.
- **Akṣaya menu:** access the index dashboard, Places and Shopping pages and import trusted local document/listing JSONL files in a bounded child process. The sample feeds included with the package are not automatically imported. Places require manually entered coordinates; prices are imported, not live.
- **View → Resource information:** measures host, Akṣaya and active indexing worker working sets and private commit. WebView2's separate renderer/GPU/network processes are excluded, so this is not total browser memory.

## Features

- Redesigned original native Win32 controls, top tab strip, separate navigation row, compact bookmark/search/console buttons, system high-contrast fallback and docked developer panel; maximum 12 tabs to avoid unlimited renderer creation.
- Address bar with HTTP(S) URL recognition, UTF-8 percent-encoded queries, back, forward, reload and home.
- Actual HTML5, CSS and JavaScript rendering, SVG, cookies, local storage, and other WebView2-supported web APIs.
- Local HTML file opening, built-in context menu, WebView2 download handling, full developer tools and user-initiated popup tabs.
- Docked JavaScript console with bounded per-tab logs, explicit execution in the active page via DevTools Protocol, JSON results/errors, DOM summary, live DOM source preview and recent resource timings. Console capture is active only when the dock is open on the selected tab. The full DevTools window remains available for CSS editing, breakpoints and detailed live network traces. Results and snippets are truncated, never saved to disk by the application. Do not paste untrusted scripts into the console.
- Embedded Akṣaya Search v0.6.0 server and explicit user-controlled bounded site indexing.
- Native bookmarks (up to 100), opt-in local history (up to 200 URLs), recently closed tabs, and opt-in lazy session restoration. Background tabs can be unloaded manually, then reloaded on selection.
- Native zoom, WebView2 downloads dialog, clear browsing data, and stable browser menus.
- Configurable Akṣaya memory profiles, crawl limits, search restart/status, crawl cancellation and crawl statistics.
- Explicit search prefix `? ` forces query routing even for text that resembles an address. No search-provider fallback.
- Browser permission requests denied in this baseline; no host objects or webpage-to-native WebView2 messaging. Unrecognized top-level URL schemes are blocked.
- Search/crawl child processes are owned by a Windows Job Object and terminated when Antarikṣa exits.

| Shortcut | Action |
|---|---|
| Ctrl+L | Focus address bar |
| Ctrl+F / F3 / Shift+F3 | Find / next / previous (both editions) |
| Ctrl+T / Ctrl+W | New / close tab |
| Ctrl+R or F5 | Reload |
| Alt+Left / Alt+Right | Back / forward |
| Ctrl+O | Open file |
| F12 / Ctrl+Shift+I | Full developer tools |
| Ctrl+Shift+J | Toggle docked developer console |
| Ctrl+D | Add/remove current bookmark |
| Ctrl+Shift+T | Reopen recently closed page |
| Ctrl+J | Downloads dialog |
| Ctrl++ / Ctrl+- / Ctrl+0 | Zoom in / out / reset |

## Memory and privacy controls

- **Tabs → Unload inactive tabs** closes inactive WebView2 controllers and retains their last addresses. Selecting an unloaded tab reloads it; in-page history, form state, media and active downloads may be lost. This is an explicit operator action, not an automatic memory guarantee.
- **Privacy → Save local history** and **Restore tabs at startup** are off by default. These options save bounded HTTP(S) addresses in `browser-state.txt` under the local app data directory. Browser-state records exclude loopback URLs (including Akṣaya search URLs), file paths and embedded credentials. State is saved via a temporary file and replacement. It is not encrypted.
- Bookmarks are saved only by explicit user action. The recent-tab list is memory-only; browsing history and restored URLs are persisted only when enabled. WebView2 itself maintains cookies, web storage, cache, and its own browser data independently of these options; this is not an incognito profile.
- **Privacy → Clear WebView2 browsing data** explicitly requests clearing profile data, clears Antarikṣa history, and disables session restoration. It retains bookmarks and the Akṣaya search index. Active pages may recreate site data.
- Search-memory options affect the local Rust/C/C++ search engine, not the WebView2 renderer. Akṣaya still uses an OS-assigned loopback port and never falls back to a hosted search provider.

## Build

Windows x64, Visual Studio Build Tools with C++, CMake, NuGet and stable Rust are required. The Actions workflow builds from the pinned Akṣaya commit `93b5e2472323526cb3c9f4f63f4570f5577faade`; see [the Akṣaya repository](https://github.com/muterornament/Ak-aya/tree/akshaya-search).

```powershell
nuget install Microsoft.Web.WebView2 -Version 1.0.2903.40 -OutputDirectory sdk
cmake -S . -B build -A x64 "-DWEBVIEW2_SDK=$PWD/sdk/Microsoft.Web.WebView2.1.0.2903.40"
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

For a standalone native reader build (no WebView2 SDK is needed):

```powershell
cmake -S . -B lite-build -A x64 -DANTARIKSA_COMPAT=OFF
cmake --build lite-build --config Release
ctest --test-dir lite-build -C Release --output-on-failure
```

The independent reader is bounded to one network worker and one displayed document, a 512 KiB response body, a 128 KiB extracted-text limit, 160 links, 64 outline headings and 64 in-memory history entries. It disables WinHTTP cookies, ambient authentication and automatic redirects; HTTP redirects are shown as links, with HTTPS-to-HTTP downgrade links blocked. It does not send subresource requests, execute scripts or offer site login/forms. It supports UTF-8 text, not full encoding sniffing. This is not a security-audited sandbox; limits are application buffers rather than a guaranteed process-wide memory ceiling.

For a complete package, the workflow also checks out and builds the search engine, generates the starter database using `tools/starter.rs`, checks its local API, stages files and publishes a preview release. The workflow also builds a native WebView2 rendering smoke test (HTML, CSS Grid, JavaScript-driven DOM mutation and SVG); it runs when the runtime is available. On Linux, the portable reader, console-serialization, navigation and state tests can be compiled using `c++ -std=c++17 -Isrc tests/navigation.cpp -o navigation-tests`; the Win32 GUI is currently Windows-only. Build state tests with `c++ -std=c++17 -Isrc tests/state.cpp -o state-tests`.

## Architecture and limitations

Antarikṣa's own UI and integration code are MIT-licensed. WebView2 is a separately licensed Microsoft runtime and SDK; the distribution includes the SDK loader DLL but not the runtime. The compatibility browser still needs WebView2 and Chromium renderer processes use additional memory beyond the Akṣaya benchmark. Lite is the independent native reader, not a standards-complete rendering engine; its HTML parser is a bounded subset, not a WHATWG-compliant DOM. The project has not yet undergone a browser security audit, accessibility audit, or live interactive rendering test on physical Windows hardware. Use this as an experimental preview, not a replacement for a security-hardened daily browser. Extension support, separate/ephemeral profiles, richer bookmark management, macOS/Linux builds and the independent rendering engine roadmap below are future work.

## Independent engine roadmap

The long-term objective is a WebView2-free standards browser, not a second browser skin.

1. **Implemented:** bounded HTML text parsing, entity decoding, link extraction, document navigation, native rendering, WinHTTP networking, source inspection and local search.
2. **Next:** robust streaming tokenizer and DOM tree, proper URL resolution and encoding handling, CSS selector/cascade and box-model layout with raster rendering.
3. **After that:** integrate an audited lightweight JavaScript implementation via a restricted DOM binding, event loop, timers, storage and network policies. No unsafe native bridges.
4. **Before everyday usage:** renderer process isolation, origin enforcement, content security policies, fuzzing, Web Platform Tests, accessibility and cross-platform builds.

No browser-wide RAM measurement or standards conformance claim is made until benchmarks and tests are collected. The portable reader tests and independent Windows build guard the new dependency boundary.

## License

MIT. See [LICENSE](LICENSE). Akṣaya and third-party dependencies retain their own license terms.
