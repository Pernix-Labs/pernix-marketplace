//! Security headers on every UI response (R5.10).

use axum::http::HeaderMap;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, HeaderValue, REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS,
    X_FRAME_OPTIONS,
};

/// CSP, nosniff, Referrer-Policy, X-Frame-Options, Cache-Control.
pub fn apply(headers: &mut HeaderMap) {
    // blob: images only: a text field shows and opens its attached images from the file in the browser.
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'self'; img-src 'self' blob:"),
    );
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    // A response with its own policy keeps it (`web::serve`: immutable assets, no-cache shell).
    headers
        .entry(CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_all_and_keeps_route_cache_policy() {
        let mut h = HeaderMap::new();
        apply(&mut h);
        assert_eq!(
            h[CONTENT_SECURITY_POLICY],
            "default-src 'self'; img-src 'self' blob:"
        );
        assert_eq!(h[X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(h[REFERRER_POLICY], "no-referrer");
        assert_eq!(h[X_FRAME_OPTIONS], "DENY");
        assert_eq!(h[CACHE_CONTROL], "no-store");
        let mut h = HeaderMap::new();
        h.insert(CACHE_CONTROL, HeaderValue::from_static("max-age=60"));
        apply(&mut h);
        assert_eq!(h[CACHE_CONTROL], "max-age=60");
    }
}
