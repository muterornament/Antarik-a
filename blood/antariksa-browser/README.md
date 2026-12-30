# Antariksa Blood Browser Preview

This is the first installable native UI preview built with Blood and Blood's native UI package.

## Current scope

- Native desktop window rendered through Blood pkg/ui.
- Browser-style toolbar, tab counter, route display and collapsible library rail.
- Four navigable local preview routes.
- Reload interaction counter.
- Dark, compact workspace styling.

## Important limitation

This is an installable UI preview, not yet a functioning web browser. It does not fetch remote URLs, render arbitrary HTML/CSS, execute JavaScript, persist tabs or bookmarks, or provide network access. The route bar is intentionally a preview label, not an address input. The UI clearly indicates that the browser engine is not connected.

The next stages are Blood URL parsing, HTML tokenization/DOM, CSS cascade/layout, a network stack reviewed independently, and an isolated V8-Blood worker. Page JavaScript stays disabled until the worker can be sandboxed and resource-limited.

## Build on Windows

Install the Blood 0.0.26 Windows x86-64 release and Visual Studio Build Tools with the C++ workload, Windows SDK, Clang and lld-link. Windows support and the Blood native UI backend are experimental.

From this directory:

    blood pkg update
    blood build antariksa.browser.main -o Antariksa.exe
    .\Antariksa.exe

The GitHub Actions workflow builds the executable and packages it with this README into a ZIP artifact. It does not claim browser-engine functionality.
