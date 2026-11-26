//! Fixed web sites for daemon tests (embed-web DD2): every test serves these, never
//! `pernix_api::web::EMBEDDED`, so results do not depend on a built `web/dist` (R6.7).

use pernix_api::web::{Cache, File, Kind, Site};

pub const INDEX: &[u8] =
    b"<!doctype html><html><head><script type=\"module\" src=\"/assets/index-AbCd1234.js\"></script></head><body></body></html>";
/// 64 KiB identity body of the hashed script (R9.3 row).
pub static JS: [u8; 64 << 10] = [b'j'; 64 << 10];
/// Marker bytes standing in for the brotli and gzip forms; distinct so tests see which was sent.
pub const JS_BR: &[u8] = b"fixture-br-body";
pub const JS_GZ: &[u8] = b"fixture-gz-body-longer";
pub const CSS: &[u8] = b"body{margin:0}";
pub const THEME: &[u8] = b"document.documentElement.dataset.theme='light';";
pub const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfixture";

pub const JS_URL: &str = "/assets/index-AbCd1234.js";
pub const CSS_URL: &str = "/assets/index-AbCd1234.css";

const IMMUTABLE: Cache = Cache::Immutable;
const REVALIDATE: Cache = Cache::Revalidate;

const fn plain(
    url: &'static str,
    ctype: &'static str,
    cache: Cache,
    etag: &'static str,
    identity: &'static [u8],
) -> File {
    File {
        url,
        ctype,
        cache,
        etag,
        etag_br: etag,
        etag_gz: etag,
        identity,
        br: None,
        gz: None,
    }
}

/// Sorted by url, as `build.rs` writes `EMBEDDED`.
pub static FIXTURE: Site = Site {
    kind: Kind::App,
    files: &[
        plain(
            "/agents/claude.png",
            "image/png",
            REVALIDATE,
            "\"png0\"",
            PNG,
        ),
        plain(
            CSS_URL,
            "text/css; charset=utf-8",
            IMMUTABLE,
            "\"css0\"",
            CSS,
        ),
        File {
            url: JS_URL,
            ctype: "text/javascript; charset=utf-8",
            cache: IMMUTABLE,
            etag: "\"js0\"",
            etag_br: "\"js0-br\"",
            etag_gz: "\"js0-gz\"",
            identity: &JS,
            br: Some(JS_BR),
            gz: Some(JS_GZ),
        },
        plain(
            "/index.html",
            "text/html; charset=utf-8",
            REVALIDATE,
            "\"idx0\"",
            INDEX,
        ),
        plain(
            "/theme-boot.js",
            "text/javascript; charset=utf-8",
            REVALIDATE,
            "\"theme0\"",
            THEME,
        ),
    ],
};

/// What a build without `web/dist` embeds.
pub static PLACEHOLDER: Site = Site {
    kind: Kind::Placeholder(include_bytes!("../../../pernix-api/src/placeholder.html")),
    files: &[],
};

pub fn placeholder() -> &'static Site {
    &PLACEHOLDER
}
