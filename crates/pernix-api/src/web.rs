//! The web app built into `pernixd`: a compile-time table of `web/dist` from `build.rs` (embed-web C3).

use axum::body::Body;
use axum::http::header::{
    ACCEPT_ENCODING, CACHE_CONTROL, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, ETAG,
    IF_NONE_MATCH, VARY,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use pernix_model::wire::WebState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cache {
    /// `public, max-age=31536000, immutable`: hashed `/assets/` files.
    Immutable,
    /// `no-cache`: the shell and root files.
    Revalidate,
}

#[derive(Debug)]
pub enum Kind {
    App,
    /// Built without `web/dist`: the placeholder page bytes.
    Placeholder(&'static [u8]),
}

#[derive(Debug)]
pub struct File {
    pub url: &'static str,
    pub ctype: &'static str,
    pub cache: Cache,
    pub etag: &'static str,
    pub etag_br: &'static str,
    pub etag_gz: &'static str,
    pub identity: &'static [u8],
    pub br: Option<&'static [u8]>,
    pub gz: Option<&'static [u8]>,
}

#[derive(Debug)]
pub struct Site {
    pub kind: Kind,
    /// Sorted by `url`.
    pub files: &'static [File],
}

include!(concat!(env!("OUT_DIR"), "/web.rs"));

impl Site {
    pub fn state(&self) -> WebState {
        match self.kind {
            Kind::App => WebState::Embedded,
            Kind::Placeholder(_) => WebState::Placeholder,
        }
    }

    fn file(&self, url: &str) -> Option<&File> {
        let i = self.files.binary_search_by(|f| f.url.cmp(url)).ok()?;
        Some(&self.files[i])
    }
}

/// `/healthz`, `/api` or `/api/...`: routed only by the API router (R2.1).
pub fn is_api(path: &str) -> bool {
    path == "/healthz" || path == "/api" || path.starts_with("/api/")
}

/// Last segment has a `.` or the path is under `/assets/`; every other path gets the shell (R2.2).
pub fn is_asset(path: &str) -> bool {
    path.starts_with("/assets/") || path.rsplit('/').next().is_some_and(|s| s.contains('.'))
}

/// Answers a UI `GET`/`HEAD` for a non-API `path` (raw, query split off) from `site` (C3).
pub fn serve(site: &Site, path: &str, h: &HeaderMap, head: bool) -> Response {
    let asset = is_asset(path);
    if let Kind::Placeholder(page) = site.kind {
        if asset {
            return StatusCode::NOT_FOUND.into_response();
        }
        let mut r = body(page, head);
        *r.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
        let hs = r.headers_mut();
        hs.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
        hs.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        hs.insert(CONTENT_LENGTH, HeaderValue::from(page.len()));
        return r;
    }
    let Some(f) = site.file(if asset { path } else { "/index.html" }) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let accept = h.get(ACCEPT_ENCODING).map(HeaderValue::as_bytes);
    let (bytes, etag, enc) = match coding(accept, f.br.is_some(), f.gz.is_some()) {
        Coding::Br => f.br.map(|b| (b, f.etag_br, Some("br"))),
        Coding::Gzip => f.gz.map(|b| (b, f.etag_gz, Some("gzip"))),
        Coding::Identity => None,
    }
    .unwrap_or((f.identity, f.etag, None));
    let cache = HeaderValue::from_static(match f.cache {
        Cache::Immutable => "public, max-age=31536000, immutable",
        Cache::Revalidate => "no-cache",
    });
    let inm = h.get(IF_NONE_MATCH).map(HeaderValue::as_bytes);
    let fresh = not_modified(inm, etag);
    let mut r = if fresh {
        let mut r = Response::new(Body::empty());
        *r.status_mut() = StatusCode::NOT_MODIFIED;
        r
    } else {
        body(bytes, head)
    };
    let hs = r.headers_mut();
    hs.insert(ETAG, HeaderValue::from_static(etag));
    hs.insert(CACHE_CONTROL, cache);
    if f.br.is_some() || f.gz.is_some() {
        hs.insert(VARY, HeaderValue::from_static("Accept-Encoding"));
    }
    if !fresh {
        hs.insert(CONTENT_TYPE, HeaderValue::from_static(f.ctype));
        hs.insert(CONTENT_LENGTH, HeaderValue::from(bytes.len()));
        if let Some(e) = enc {
            hs.insert(CONTENT_ENCODING, HeaderValue::from_static(e));
        }
    }
    r
}

/// Static bytes without a copy (R9.3); `HEAD` gets an explicit empty body.
fn body(bytes: &'static [u8], head: bool) -> Response {
    Response::new(if head {
        Body::empty()
    } else {
        Body::from(Bytes::from_static(bytes))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Coding {
    Br,
    Gzip,
    Identity,
}

/// Fixed preference br > gzip > identity among accepted codings the file has; only `q=0`
/// excludes, `*` stands for codings not named (R4.2, DD5).
fn coding(accept: Option<&[u8]>, has_br: bool, has_gz: bool) -> Coding {
    let (mut br, mut gz, mut star) = (None, None, None);
    for tok in accept.unwrap_or_default().split(|&b| b == b',') {
        let mut parts = tok.split(|&b| b == b';');
        let name = parts.next().unwrap_or_default().trim_ascii();
        let zero = parts.any(|p| {
            let p = p.trim_ascii();
            p.len() > 2
                && p[..2].eq_ignore_ascii_case(b"q=")
                && matches!(&p[2..], b"0" | b"0." | b"0.0" | b"0.00" | b"0.000")
        });
        let slot = if name.eq_ignore_ascii_case(b"br") {
            &mut br
        } else if name.eq_ignore_ascii_case(b"gzip") {
            &mut gz
        } else if name == b"*" {
            &mut star
        } else {
            continue;
        };
        *slot = Some(!zero);
    }
    let ok = |c: Option<bool>| c.or(star).unwrap_or(false);
    if has_br && ok(br) {
        Coding::Br
    } else if has_gz && ok(gz) {
        Coding::Gzip
    } else {
        Coding::Identity
    }
}

/// `If-None-Match` list (weak comparison: `W/` stripped) holds `tag` or `*` (R3.4).
fn not_modified(inm: Option<&[u8]>, tag: &str) -> bool {
    inm.unwrap_or_default().split(|&b| b == b',').any(|t| {
        let t = t.trim_ascii();
        let t = t.strip_prefix(b"W/").unwrap_or(t);
        t == b"*" || t == tag.as_bytes()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn file(url: &'static str) -> File {
        File {
            url,
            ctype: "text/plain; charset=utf-8",
            cache: Cache::Revalidate,
            etag: "\"0\"",
            etag_br: "\"0-br\"",
            etag_gz: "\"0-gz\"",
            identity: b"",
            br: None,
            gz: None,
        }
    }

    static SITE: Site = Site {
        kind: Kind::App,
        files: &[
            file("/assets/a-12345678.js"),
            file("/index.html"),
            file("/theme-boot.js"),
        ],
    };

    #[test]
    fn file_lookup_hit_and_miss() {
        for url in ["/assets/a-12345678.js", "/index.html", "/theme-boot.js"] {
            assert_eq!(SITE.file(url).map(|f| f.url), Some(url));
        }
        for url in ["/", "/index.htm", "/assets/", "/zzz", "index.html"] {
            assert!(SITE.file(url).is_none(), "{url}");
        }
    }

    #[test]
    fn is_api_table() {
        for p in ["/healthz", "/api", "/api/", "/api/nope", "/api/events"] {
            assert!(is_api(p), "{p}");
        }
        for p in [
            "/",
            "/apix",
            "/healthz/",
            "/healthzx",
            "/board",
            "/assets/api.js",
        ] {
            assert!(!is_api(p), "{p}");
        }
    }

    #[test]
    fn is_asset_table() {
        for p in [
            "/assets/",
            "/assets/x",
            "/index.html",
            "/theme-boot.js",
            "/agents/claude.png",
            "/.vite/manifest.json",
            "/%2e%2e/index.html",
        ] {
            assert!(is_asset(p), "{p}");
        }
        for p in [
            "/",
            "/open",
            "/board",
            "/board/",
            "/items/it_0123456789/threads",
        ] {
            assert!(!is_asset(p), "{p}");
        }
    }

    #[test]
    fn coding_table() {
        use Coding::{Br, Gzip, Identity};
        let rows: [(Option<&str>, Coding); 12] = [
            (Some("br"), Br),
            (Some("gzip"), Gzip),
            (Some("gzip, br"), Br),
            (Some("br;q=0, gzip"), Gzip),
            (Some("br; q=0.000, gzip;q=0.5"), Gzip),
            (Some("*"), Br),
            (Some("*;q=0"), Identity),
            (Some("*;q=0, gzip"), Gzip),
            (Some("identity"), Identity),
            (Some(""), Identity),
            (Some("BR, GZIP"), Br),
            (None, Identity),
        ];
        for (a, want) in rows {
            assert_eq!(coding(a.map(str::as_bytes), true, true), want, "{a:?}");
        }
        assert_eq!(coding(Some(b"br, gzip"), false, true), Gzip, "br absent");
        assert_eq!(coding(Some(b"br, gzip"), false, false), Identity);
        assert_eq!(coding(Some(b"br"), false, true), Identity);
        assert_eq!(coding(Some(b"br;q=0.5"), true, true), Br, "weights ignored");
    }

    #[test]
    fn not_modified_table() {
        let tag = "\"abc\"";
        for inm in ["\"abc\"", "\"x\", \"abc\"", "W/\"abc\"", "*", " \"abc\" "] {
            assert!(not_modified(Some(inm.as_bytes()), tag), "{inm}");
        }
        for inm in ["\"abd\"", "abc", "\"abc-br\"", ""] {
            assert!(!not_modified(Some(inm.as_bytes()), tag), "{inm}");
        }
        assert!(!not_modified(None, tag));
    }
}
