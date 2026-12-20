# Antarikṣa

**An independent browser shell for the Akṣaya ecosystem.**

Antarikṣa is an original native C++17 Windows browser prototype. It uses the installed Microsoft Evergreen WebView2 Runtime (Chromium-based) to render real websites, rather than pretending to implement a web standards engine from scratch. Akṣaya is the default search engine, running locally as a separate Rust/C/C++ child process on an OS-assigned loopback port.

## Download and test

[Windows x64 preview release](https://github.com/muterornament/Antarik-a/releases/tag/v0.1.0-preview) · [Builds and artifacts](https://github.com/muterornament/Antarik-a/actions/workflows/build.yml)

1. Download the Windows x64 ZIP and optionally verify its SHA-256 against `SHA256SUMS.txt`.
2. Extract **all** files into the same folder, not just the EXE.
3. Ensure the [Evergreen WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/#download-section) is installed (commonly preinstalled on Windows 11). The runtime is Microsoft's component, not part of this project's MIT source.
4. Open `Antariksa.exe`. If Windows displays an unknown-publisher prompt, verify the downloaded file and its checksum; this preview is unsigned.
5. Type `HTML`, `Rust`, or `Akṣaya` in the address bar and press Enter. Search queries stay on the bundled local engine; full web addresses load through WebView2.
6. Select **Open file** and open the included `web-test.html`. Click its JavaScript button; then press **F12** and inspect DOM, console, scripts, network and CSS.
7. To expand the sample index, navigate to a public website, click **Index** and confirm. The crawler requests up to 12 pages, obeys its same-origin and robots rules, and runs with the ultra memory profile.

The starter database contains eight explicitly labeled, original project/documentation summaries, not an internet-sized corpus or a live search feed. No third-party search provider fallback is configured. Browser and search data live under `%LOCALAPPDATA%\Antariksa`. On first launch, the starter database is copied only when no existing index is present.

## Features

- Native Win32 toolbar, tab strip and window; maximum 12 tabs to avoid unlimited renderer creation.
- Address bar with HTTP(S) URL recognition, UTF-8 percent-encoded queries, back, forward, reload and home.
- Actual HTML5, CSS and JavaScript rendering, SVG, cookies, local storage, and other WebView2-supported web APIs.
- Local HTML file opening, built-in context menu, WebView2 download handling, developer tools and user-initiated popup tabs.
- Embedded Akṣaya Search v0.4.0 server and explicit user-controlled bounded site indexing.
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

## Build

Windows x64, Visual Studio Build Tools with C++, CMake, NuGet and stable Rust are required. The Actions workflow builds from the pinned Akṣaya commit `b67dde7f1049887d5580c9a0f772743456063556`; see [the Akṣaya repository](https://github.com/muterornament/Ak-aya/tree/akshaya-search).

```powershell
nuget install Microsoft.Web.WebView2 -Version 1.0.2903.40 -OutputDirectory sdk
cmake -S . -B build -A x64 "-DWEBVIEW2_SDK=$PWD/sdk/Microsoft.Web.WebView2.1.0.2903.40"
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

For a complete package, the workflow also checks out and builds the search engine, generates the starter database using `tools/starter.rs`, checks its local API, stages files and publishes a preview release. On Linux, the portable navigation test can be compiled using `c++ -std=c++17 -Isrc tests/navigation.cpp -o navigation-tests`; the Win32 GUI is currently Windows-only.

## Architecture and limitations

Antarikṣa's own UI and integration code are MIT-licensed. WebView2 is a separately licensed Microsoft runtime and SDK; the distribution includes the SDK loader DLL but not the runtime. The browser is not an independent standards engine, cannot run without WebView2, and Chromium renderer processes use additional memory beyond the Akṣaya benchmark. The project has not yet undergone a browser security audit, accessibility audit, or live interactive rendering test on physical Windows hardware. Use this as an experimental preview, not a replacement for a security-hardened daily browser. Extension support, user profiles, bookmark UI, history UI, privacy controls, macOS/Linux builds and independent rendering engine research are future work.

## License

MIT. See [LICENSE](LICENSE). Akṣaya and third-party dependencies retain their own license terms.
