# Turbo Diffs

Server-streamed diff highlighting that replaces client-side Shiki. The server parses, diffs, and tokenizes; the client just renders.

```
 Browser                              Server (Rust)
┌────────────────────────┐           ┌──────────────────────────┐
│                        │           │                          │
│  POST /diff {content}  │──────────▶│  3-tier cache            │
│  GET  /diff/{hash}     │──────────▶│  tree-sitter-highlight   │
│  GET  /events (SSE)    │◀──────────│  line + inline diff      │
│                        │           │  binary wire format      │
│  Decode → HAST → DOM   │           │                          │
└────────────────────────┘           └──────────────────────────┘
```

## Server

**Parsing** — `tree-sitter-highlight` with official `highlights.scm` queries. Same highlighter as Neovim/Zed. No manual token maps.

**Diffing** — Line-level Myers diff, then O(n) prefix/suffix inline diff per changed line (word-level fallback for complex edits). Inline diffs run in parallel via Rayon.

**Caching** — Three tiers:
1. Body hash → cached wire bytes (1µs, skips everything)
2. Diff result cache → same file pair seen before
3. Token cache → per-file parsed tokens, skips tree-sitter on hit

**Endpoints** — `POST /diff` (standard), `GET /diff/{hash}` (zero-body lookup), `GET /events` (SSE push).

**Transport** — gzip/zstd response compression, gzip request decompression.

## Wire Format

Binary, little-endian. Four message types:

```
0x01  Header    lang, line counts, theme CSS
0x02  Hunk      del/add start + count
0x03  Line      side, line number, packed tokens, inline ranges
0x04  Done      timing (parse/diff/total µs)
```

Tokens pack into 1 byte: high nibble = type (0-9), low nibble = char length (1-14). Lengths ≥15 escape to a u16.

10 token types: `plain kw str cmt fn type num op punct var`

## Client

**Wire decoder** — DataView-based binary parser. Optional Web Worker pool for off-main-thread decoding.

**HAST builder** — Converts wire messages to HAST elements compatible with `@pierre/diffs`. Supports lazy mode: renders text first (`data-t` attrs), promotes to CSS classes after paint.

**Themes** — Three CSS `@layer`s: server-sent base → named preset (GitHub, One Dark, Monokai) → user overrides. All colors are CSS custom properties; theme switching is instant with no DOM mutation.

**SSE client** — Subscribes to `GET /events` for server-pushed diffs.

## Playground

Side-by-side Shiki vs Turbo benchmark. Three TypeScript examples. Measures time-to-first-highlight and time-to-final-highlight.

## Performance (cached, release build)

| Scenario | Server | HTTP round-trip |
|----------|--------|-----------------|
| Simple diff (20 lines) | 7µs | 1.1ms |
| 500 lines, 167 changes | 300µs | 2ms |
| 2700 lines, 90 changes | 670µs | — |
| GET by hash | 1µs | 1.5ms |
