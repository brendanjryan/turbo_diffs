//! Helpers for chunked HTTP streaming.
//!
//! Currently provides a simple wrapper that converts our encoded binary
//! into an axum-compatible response body. In the future this could support
//! streaming chunks as they're computed.

use axum::body::Body;
use axum::http::{header, HeaderName, HeaderValue, Response, StatusCode};

const SERVER_TIMING: HeaderName = HeaderName::from_static("server-timing");

/// Build an HTTP response with the binary wire format data.
///
/// Sets Content-Type to application/octet-stream so the client knows
/// to parse the binary protocol rather than expecting JSON.
pub fn binary_response(data: Vec<u8>, server_timing: Option<&str>) -> Response<Body> {
    let mut res = Response::builder()
        .status(StatusCode::OK)
        .header(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        );

    if let Some(st) = server_timing {
        if let Ok(value) = HeaderValue::try_from(st) {
            res = res.header(SERVER_TIMING, value);
        }
    }

    res.body(Body::from(data)).expect("failed to build response")
}
