//! `build/embed.rs`: the build decision, the `web/dist` scan and the generated source (embed-web C1, C2).

#[path = "../build/embed.rs"]
mod embed;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use embed::{Error, Plan};

const FIX: &str = "pnpm --dir web install --frozen-lockfile && pnpm --dir web run build";
const INDEX: &str = "<!doctype html>\n<html lang=\"en\">\n  <head>\n    <meta charset=\"UTF-8\" />\n    \
    <title>Pernix</title>\n    <script src=\"/theme-boot.js\"></script>\n    \
    <script type=\"module\" crossorigin src=\"/assets/index-AbCd1234.js\"></script>\n    \
    <link rel=\"modulepreload\" crossorigin href=\"/assets/vendor-x_Y-9876.js\">\n    \
    <link rel=\"stylesheet\" crossorigin href=\"/assets/index-B_x9-kQ2.css\">\n  </head>\n  \
    <body>\n    <div id=\"app\"></div>\n  </body>\n</html>\n";

/// Scratch dir under the system temp dir, removed on drop.
struct Dist(PathBuf);

impl Dist {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("pernix-embed-gen-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }

    fn put(&self, rel: &str, bytes: &[u8]) -> &Self {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
        self
    }

    fn app(&self) -> &Self {
        self.put("index.html", INDEX.as_bytes())
    }
}

impl Drop for Dist {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scan(d: &Dist) -> Vec<embed::Entry> {
    embed::scan(&d.0).unwrap_or_else(|e| panic!("{e}"))
}

fn scan_err(d: &Dist) -> String {
    match embed::scan(&d.0) {
        Ok(_) => panic!("scan succeeded"),
        Err(e) => e.to_string(),
    }
}

fn plan(d: &Path, env: Option<&str>) -> Result<Plan, String> {
    embed::plan(d, env)
}

#[test]
fn plan_table() {
    let absent = Dist::new();
    for env in [None, Some("")] {
        match plan(&absent.0, env) {
            Ok(Plan::Placeholder { warning }) => {
                assert!(warning.contains("web/dist"), "{warning}");
                assert!(warning.contains(FIX), "{warning}");
            }
            _ => panic!("{env:?}: expected placeholder"),
        }
    }
    match plan(&absent.0, Some("require")) {
        Err(e) => {
            assert!(e.contains("web/dist/index.html"), "{e}");
            assert!(e.contains(FIX), "{e}");
        }
        Ok(_) => panic!("require without dist must fail"),
    }

    let present = Dist::new();
    present.app();
    for env in [None, Some(""), Some("require")] {
        assert!(
            matches!(plan(&present.0, env), Ok(Plan::App(f)) if f.len() == 1),
            "{env:?}"
        );
    }

    for d in [&absent, &present] {
        match plan(&d.0, Some("requrie")) {
            Err(e) => assert!(e.contains("PERNIX_WEB=requrie"), "{e}"),
            Ok(_) => panic!("unknown PERNIX_WEB must fail"),
        }
    }

    present.put("assets/data-12345678.wasm", b"x");
    match plan(&present.0, None) {
        Err(e) => assert!(e.contains("/assets/data-12345678.wasm"), "{e}"),
        Ok(_) => panic!("unknown extension must fail"),
    }
}

#[test]
fn scan_maps_urls_sorted_and_skips() {
    let d = Dist::new();
    d.app()
        .put("theme-boot.js", b"boot")
        .put("agents/claude.png", b"png")
        .put("assets/index-AbCd1234.js", b"js")
        .put("assets/index-AbCd1234.js.br", b"br")
        .put("assets/index-AbCd1234.js.gz", b"gz")
        .put("assets/index-B_x9-kQ2.css", b"css")
        .put("assets/gone-12345678.js.br", b"orphan")
        .put("assets/gone-12345678.js.gz", b"orphan")
        .put(".vite/manifest.json", b"{}")
        .put(".DS_Store", b"x")
        .put("agents/.hidden.png", b"x");
    let files = scan(&d);
    let urls: Vec<_> = files.iter().map(|f| f.url.as_str()).collect();
    assert_eq!(
        urls,
        [
            "/agents/claude.png",
            "/assets/index-AbCd1234.js",
            "/assets/index-B_x9-kQ2.css",
            "/index.html",
            "/theme-boot.js",
        ]
    );
    for f in &files {
        assert_eq!(Path::new(&f.abs), d.0.join(&f.url[1..]));
        assert_eq!(f.immutable, f.url.starts_with("/assets/"));
    }
    let js = &files[1];
    assert_eq!(
        js.br.as_deref().map(Path::new),
        Some(d.0.join("assets/index-AbCd1234.js.br").as_path())
    );
    assert_eq!(
        js.gz.as_deref().map(Path::new),
        Some(d.0.join("assets/index-AbCd1234.js.gz").as_path())
    );
    assert!(files[2].br.is_none() && files[2].gz.is_none());
    assert_eq!(js.ctype, "text/javascript; charset=utf-8");
    assert_eq!(files[0].ctype, "image/png");
}

#[test]
fn ctype_table() {
    let table = [
        ("html", "text/html; charset=utf-8"),
        ("js", "text/javascript; charset=utf-8"),
        ("mjs", "text/javascript; charset=utf-8"),
        ("css", "text/css; charset=utf-8"),
        ("svg", "image/svg+xml"),
        ("png", "image/png"),
        ("json", "application/json"),
        ("ico", "image/x-icon"),
        ("txt", "text/plain; charset=utf-8"),
    ];
    for (ext, ct) in table {
        assert_eq!(embed::ctype(ext), Some(ct), "{ext}");
    }
    for ext in ["", "wasm", "HTML", "map", "br"] {
        assert_eq!(embed::ctype(ext), None, "{ext}");
    }
    let d = Dist::new();
    d.app().put("robots", b"x");
    assert!(matches!(embed::scan(&d.0), Err(Error::NoType(u)) if u == "/robots"));
}

#[test]
fn unhashed_asset_refused() {
    for name in [
        "app.js",
        "index-1234567.js",
        "index-AbCd.1234567.js",
        "logo.png",
    ] {
        let d = Dist::new();
        d.app().put(&format!("assets/{name}"), b"x");
        assert!(
            matches!(embed::scan(&d.0), Err(Error::Unhashed(ref u)) if *u == format!("/assets/{name}")),
            "{name}: {}",
            scan_err(&d)
        );
    }
    let d = Dist::new();
    d.app()
        .put("assets/ItemPage-B_x9-kQ2.js", b"x")
        .put("app.js", b"root files are not hashed");
    assert_eq!(scan(&d).len(), 3);
}

#[test]
fn inline_violation_table() {
    let table = [
        ("<script>alert(1)</script>", Some("inline <script>")),
        (
            "<SCRIPT type=\"module\">x</SCRIPT>",
            Some("inline <script>"),
        ),
        ("<style>body{}</style>", Some("<style> element")),
        ("<div STYLE=\"color:red\"></div>", Some("style= attribute")),
        ("<div\n\tstyle=\"x\"></div>", Some("style= attribute")),
        ("<button onclick=\"x()\">b</button>", Some("on*= attribute")),
        ("<body OnLoad='x()'>", Some("on*= attribute")),
        ("<script src=\"/a.js\"></script>", None),
        ("<link rel=\"stylesheet\" href=\"/a.css\">", None),
        ("<div data-on=\"x\" class=\"onclick\"></div>", None),
        (INDEX, None),
    ];
    for (html, want) in table {
        assert_eq!(embed::inline_violation(html), want, "{html}");
    }
    let d = Dist::new();
    d.put("index.html", b"<html><body onload=\"x()\"></body></html>");
    assert!(
        matches!(embed::scan(&d.0), Err(Error::Inline(u, "on*= attribute")) if u == "/index.html")
    );
}

#[test]
fn etag_format_codings_and_change() {
    let d = Dist::new();
    d.put("index.html", b"one");
    let files = scan(&d);
    let tag = &files[0].etag;
    assert_eq!(tag.len(), 34, "{tag}");
    assert!(tag.starts_with('"') && tag.ends_with('"'));
    assert!(
        tag[1..33]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "{tag}"
    );
    // SHA-256("one") starts 7692c3ad3540bb803c020b3aee66cd88.
    assert_eq!(tag, "\"7692c3ad3540bb803c020b3aee66cd88\"");

    let src = embed::render(&files);
    let inner = &tag[1..33];
    for (k, v) in [("etag", ""), ("etag_br", "-br"), ("etag_gz", "-gz")] {
        let want = format!("{k}: {:?},", format!("\"{inner}{v}\""));
        assert!(src.contains(&want), "{want} in {src}");
    }

    d.put("index.html", b"two");
    assert_ne!(&scan(&d)[0].etag, tag);
}

#[test]
fn render_names_placeholder_only_in_placeholder_mode() {
    let d = Dist::new();
    d.app()
        .put("assets/index-AbCd1234.js", b"js")
        .put("assets/index-AbCd1234.js.br", b"br");
    let app = embed::render(&scan(&d));
    assert!(!app.contains("placeholder"), "{app}");
    assert!(app.contains("kind: Kind::App"));
    assert!(app.contains("cache: Cache::Immutable"));
    assert!(app.contains("cache: Cache::Revalidate"));
    assert!(app.contains("br: Some(include_bytes!("));
    assert!(app.contains("gz: None"));

    let ph = embed::render_placeholder("/x/src/placeholder.html");
    assert!(
        ph.contains("Kind::Placeholder(include_bytes!(\"/x/src/placeholder.html\"))"),
        "{ph}"
    );
    assert!(ph.contains("files: &[]"));
}

#[test]
fn build_script_spawns_nothing_and_pernix_web_is_no_feature() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for f in ["build.rs", "build/embed.rs"] {
        let src = std::fs::read_to_string(root.join(f)).unwrap();
        assert!(!src.contains("std::process"), "{f} must not spawn");
        assert!(!src.contains("Command"), "{f} must not spawn");
    }
    let toml = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    if let Some(at) = toml.find("[features]") {
        let section = &toml[at..];
        let section = &section[..section[1..].find("\n[").map_or(section.len(), |i| i + 1)];
        let lower = section.to_ascii_lowercase();
        assert!(
            !lower.contains("pernix_web") && !lower.contains("pernix-web"),
            "{section}"
        );
    }
}

#[test]
fn placeholder_page_is_static_and_marked() {
    let page = include_str!("../src/placeholder.html");
    assert_eq!(page.lines().next(), Some("<!-- pernix-web-placeholder -->"));
    assert_eq!(embed::inline_violation(page), None);
    for cmd in [
        "pnpm --dir web install --frozen-lockfile",
        "pnpm --dir web run build",
        "cargo build -p pernix-daemon --bin pernixd",
    ] {
        assert!(page.contains(cmd), "{cmd}");
    }
}
