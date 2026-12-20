# Antarikṣa

**An independent browser shell for the Akṣaya ecosystem.**

Antarikṣa is an original native C++17 Windows browser prototype (v0.2.0). It uses the installed Microsoft Evergreen WebView2 Runtime (Chromium-based) to render real websites, rather than pretending to implement a web standards engine from scratch. Akṣaya is the default search engine, running locally as a separate Rust/C/C++ child process on an OS-assigned loopback port.

## Download and test

[Windows x64 preview release](https://github.com/muterornament/Antarik-a/releases/tag/v0.2.0-preview) · [Builds and artifacts](https://github.com/muterornament/Antarik-a/actions/workflows/build.yml)

1. Download the Windows x64 ZIP and optionally verify its SHA-256 against `SHA256SUMS.txt`.
2. Extract **all** files into the same folder, not just the EXE.
3. Ensure the [Evergreen WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/#download-section) is installed (commonly preinstalled on Windows 11). The runtime is Microsoft's component, not part of this project's MIT source.
4. Open `Antariksa.exe`. If Windows displays an unknown-publisher prompt, verify the downloaded file and its checksum; this preview is unsigned.
5. Type `HTML`, `Rust`, or `Akṣaya` in the address bar and press Enter. Search queries stay on the bundled local engine; full web addresses load through WebView2.
6. Select **Open file** and open the included `web-test.html`. Click its JavaScript button; then press **F12** and inspect DOM, console, scripts, network and CSS.
7. To expand the sample index, navigate to a public website, click **Index** and confirm. The crawler defaults to 12 pages and the ultra memory profile; the Akṣaya menu lets you choose 12/50/100 pages and ultra/low/balanced. It obeys same-origin and robots rules.

The starter database contains eight explicitly labeled, original project/documentation summaries, not an internet-sized corpus or a live search feed. No third-party search provider fallback is configured. Browser and search data live under `%LOCALAPPDATA%\Antariksa`. On first launch, the starter database is copied only when no existing index is present.

## Features

- Native Win32 toolbar, tab strip and window; maximum 12 tabs to avoid unlimited renderer creation.
- Address bar with HTTP(S) URL recognition, UTF-8 percent-encoded queries, back, forward, reload and home.
- Actual HTML5, CSS and JavaScript rendering, SVG, cookies, local storage, and other WebView2-supported web APIs.
- Local HTML file opening, built-in context menu, WebView2 download handling, developer tools and user-initiated popup tabs.
- Embedded Akṣaya Search v0.4.0 server and explicit user-controlled bounded site indexing.
- Native bookmarks (up to 100), opt-in local history (up to 200 URLs), recently closed tabs, and opt-in lazy session restoration. Background tabs can be unloaded manually, then reloaded on selection.
- Native zoom, WebView2 downloads dialog, clear browsing data, and stable browser menus.
- Configurable Akṣaya memory profiles, crawl limits, search restart/status, crawl cancellation and crawl statistics.
- Explicit search prefix `? ` forces query routing even for text that resembles an address. No search-provider fallback.
- Browser permission requests denied in this baseline; no host objects or webpage-to-native WebView2 messaging. Unrecognized top-level URL schemes are blocked.
- Search/crawl child processes are owned by a Windows Job Object and terminated when Antarikṣa exits.

| Shortcut | Action |
|---|---|
| Ctrl+L | Focus address bar |
| Ctrl+T / Ctrl+W | New / close tab |
| Ctrl+R or F5 | Reload |
| Alt+Left / Alt+Right | Back / forward |
| Ctrl+O | Open file |
| F12 | Developer tools |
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

Windows x64, Visual Studio Build Tools with C++, CMake, NuGet and stable Rust are required. The Actions workflow builds from the pinned Akṣaya commit `b67dde7f1049887d5580c9a0f772743456063556`; see [the Akṣaya repository](https://github.com/muterornament/Ak-aya/tree/akshaya-search).

```powershell
nuget install Microsoft.Web.WebView2 -Version 1.0.2903.40 -OutputDirectory sdk
cmake -S . -B build -A x64 "-DWEBVIEW2_SDK=$PWD/sdk/Microsoft.Web.WebView2.1.0.2903.40"
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

For a complete package, the workflow also checks out and builds the search engine, generates the starter database using `tools/starter.rs`, checks its local API, stages files and publishes a preview release. The workflow also builds a native WebView2 rendering smoke test (HTML, CSS Grid, JavaScript-driven DOM mutation and SVG); it runs when the runtime is available. On Linux, the portable navigation and state tests can be compiled using `c++ -std=c++17 -Isrc tests/navigation.cpp -o navigation-tests`; the Win32 GUI is currently Windows-only. Build state tests with `c++ -std=c++17 -Isrc tests/state.cpp -o state-tests`.

## Architecture and limitations

Antarikṣa's own UI and integration code are MIT-licensed. WebView2 is a separately licensed Microsoft runtime and SDK; the distribution includes the SDK loader DLL but not the runtime. The browser is not an independent standards engine, cannot run without WebView2, and Chromium renderer processes use additional memory beyond the Akṣaya benchmark. The project has not yet undergone a browser security audit, accessibility audit, or live interactive rendering test on physical Windows hardware. Use this as an experimental preview, not a replacement for a security-hardened daily browser. Extension support, separate/ephemeral profiles, richer bookmark management, macOS/Linux builds and independent rendering engine research are future work.

## License

MIT. See [LICENSE](LICENSE). Akṣaya and third-party dependencies retain their own license terms.
