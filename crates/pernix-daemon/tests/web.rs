//! Embedded web app on the UI listener (embed-web R1-R6): served from `support::web::FIXTURE`
//! or `PLACEHOLDER`, never from a built `web/dist`, except the one `EMBEDDED` test (R6.7).

mod support;

use std::time::Duration;

use bytes::Bytes;
use serde_json::Value;
use support::web::{CSS, CSS_URL, INDEX, JS, JS_BR, JS_GZ, JS_URL, PNG, THEME};
use support::world::{human, seed_session};
use support::{Client, Daemon, Reply};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

const SHELL_PATHS: [&str; 7] = [
    "/",
    "/open",
    "/board",
    "/items/it_0123456789/threads",
    "/no-such-page",
    "/board/",
    "/board?x=1",
];

const MISSING: [&str; 7] = [
    "/assets/nope-12345678.js",
    "/assets/",
    "/assets/index-AbCd1234.js.br",
    "/.vite/manifest.json",
    "/assets/../index.html",
    "/%2e%2e/index.html",
    "/x.png",
];

fn header<'a>(r: &'a Reply, name: &str) -> Option<&'a str> {
    r.headers
        .get(name)
        .map(|v| v.to_str().expect("ascii header"))
}

fn route_404(r: &Reply) -> bool {
    r.status == 404
        && serde_json::from_slice::<Value>(&r.body)
            .is_ok_and(|v| v["detail"]["not-found"]["id"] == "route")
}

/// `headers.rs` set of R5.1, with `img-src 'self' blob:` added to the CSP for thumbnails of files in the browser.
fn secure(r: &Reply, what: &str) {
    assert_eq!(
        header(r, "content-security-policy"),
        Some("default-src 'self'; img-src 'self' blob:"),
        "{what}"
    );
    assert_eq!(
        header(r, "x-content-type-options"),
        Some("nosniff"),
        "{what}"
    );
    assert_eq!(header(r, "referrer-policy"), Some("no-referrer"), "{what}");
    assert_eq!(header(r, "x-frame-options"), Some("DENY"), "{what}");
}

fn enc(c: &Client, accept: &str) -> Client {
    c.clone().header("accept-encoding", accept)
}

#[tokio::test(flavor = "current_thread")]
async fn ui_shell_and_assets_cli_and_methods() {
    let mut d = Daemon::new("web-ui");
    d.start();
    let ui = d.ui();

    // R1.1, R1.4, R2.3: every shell path, no cookie, gets index.html.
    for p in SHELL_PATHS {
        let r = ui.get(p).await;
        assert_eq!(r.status, 200, "{p}");
        assert_eq!(r.body.as_ref(), INDEX, "{p}");
        assert_eq!(
            header(&r, "content-type"),
            Some("text/html; charset=utf-8"),
            "{p}"
        );
        assert_eq!(header(&r, "cache-control"), Some("no-cache"), "{p}");
        assert_eq!(header(&r, "etag"), Some("\"idx0\""), "{p}");
        assert_eq!(header(&r, "vary"), None, "{p}");
        secure(&r, p);
    }

    // R2.4, R2.7, R3.1, R3.2: assets with their types and cache classes, query ignored.
    let rows: [(&str, &[u8], &str, &str); 5] = [
        (
            "/theme-boot.js",
            THEME,
            "text/javascript; charset=utf-8",
            "no-cache",
        ),
        ("/agents/claude.png", PNG, "image/png", "no-cache"),
        (
            CSS_URL,
            CSS,
            "text/css; charset=utf-8",
            "public, max-age=31536000, immutable",
        ),
        (
            JS_URL,
            &JS,
            "text/javascript; charset=utf-8",
            "public, max-age=31536000, immutable",
        ),
        (
            "/assets/index-AbCd1234.css?v=1",
            CSS,
            "text/css; charset=utf-8",
            "public, max-age=31536000, immutable",
        ),
    ];
    for (p, body, ctype, cache) in rows {
        let r = ui.get(p).await;
        assert_eq!(r.status, 200, "{p}");
        assert_eq!(r.body.as_ref(), body, "{p}");
        assert_eq!(header(&r, "content-type"), Some(ctype), "{p}");
        assert_eq!(header(&r, "cache-control"), Some(cache), "{p}");
        assert_eq!(header(&r, "content-encoding"), None, "{p}");
        assert!(header(&r, "etag").is_some(), "{p}");
        secure(&r, p);
    }

    // R2.5: misses are 404 with an empty body, never the shell.
    for p in MISSING {
        let r = ui.get(p).await;
        assert_eq!(r.status, 404, "{p}");
        assert!(r.body.is_empty(), "{p}: {:?}", r.body);
        assert_eq!(header(&r, "content-type"), None, "{p}");
        secure(&r, p);
    }

    // R1.2: the CLI listener never serves the app.
    let cli = d.cli();
    for p in ["/", "/board", JS_URL] {
        let r = cli.get(p).await;
        assert!(route_404(&r), "cli {p}: {} {:?}", r.status, r.body);
    }

    // R1.3: bad Host is 421 with no body, shell and asset alike.
    let bad = Client {
        headers: vec![("host".into(), "evil.example".into())],
        ..d.ui()
    };
    for p in ["/", JS_URL] {
        let r = bad.get(p).await;
        assert_eq!(r.status, 421, "{p}");
        assert!(r.body.is_empty(), "{p}: {:?}", r.body);
    }

    // R1.5: other methods on non-API paths stay the 404 route.
    let origin = format!("http://{}", d.running.as_ref().expect("up").ui_addr);
    let ui_o = ui.clone().header("origin", &origin);
    for (m, p) in [("POST", "/board"), ("PUT", "/assets/x.js")] {
        let r = ui_o.send(m, p, Bytes::new()).await;
        assert!(route_404(&r), "{m} {p}: {} {:?}", r.status, r.body);
    }
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn negotiation_etag_304_and_head() {
    let mut d = Daemon::new("web-neg");
    d.start();
    let ui = d.ui();

    // R4.2, R4.3, R3.3: coding, tag and `Vary` per representation.
    let rows: [(&str, &[u8], Option<&str>, &str); 6] = [
        ("br", JS_BR, Some("br"), "\"js0-br\""),
        ("gzip", JS_GZ, Some("gzip"), "\"js0-gz\""),
        ("gzip, deflate, br, zstd", JS_BR, Some("br"), "\"js0-br\""),
        ("br;q=0, gzip", JS_GZ, Some("gzip"), "\"js0-gz\""),
        ("identity", &JS, None, "\"js0\""),
        ("", &JS, None, "\"js0\""),
    ];
    for (accept, body, coding, tag) in rows {
        let c = if accept.is_empty() {
            ui.clone()
        } else {
            enc(&ui, accept)
        };
        let r = c.get(JS_URL).await;
        assert_eq!(r.status, 200, "{accept}");
        assert_eq!(r.body.as_ref(), body, "{accept}");
        assert_eq!(header(&r, "content-encoding"), coding, "{accept}");
        assert_eq!(header(&r, "etag"), Some(tag), "{accept}");
        assert_eq!(header(&r, "vary"), Some("Accept-Encoding"), "{accept}");
        let len = body.len().to_string();
        assert_eq!(header(&r, "content-length"), Some(len.as_str()), "{accept}");
    }
    // A file without siblings: identity, no `Vary`.
    let r = enc(&ui, "br, gzip").get(CSS_URL).await;
    assert_eq!(r.body.as_ref(), CSS);
    assert_eq!(header(&r, "content-encoding"), None);
    assert_eq!(header(&r, "vary"), None);
    assert_eq!(header(&r, "etag"), Some("\"css0\""));

    // R3.4: 304 on the selected representation's tag, list, `W/` and `*`.
    for inm in ["\"js0-br\"", "\"x\", W/\"js0-br\"", "*"] {
        let r = enc(&ui, "br")
            .header("if-none-match", inm)
            .get(JS_URL)
            .await;
        assert_eq!(r.status, 304, "{inm}");
        assert!(r.body.is_empty(), "{inm}");
        assert_eq!(header(&r, "etag"), Some("\"js0-br\""), "{inm}");
        assert_eq!(
            header(&r, "cache-control"),
            Some("public, max-age=31536000, immutable"),
            "{inm}"
        );
        assert_eq!(header(&r, "vary"), Some("Accept-Encoding"), "{inm}");
        secure(&r, inm);
    }
    // The identity tag does not match the br representation.
    let r = enc(&ui, "br")
        .header("if-none-match", "\"js0\"")
        .get(JS_URL)
        .await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body.as_ref(), JS_BR);
    let r = ui
        .clone()
        .header("if-none-match", "\"idx0\"")
        .get("/board")
        .await;
    assert_eq!(r.status, 304);
    assert_eq!(header(&r, "cache-control"), Some("no-cache"));

    // C3.6: HEAD has the GET headers and no body.
    for (p, len, ctype) in [
        (JS_URL, JS.len(), "text/javascript; charset=utf-8"),
        ("/board", INDEX.len(), "text/html; charset=utf-8"),
    ] {
        let r = ui.send("HEAD", p, Bytes::new()).await;
        assert_eq!(r.status, 200, "{p}");
        assert!(r.body.is_empty(), "{p}");
        assert_eq!(header(&r, "content-type"), Some(ctype), "{p}");
        let len = len.to_string();
        assert_eq!(header(&r, "content-length"), Some(len.as_str()), "{p}");
        assert!(header(&r, "etag").is_some(), "{p}");
        secure(&r, p);
    }
    let r = ui.send("HEAD", "/x.png", Bytes::new()).await;
    assert_eq!(r.status, 404);
    d.stop();
}

/// Response head of `GET /api/events` on the UI listener; the stream never ends its body.
async fn sse_head(d: &Daemon, session: &str) -> String {
    let addr = d.running.as_ref().expect("up").ui_addr;
    let port = addr.port();
    let mut s = tokio::net::TcpStream::connect(addr).await.expect("connect");
    let req = format!(
        "GET /api/events HTTP/1.1\r\nHost: {addr}\r\nCookie: pernix_session_{port}={session}\r\n\
         Accept-Encoding: br, gzip\r\n\r\n"
    );
    s.write_all(req.as_bytes()).await.expect("write");
    let mut buf = Vec::new();
    let read = async {
        let mut chunk = [0u8; 1024];
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = s.read(&mut chunk).await.expect("read");
            assert!(n > 0, "closed before headers");
            buf.extend_from_slice(&chunk[..n]);
        }
    };
    tokio::time::timeout(Duration::from_secs(5), read)
        .await
        .expect("sse headers");
    let text = String::from_utf8_lossy(&buf).to_ascii_lowercase();
    text.split("\r\n\r\n").next().unwrap_or_default().to_owned()
}

#[tokio::test(flavor = "current_thread")]
async fn api_paths_unchanged() {
    let mut d = Daemon::new("web-api");
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);

    // R2.1: API paths keep the router's answers, never html.
    for p in ["/api", "/api/", "/api/nope"] {
        let r = h.get(p).await;
        assert!(route_404(&r), "{p}: {} {:?}", r.status, r.body);
    }
    let r = enc(&h, "br, gzip").get("/healthz").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["app"], "pernix");
    for row in pernix_api::ROUTES {
        if row.method != "GET" || row.path == "/api/events" {
            continue;
        }
        let p = row.path.replace("{id}", "bad").replace("{at}", "bad");
        let r = tokio::time::timeout(Duration::from_secs(5), enc(&h, "br, gzip").get(&p))
            .await
            .unwrap_or_else(|_| panic!("{p}: no answer"));
        let ctype = header(&r, "content-type").unwrap_or_default();
        assert!(!ctype.starts_with("text/html"), "{p}: {ctype}");
        assert_ne!(r.body.as_ref(), INDEX, "{p}");
        // R4.6, R3.6: no compression, no ETag, no-store.
        assert_eq!(header(&r, "content-encoding"), None, "{p}");
        assert_eq!(header(&r, "etag"), None, "{p}");
        assert_eq!(header(&r, "cache-control"), Some("no-store"), "{p}");
    }

    // R4.6, R3.6: SSE headers unchanged.
    let head = sse_head(&d, &session).await;
    assert!(head.starts_with("http/1.1 200"), "{head}");
    assert!(head.contains("content-type: text/event-stream"), "{head}");
    assert!(head.contains("cache-control: no-store"), "{head}");
    assert!(!head.contains("content-encoding"), "{head}");
    assert!(!head.contains("etag"), "{head}");

    // R6.9: the fixture site reports `embedded`.
    let r = h.get("/api/system").await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(r.json()["daemon"]["web"], "embedded");
    d.stop();
}

#[tokio::test(flavor = "current_thread")]
async fn placeholder_site() {
    let mut d = Daemon::new("web-ph");
    d.web = support::web::placeholder();
    let session = seed_session(&d);
    d.start();
    let ui = d.ui();

    // R6.3: shell paths 503, no-store, the page with the marker and the fix.
    for p in SHELL_PATHS {
        let r = enc(&ui, "br, gzip").get(p).await;
        assert_eq!(r.status, 503, "{p}");
        assert_eq!(
            header(&r, "content-type"),
            Some("text/html; charset=utf-8"),
            "{p}"
        );
        assert_eq!(header(&r, "cache-control"), Some("no-store"), "{p}");
        assert_eq!(header(&r, "content-encoding"), None, "{p}");
        let text = std::str::from_utf8(&r.body).expect("utf-8");
        for want in [
            "<!-- pernix-web-placeholder -->",
            "pnpm --dir web install --frozen-lockfile",
            "pnpm --dir web run build",
            "cargo build -p pernix-daemon --bin pernixd",
        ] {
            assert!(text.contains(want), "{p}: {want}");
        }
        secure(&r, p);
    }
    let r = ui.send("HEAD", "/", Bytes::new()).await;
    assert_eq!(r.status, 503);
    assert!(r.body.is_empty());
    for p in [JS_URL, "/theme-boot.js", "/index.html", "/x.png"] {
        let r = ui.get(p).await;
        assert_eq!(r.status, 404, "{p}");
        assert!(r.body.is_empty(), "{p}");
        secure(&r, p);
    }
    let r = human(&d, &session).get("/api/system").await;
    assert_eq!(r.json()["daemon"]["web"], "placeholder");
    d.stop();
}

/// The only daemon test on the real table: `embedded` iff this build saw `web/dist/index.html`.
#[tokio::test(flavor = "current_thread")]
async fn real_embedded_reports_build_state() {
    let built = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../web/dist/index.html"
    ))
    .exists();
    let mut d = Daemon::new("web-real");
    d.web = &pernix_api::web::EMBEDDED;
    let session = seed_session(&d);
    d.start();
    let r = human(&d, &session).get("/api/system").await;
    let want = if built { "embedded" } else { "placeholder" };
    assert_eq!(r.json()["daemon"]["web"], want);
    d.stop();
}
