# Turbo Diffs — Architecture

Server-streamed diff highlighting. Replaces client-side Shiki with a Rust server that parses, diffs, and tokenizes — the client just renders.

```
 Browser                              Server (Rust/axum)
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

- **Parsing**: `tree-sitter-highlight`
- **Diffing**: Line-level diff, then parallel O(n) inline diffs per changed line pair
- **Caching**: Body hash → diff result → per-file token cache (skips tree-sitter on hit)
- **Transport**: Binary wire format, gzip compression, push over SSE in order to reduce handshake timing

## Wire Format

Binary, little-endian, 4 message types:

| Tag | Message | Contents |
|-----|---------|----------|
| 0x01 | Header | lang, line counts, theme CSS |
| 0x02 | Hunk | del/add start + count |
| 0x03 | Line | side, line number, packed tokens, inline ranges |
| 0x04 | Done | timing µs |

Tokens pack into 1 byte: high nibble = type (0–9), low nibble = length (1–14, or escape to u16).

## Client

- **Decoder**: DataView binary parser, optional Web Worker pool
- **HAST builder**: Wire messages → elements compatible with `@pierre/diffs`
- **Lazy rendering**: Text first (`data-t` attrs), CSS classes promoted after paint
- **Themes**: 3 CSS layers (server base → preset → user overrides), instant switching via custom properties
- **SSE**: Receives pre-computed diffs pushed from server

## Repo Layout

| Path | What |
|------|------|
| `server/` | Rust: axum, diff pipeline, wire encoder, cache |
| `client/` | TypeScript: decode, HAST, themes, worker, SSE |
| `playground/` | Vite: side-by-side Shiki vs Turbo benchmark |
