# Blood migration track

Status: experimental evaluation only. Antarikṣa's Rust/Slint application and existing browser components remain the working implementation.

## Why Blood

Evaluate [Blood](https://github.com/anomalyco/blood) for isolated native components where its ownership model, native compilation and structured concurrency may reduce runtime overhead.

Blood is pre-alpha. Its ownership checker has known gaps, APIs can break before 1.0, and its cryptography/TLS are unaudited. It is not currently a drop-in stability upgrade over Rust.

## Do not rewrite the browser engine wholesale

A browser depends on a large and security-sensitive set of interoperating subsystems: HTML parsing, DOM, CSS parsing/cascade/layout, JavaScript execution, graphics, networking, storage, accessibility, sandboxing and web-platform compatibility. Replacing the application language does not supply these engines. Preserve existing implementations and port one well-defined leaf component at a time.

## Candidate order

1. Standalone URL/query utilities and text normalization.
2. Bounded browser-history and bookmark indexing helpers.
3. Reader extraction and plain-text processing with strict input/output limits.
4. Small deterministic developer-tool parsers.
5. Only after upstream packages and platform support are verified: isolated networking or rendering support.

Do not port JavaScript execution, HTML/CSS layout, process sandboxing, cryptography or TLS in the first migration phase.

## Required compatibility and safety gates

- Pin an exact Blood compiler release and package lock.
- Keep Rust fallback paths until parity tests pass.
- Test malformed and adversarial HTML, URL edge cases, Unicode, cancellation and resource exhaustion.
- Enforce limits on input bytes, DOM nodes, recursion/depth, output size and concurrent tasks.
- Do not execute page-provided code in a Blood host process. Preserve a separate, restricted JavaScript runtime/sandbox.
- Do not use Blood's unaudited crypto/TLS for browser security.
- Verify each OS/CPU target independently; upstream Windows support is experimental.
- Record optimized build RSS, CPU, latency, startup time and binary size against the same Rust baseline.

## Promotion policy

A component may move from experimental Blood to the default implementation only when:
1. Behavior matches the existing implementation and regression suite.
2. Fuzz/property tests and security review pass.
3. Supported platform builds and packaging pass.
4. Measured resource use improves without unacceptable regressions.
5. The fallback and rollback path are documented.

## References

- https://github.com/anomalyco/blood
- https://github.com/anomalyco/blood/blob/dev/README.md
- https://github.com/anomalyco/blood/blob/dev/AGENTS.md
