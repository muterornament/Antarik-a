# Blood-native Antariksa migration

Status: phase 0 scaffold; Rust/Slint remains the working desktop release.

The target is a Blood-native browser and desktop application. Replacing the implementation language does not automatically provide a browser engine, graphics stack, accessibility tree, process sandbox or standards compatibility.

## Target architecture

- blood/antariksa-core: deterministic resource budgets and browser request limits.
- Future document package: HTML token/tree projection and bounded document model.
- Future layout package: CSS cascade, layout and display-list stages.
- Future network package: HTTP client after TLS/security review.
- Future shell package: native desktop UI after platform/accessibility evaluation.
- V8-Blood: isolated JavaScript worker initially, not an in-process embedder.

## Initial vertical slice

blood/antariksa-core is a pure Blood library with no networking, file-system, crypto or UI capabilities. It defines explicit byte, node, depth, tab and script-execution budgets. The caller owns the policy values; there is no implicit global state.

Run from the package directory: blood check, blood test, blood lint.

## V8-Blood: initial integration boundary

V8-Blood documents a Blood implementation of a substantial JavaScript engine subset, but explicitly says it is experimental, unaudited and missing Intl, WebAssembly, debugger, snapshots, the public V8 API and non-x64 code generation. It cannot currently be linked as a conventional browser engine library.

First integration must be an opt-in d8 subprocess with a versioned JSON-lines request/response protocol; no filesystem, network, process, cookie or workspace host bindings; hard execution timeout and output cap; process isolation from the browser UI and renderer; kill/restart on timeout, malformed output or crash; page-script execution disabled by default until OS sandboxing and adversarial tests pass.

Do not use Blood unaudited TLS/cryptography for browser transport. Keep the existing TLS implementation until a separate review approves a replacement.

## Migration sequence

1. Resource-budget contracts and tests (this phase).
2. URL parsing/canonicalization and query-string utilities.
3. HTML token/tree projection with parser differential tests.
4. CSS tokenization, selector matching, cascade and layout as separate stages.
5. Display-list generation and deterministic software-renderer interface.
6. Browser navigation and networking behind strict request/response limits.
7. V8-Blood worker experiment and ECMAScript compatibility tests.
8. Native UI, accessibility, input, clipboard and platform packaging.
9. Remove Rust only after every feature has a Blood implementation and all promotion gates pass.

## Promotion gates

- Golden behavior parity against the Rust baseline.
- Fuzzing and malformed-input tests for parsers and URL handling.
- Resource exhaustion, cancellation and crash-recovery tests.
- Browser security review, including process sandbox boundaries.
- Linux, Windows and macOS build/package checks for every supported target.
- Repeatable CPU, memory, startup, navigation and binary-size benchmarks.
- A tested rollback path and documented data compatibility.

Blood is pre-alpha and its ownership checker has known gaps. Keep Rust as the stable fallback until the Blood vertical slice is independently validated.
