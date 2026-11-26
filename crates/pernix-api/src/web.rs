//! The web app built into `pernixd`: a compile-time table of `web/dist` from `build.rs` (embed-web C3).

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
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "serve (embed-web task 3) is the caller")
    )]
    fn file(&self, url: &str) -> Option<&File> {
        let i = self.files.binary_search_by(|f| f.url.cmp(url)).ok()?;
        Some(&self.files[i])
    }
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
}
