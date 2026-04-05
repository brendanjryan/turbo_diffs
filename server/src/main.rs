//! turbo_diffs server — a fast binary diff server for TypeScript files.
//!
//! # Usage
//!
//! ## HTTP Server Mode (default)
//!   cargo run
//! Starts an axum HTTP server (default port **3000**, override with `PORT`). Send POST /diff with JSON body
//! (up to 128 MiB): `{ "filename": "foo.ts", "old_content": "...", "new_content": "...", "theme_css": "..." }`.
//! Optional `theme_css` is UTF-8 stylesheet fragment (vars + `.td-*` rules) embedded in the binary header; omit to use the server default.
//! Response: `application/octet-stream` binary wire format plus a `Server-Timing`
//! header (`parse`, `diff`, `serialize`, `total` in milliseconds).
//!
//! ## Debug Dump Mode
//!   cargo run -- --dump
//! Reads binary wire format from stdin and prints human-readable output.

use axum::{
    extract::{DefaultBodyLimit, State},
    http::HeaderName,
    response::sse::{Event, KeepAlive, Sse},
    routing::{get, post},
    Router,
};
use base64::Engine;
use futures::stream::StreamExt;
use serde::Deserialize;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::broadcast;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{Any, CorsLayer};
use tower_http::decompression::RequestDecompressionLayer;
use turbo_diffs_server::cache::diff_cache::DiffResultCache;
use turbo_diffs_server::cache::store::TokenCache;
use turbo_diffs_server::diff::compute;
use turbo_diffs_server::parse::languages;
use turbo_diffs_server::wire::{debug, serialize, stream};

/// JSON request body for POST /diff
#[derive(Deserialize)]
struct DiffRequest {
    filename: String,
    old_content: String,
    new_content: String,
    /// Optional Shadow-DOM token theme (UTF-8). Empty / absent → `serialize::DEFAULT_WIRE_THEME_CSS`.
    #[serde(default)]
    theme_css: Option<String>,
}

/// Event broadcast when a diff is computed.
#[derive(Clone)]
#[allow(dead_code)]
struct DiffEvent {
    id: String,
    filename: String,
    data: Arc<Vec<u8>>,
}

/// Shared application state.
struct AppState {
    token_cache: TokenCache,
    diff_cache: DiffResultCache,
    events_tx: broadcast::Sender<DiffEvent>,
}

#[tokio::main]
async fn main() {
    // Check for --dump mode
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--dump") {
        run_dump_mode();
        return;
    }

    // Build the axum router with CORS for browser access
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any)
        .expose_headers([HeaderName::from_static("server-timing")]);

    // Token cache — stored in a temp dir, 10K entries hot cache
    let cache_dir = std::env::var("CACHE_DIR")
        .unwrap_or_else(|_| std::env::temp_dir().join("turbo_diffs_cache").to_string_lossy().into_owned());
    let token_cache = TokenCache::new(&cache_dir, 10_000);
    eprintln!("token cache at {cache_dir}");

    // Diff result cache — 50K entries in-memory
    let diff_cache = DiffResultCache::new(50_000);

    // Broadcast channel for SSE events (capacity 256 — lagging clients drop old events)
    let (events_tx, _) = broadcast::channel::<DiffEvent>(256);

    let state = Arc::new(AppState {
        token_cache,
        diff_cache,
        events_tx,
    });

    const MAX_BODY: usize = 128 * 1024 * 1024;

    let app = Router::new()
        .route("/diff", post(handle_diff))
        .route("/diff/{hash}", get(handle_diff_by_hash))
        .route("/events", get(sse_handler))
        .with_state(state)
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(RequestDecompressionLayer::new())  // Accept gzip-compressed request bodies
        .layer(CompressionLayer::new())           // Compress responses
        .layer(cors);

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3000);
    let addr = format!("0.0.0.0:{port}");

    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap_or_else(|e| {
        panic!(
            "failed to bind to {addr} ({e}). Is another process using this port? \
             Try PORT=3001 cargo run, or stop the existing turbo_diffs_server."
        )
    });

    eprintln!("turbo_diffs server listening on http://{addr}");

    axum::serve(listener, app)
        .await
        .expect("server error");
}

/// Handle POST /diff — parse both files, compute diff, return binary wire format.
///
/// Two-tier cache strategy:
/// 1. Fast path: hash the raw request body bytes (no JSON parsing) and check
///    the diff result cache. This handles repeated identical requests in ~20µs.
/// 2. Slow path: deserialize JSON, compute diff, cache the result.
async fn handle_diff(
    State(state): State<Arc<AppState>>,
    body: axum::body::Bytes,
) -> axum::http::Response<axum::body::Body> {
    let total_start = Instant::now();

    // --- Fast path: hash raw body bytes, skip JSON parsing on cache hit ---
    let body_hash = {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(&body);
        let result: [u8; 32] = h.finalize().into();
        result
    };

    if let Some(cached_data) = state.diff_cache.get(&body_hash) {
        let handler_us = total_start.elapsed().as_micros() as u32;
        let server_timing = format!(
            "cache;dur=hit, total;dur={:.3}",
            handler_us as f64 / 1000.0,
        );
        return stream::binary_response((*cached_data).clone(), Some(&server_timing));
    }

    // --- Slow path: parse JSON, compute diff ---
    let json_start = Instant::now();
    let req: DiffRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => {
            return axum::http::Response::builder()
                .status(axum::http::StatusCode::BAD_REQUEST)
                .body(axum::body::Body::from(format!("invalid JSON: {e}")))
                .unwrap();
        }
    };
    let json_us = json_start.elapsed().as_micros() as u32;

    let (language, lang_id) = match languages::language_for_extension(&req.filename) {
        Some(pair) => pair,
        None => {
            return axum::http::Response::builder()
                .status(axum::http::StatusCode::BAD_REQUEST)
                .body(axum::body::Body::from("unsupported file extension"))
                .unwrap();
        }
    };

    let old_content = req.old_content;
    let new_content = req.new_content;
    let filename = req.filename.clone();
    let lang_copy = language.clone();

    // Run the diff pipeline. For cached hits this is fast enough to run inline
    // on the async executor (~1ms). Cache misses will block briefly for tree-sitter
    // parsing, but this is acceptable for the first request per file.
    let pipeline_start = Instant::now();
    let (old_lines, new_lines, hunks) =
        compute::compute_diff_cached(&old_content, &new_content, &filename, lang_copy, &state.token_cache);
    let pipeline_us = pipeline_start.elapsed().as_micros() as u32;

    let theme_css = req
        .theme_css
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(serialize::DEFAULT_WIRE_THEME_CSS);

    let ser_start = Instant::now();
    let data = serialize::encode_response(
        lang_id,
        old_lines.len() as u16,
        new_lines.len() as u16,
        theme_css,
        &hunks,
        pipeline_us,
        0,
        total_start.elapsed().as_micros() as u32,
    );
    let ser_us = ser_start.elapsed().as_micros() as u32;
    let handler_us = total_start.elapsed().as_micros() as u32;

    // Store in diff result cache keyed by body hash (matches the fast-path lookup)
    let cached = state.diff_cache.put(body_hash, data.clone());

    // Broadcast to SSE subscribers (best effort — ignore if no receivers)
    let key_hex: String = body_hash.iter().map(|b| format!("{b:02x}")).collect();
    let _ = state.events_tx.send(DiffEvent {
        id: key_hex,
        filename,
        data: cached,
    });

    let server_timing = format!(
        "json;dur={:.3}, pipeline;dur={:.3}, serialize;dur={:.3}, total;dur={:.3}",
        json_us as f64 / 1000.0,
        pipeline_us as f64 / 1000.0,
        ser_us as f64 / 1000.0,
        handler_us as f64 / 1000.0,
    );

    stream::binary_response(data, Some(&server_timing))
}

/// GET /diff/:hash — retrieve a previously computed diff by its cache key.
///
/// The hash is the hex-encoded body hash from a prior POST /diff response's
/// SSE event ID. This avoids sending any file content — just a 64-char hex string.
/// Latency: ~5µs server-side.
async fn handle_diff_by_hash(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(hash_hex): axum::extract::Path<String>,
) -> axum::http::Response<axum::body::Body> {
    let total_start = Instant::now();

    // Parse hex string to [u8; 32]
    if hash_hex.len() != 64 {
        return axum::http::Response::builder()
            .status(axum::http::StatusCode::BAD_REQUEST)
            .body(axum::body::Body::from("hash must be 64 hex characters"))
            .unwrap();
    }

    let mut key = [0u8; 32];
    for i in 0..32 {
        key[i] = match u8::from_str_radix(&hash_hex[i * 2..i * 2 + 2], 16) {
            Ok(b) => b,
            Err(_) => {
                return axum::http::Response::builder()
                    .status(axum::http::StatusCode::BAD_REQUEST)
                    .body(axum::body::Body::from("invalid hex"))
                    .unwrap();
            }
        };
    }

    if let Some(cached_data) = state.diff_cache.get(&key) {
        let handler_us = total_start.elapsed().as_micros() as u32;
        let server_timing = format!("cache;dur=hit, total;dur={:.3}", handler_us as f64 / 1000.0);
        return stream::binary_response((*cached_data).clone(), Some(&server_timing));
    }

    axum::http::Response::builder()
        .status(axum::http::StatusCode::NOT_FOUND)
        .body(axum::body::Body::from("diff not in cache"))
        .unwrap()
}

/// SSE endpoint — streams diff events as they are computed.
///
/// Clients subscribe via `GET /events`. Each event contains the base64-encoded
/// binary wire format so the client can render diffs without a separate request.
async fn sse_handler(
    State(state): State<Arc<AppState>>,
) -> Sse<impl futures::stream::Stream<Item = Result<Event, Infallible>>> {
    let rx = state.events_tx.subscribe();
    let stream = tokio_stream::wrappers::BroadcastStream::new(rx)
        .filter_map(|msg| async {
            match msg {
                Ok(event) => {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&*event.data);
                    Some(Ok(Event::default()
                        .event("diff")
                        .id(event.id)
                        .data(b64)))
                }
                Err(_) => None,
            }
        });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// Debug dump mode: read binary from stdin and print human-readable output.
fn run_dump_mode() {
    use std::io::Read;
    let mut buf = Vec::new();
    std::io::stdin()
        .read_to_end(&mut buf)
        .expect("failed to read stdin");
    let output = debug::dump_binary(&buf);
    print!("{output}");
}
