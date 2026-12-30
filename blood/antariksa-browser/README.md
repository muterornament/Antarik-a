# Antarikṣa Blood Browser Preview

A native desktop browser-workspace prototype built with Blood and Blood's native UI package.

## Interface in this build

- Browser chrome with a tab strip, active-tab styling, navigation controls and route display.
- Up to four independent preview tabs with tab switching and new-tab actions.
- Workspace sidebar with Browse, Bookmarks, History, Downloads and Settings sections.
- Start workspace with shortcuts to Search, Offline Reader and Engine Lab.
- Bookmarks and session-history panels, including basic counter actions.
- Private-session indicator and toggle.
- Page zoom controls and status bar.
- Responsive dark workspace layout using native Blood UI components.

## Install on Windows

1. Extract the release ZIP.
2. Open PowerShell in the extracted folder.
3. Run:

       powershell -ExecutionPolicy Bypass -File .\install.ps1

4. Launch **Antarikṣa Blood Preview** from the Start Menu.

To remove it, run:

       powershell -ExecutionPolicy Bypass -File .\uninstall.ps1

You can also run `Antariksa.exe` directly without installing it.

## Important limitations

This is a substantially expanded native interface prototype, **not yet a functioning web browser**. The route display is not an editable address bar. Tabs and library counters are in-memory UI state only; they are not persisted. The interface does not yet fetch remote URLs, render arbitrary HTML/CSS, execute page JavaScript, download files or provide real browser history/bookmark storage.

The engine roadmap remains staged: URL parsing and navigation policy, HTML tokenization and DOM, CSS cascade/layout, reviewed network transport and resource cache, then an isolated V8-Blood execution worker. Remote scripts remain disabled until the execution worker has a defensible sandbox and resource limits.

## Build on Windows

Install Blood 0.0.26 Windows x86-64 and Visual Studio Build Tools with the C++ workload, Windows SDK, Clang and lld-link. Windows support and the Blood native UI backend are experimental.

From this directory:

    blood pkg update
    blood check antariksa.browser.main
    blood test antariksa.browser.main
    blood lint antariksa.browser.main
    blood build antariksa.browser.main -o Antariksa.exe
    .\Antariksa.exe

The GitHub Actions workflow validates the package, builds the executable and uploads a ZIP containing the executable, installer and uninstaller.
