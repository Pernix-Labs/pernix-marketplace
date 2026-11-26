//! Turns `web/dist` into the Rust source of the `EMBEDDED` site table (embed-web C2).
//! Pure apart from reading `dist`: shared by `build.rs` and `tests/embed_gen.rs` through `#[path]`.

use std::fmt::{self, Write as _};
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

const FIX: &str = "pnpm --dir web install --frozen-lockfile && pnpm --dir web run build";

/// One served file of `dist`, with its precompressed siblings.
pub struct Entry {
    pub url: String,
    pub abs: String,
    pub ctype: &'static str,
    pub immutable: bool,
    pub etag: String,
    pub br: Option<String>,
    pub gz: Option<String>,
}

pub enum Error {
    NoType(String),
    Inline(String, &'static str),
    Unhashed(String),
    NotUtf8(PathBuf),
    Io(PathBuf, std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoType(url) => {
                write!(f, "web/dist{url}: unknown file extension, no content type")
            }
            Self::Inline(url, what) => write!(
                f,
                "web/dist{url}: {what} breaks the CSP (default-src 'self')"
            ),
            Self::Unhashed(url) => write!(
                f,
                "web/dist{url}: no content hash in the name, so it cannot be cached immutable"
            ),
            Self::NotUtf8(p) => write!(f, "{}: path is not UTF-8", p.display()),
            Self::Io(p, e) => write!(f, "{}: {e}", p.display()),
        }
    }
}

pub enum Plan {
    App(Vec<Entry>),
    Placeholder { warning: String },
}

/// The whole build decision; `build.rs` only acts on it.
pub fn plan(dist: &Path, pernix_web: Option<&str>) -> Result<Plan, String> {
    let require = match pernix_web {
        None | Some("") => false,
        Some("require") => true,
        Some(v) => {
            return Err(format!(
                "PERNIX_WEB={v} is not a known value: set PERNIX_WEB=require or leave it unset"
            ));
        }
    };
    if dist.join("index.html").is_file() {
        return scan(dist).map(Plan::App).map_err(|e| e.to_string());
    }
    if require {
        return Err(format!(
            "web/dist/index.html missing (PERNIX_WEB=require): run {FIX}"
        ));
    }
    Ok(Plan::Placeholder {
        warning: format!(
            "web/dist missing: pernixd serves the placeholder page. Run {FIX}, then rebuild."
        ),
    })
}

/// Every served file of `dist`, sorted by url.
pub fn scan(dist: &Path) -> Result<Vec<Entry>, Error> {
    let mut found = Vec::new();
    walk(dist, "", &mut found)?;
    found.sort();
    let mut out = Vec::new();
    for (url, abs) in &found {
        if url.ends_with(".br") || url.ends_with(".gz") {
            continue; // attached to its base below, or an orphan
        }
        let name = &url[url.rfind('/').map_or(0, |i| i + 1)..];
        let ext = name.rfind('.').map_or("", |i| &name[i + 1..]);
        let ctype = ctype(ext).ok_or_else(|| Error::NoType(url.clone()))?;
        let immutable = url.starts_with("/assets/");
        if immutable && !hashed(name) {
            return Err(Error::Unhashed(url.clone()));
        }
        let bytes = std::fs::read(abs).map_err(|e| Error::Io(PathBuf::from(abs), e))?;
        if url == "/index.html"
            && let Some(what) = inline_violation(&String::from_utf8_lossy(&bytes))
        {
            return Err(Error::Inline(url.clone(), what));
        }
        let sibling = |ext: &str| {
            let u = format!("{url}.{ext}");
            let i = found.binary_search_by(|(s, _)| s.as_str().cmp(&u)).ok()?;
            Some(found[i].1.clone())
        };
        out.push(Entry {
            url: url.clone(),
            abs: abs.clone(),
            ctype,
            immutable,
            etag: etag(&bytes),
            br: sibling("br"),
            gz: sibling("gz"),
        });
    }
    Ok(out)
}

/// Collects `(url, abs)` of every file under `dir`, skipping dotfiles and dot dirs (`.vite`).
fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) -> Result<(), Error> {
    let io = |e| Error::Io(dir.to_path_buf(), e);
    for ent in std::fs::read_dir(dir).map_err(io)? {
        let ent = ent.map_err(io)?;
        let path = ent.path();
        let name = ent.file_name();
        let name = name.to_str().ok_or_else(|| Error::NotUtf8(path.clone()))?;
        if name.starts_with('.') {
            continue;
        }
        let url = format!("{prefix}/{name}");
        if ent.file_type().map_err(io)?.is_dir() {
            walk(&path, &url, out)?;
        } else {
            let abs = path.to_str().ok_or_else(|| Error::NotUtf8(path.clone()))?;
            out.push((url, abs.to_owned()));
        }
    }
    Ok(())
}

/// `-` then 8+ of `[A-Za-z0-9_-]` right before the last `.`, as Vite names hashed chunks.
fn hashed(name: &str) -> bool {
    let stem = name.rfind('.').map_or(name, |i| &name[..i]);
    stem.char_indices().any(|(i, c)| {
        let tail = &stem[i + 1..];
        c == '-'
            && tail.len() >= 8
            && tail
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    })
}

/// `"` + first 32 hex of SHA-256 + `"`.
fn etag(bytes: &[u8]) -> String {
    let mut s = String::from("\"");
    for b in &Sha256::digest(bytes)[..16] {
        let _ = write!(s, "{b:02x}");
    }
    s.push('"');
    s
}

/// The tag of a coded representation: `-br`/`-gz` before the closing quote.
fn coded(etag: &str, coding: &str) -> String {
    format!("{}-{coding}\"", &etag[..etag.len() - 1])
}

fn include(abs: Option<&String>) -> String {
    abs.map_or_else(
        || "None".to_owned(),
        |a| format!("Some(include_bytes!({a:?}))"),
    )
}

/// Rust source of `EMBEDDED` for a built app.
pub fn render(files: &[Entry]) -> String {
    let mut s =
        String::from("pub static EMBEDDED: Site = Site {\n    kind: Kind::App,\n    files: &[\n");
    for f in files {
        let _ = writeln!(
            s,
            "        File {{ url: {:?}, ctype: {:?}, cache: Cache::{}, etag: {:?}, etag_br: {:?}, etag_gz: {:?}, identity: include_bytes!({:?}), br: {}, gz: {} }},",
            f.url,
            f.ctype,
            if f.immutable {
                "Immutable"
            } else {
                "Revalidate"
            },
            f.etag,
            coded(&f.etag, "br"),
            coded(&f.etag, "gz"),
            f.abs,
            include(f.br.as_ref()),
            include(f.gz.as_ref()),
        );
    }
    s.push_str("    ],\n};\n");
    s
}

/// Rust source of `EMBEDDED` without `web/dist`: the only mode that names `placeholder.html`.
pub fn render_placeholder(placeholder_abs: &str) -> String {
    format!(
        "pub static EMBEDDED: Site = Site {{ kind: Kind::Placeholder(include_bytes!({placeholder_abs:?})), files: &[] }};\n"
    )
}

pub fn ctype(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "json" => "application/json",
        "ico" => "image/x-icon",
        "txt" => "text/plain; charset=utf-8",
        _ => return None,
    })
}

/// First thing in `html` the CSP would block, by an ASCII case-insensitive scan of its tags.
pub fn inline_violation(html: &str) -> Option<&'static str> {
    let lower: String = html
        .chars()
        .map(|c| {
            if c.is_ascii_whitespace() {
                ' '
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    let mut rest = lower.as_str();
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
        let name = tag.split([' ', '/']).next().unwrap_or("");
        if name == "script" && !tag.contains("src=") {
            return Some("inline <script>");
        }
        if name == "style" {
            return Some("<style> element");
        }
        if tag.contains(" style=") {
            return Some("style= attribute");
        }
        let on = tag.match_indices(" on").any(|(i, _)| {
            let after = &tag[i + 3..];
            let n = after.bytes().take_while(u8::is_ascii_alphabetic).count();
            n > 0 && after[n..].starts_with('=')
        });
        if on {
            return Some("on*= attribute");
        }
    }
    None
}
