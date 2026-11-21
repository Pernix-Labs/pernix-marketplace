//! pulldown-cmark renderer: raw HTML as text, link and image allowlist, line spans, LRU cache (DE11, R8).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use pernix_model::{AttachmentId, ItemId};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
use sha2::{Digest as _, Sha256};

/// HTML bytes the cache holds at most.
pub const CACHE_CAP: usize = 4 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Mode {
    /// `data-l="from-to"` per depth-0 block (markdown attachments only).
    pub lines: bool,
    /// Item whose attachments images may name.
    pub item: ItemId,
}

const OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_FOOTNOTES)
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS);

/// What a dropped or rewritten `Start` must do to its matching `End`.
#[derive(Clone, Copy)]
enum Close {
    Keep,
    Drop,
    /// Image rendered as a link.
    Link,
}

/// One render; same bytes for UI and CLI (R8.2).
pub fn render(src: &str, mode: Mode) -> Arc<str> {
    let starts: Vec<usize> = if mode.lines {
        std::iter::once(0)
            .chain(src.match_indices('\n').map(|(i, _)| i + 1))
            .collect()
    } else {
        Vec::new()
    };
    let line = |off: usize| starts.partition_point(|&s| s <= off);

    let mut out: Vec<Event<'_>> = Vec::new();
    let mut closes: Vec<Close> = Vec::new();
    let mut depth = 0usize;
    for (ev, range) in Parser::new_ext(src, OPTIONS).into_offset_iter() {
        let top = mode.lines && depth == 0;
        if top && !matches!(ev, Event::End(_)) {
            // Lists can end past a trailing blank line; span only the block's own text.
            let end = range.start + src[range.clone()].trim_end().len();
            let to = line(end.max(range.start + 1) - 1);
            out.push(Event::Html(
                format!("<div data-l=\"{}-{to}\">", line(range.start)).into(),
            ));
        }
        let leaf = !matches!(ev, Event::Start(_) | Event::End(_));
        match ev {
            Event::Start(tag) => {
                depth += 1;
                let (tag, close) = filter(tag, mode.item);
                closes.push(close);
                out.extend(tag.map(Event::Start));
            }
            Event::End(end) => {
                depth -= 1;
                match closes.pop() {
                    Some(Close::Keep) | None => out.push(Event::End(end)),
                    Some(Close::Link) => out.push(Event::End(TagEnd::Link)),
                    Some(Close::Drop) => {}
                }
                if mode.lines && depth == 0 {
                    out.push(Event::Html("</div>\n".into()));
                }
            }
            Event::Html(s) | Event::InlineHtml(s) => out.push(Event::Text(s)),
            ev => out.push(ev),
        }
        if top && leaf {
            out.push(Event::Html("</div>\n".into()));
        }
    }
    let mut html = String::with_capacity(src.len() + src.len() / 2);
    html::push_html(&mut html, out.into_iter());
    html.into()
}

/// Applies the link and image allowlist to one `Start` tag.
fn filter(tag: Tag<'_>, item: ItemId) -> (Option<Tag<'_>>, Close) {
    match tag {
        Tag::Link { dest_url, .. } if !allowed(&dest_url) => (None, Close::Drop),
        Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        } => {
            if let Some(route) = attachment_route(&dest_url, item) {
                let tag = Tag::Image {
                    link_type,
                    dest_url: route.into(),
                    title,
                    id,
                };
                (Some(tag), Close::Keep)
            } else if allowed(&dest_url) {
                let tag = Tag::Link {
                    link_type,
                    dest_url,
                    title,
                    id,
                };
                (Some(tag), Close::Link)
            } else {
                (None, Close::Drop)
            }
        }
        tag => (Some(tag), Close::Keep),
    }
}

/// `http`, `https`, `mailto` or no scheme (R8.4).
fn allowed(dest: &str) -> bool {
    // Browsers ignore ASCII whitespace and controls inside a scheme (`java\tscript:`).
    let s: String = dest
        .chars()
        .filter(|c| !c.is_ascii_control() && *c != ' ')
        .take_while(|c| !matches!(c, '/' | '?' | '#'))
        .collect();
    match s.split_once(':') {
        None => true,
        Some((scheme, _)) => ["http", "https", "mailto"]
            .iter()
            .any(|a| scheme.eq_ignore_ascii_case(a)),
    }
}

/// `at_<10 hex>` or this item's attachment route -> the route; anything else `None`.
fn attachment_route(dest: &str, item: ItemId) -> Option<String> {
    let prefix = format!("/api/items/{item}/attachments/");
    let at = dest.strip_prefix(prefix.as_str()).unwrap_or(dest);
    let at = AttachmentId::parse(at).ok()?;
    Some(format!("{prefix}{at}"))
}

/// LRU by `sha256(src) ‖ mode`, capped at `CACHE_CAP` bytes of HTML.
#[derive(Debug, Default)]
pub struct Cache {
    inner: Mutex<Lru>,
}

#[derive(Debug, Default)]
struct Lru {
    map: HashMap<([u8; 32], Mode), (Arc<str>, u64)>,
    bytes: usize,
    tick: u64,
}

impl Cache {
    pub fn get(&self, src: &str, mode: Mode) -> Arc<str> {
        let key = (Sha256::digest(src.as_bytes()).into(), mode);
        {
            let mut lru = self
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lru.tick += 1;
            let tick = lru.tick;
            if let Some((html, at)) = lru.map.get_mut(&key) {
                *at = tick;
                return Arc::clone(html);
            }
        }
        let html = render(src, mode);
        if html.len() > CACHE_CAP {
            return html;
        }
        let mut lru = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        lru.tick += 1;
        let tick = lru.tick;
        if let Some((old, _)) = lru.map.insert(key, (Arc::clone(&html), tick)) {
            lru.bytes -= old.len();
        }
        lru.bytes += html.len();
        // shortcut: O(n) scan for the oldest entry, fine for a few hundred entries; upgrade to a linked LRU if profiles show it.
        while lru.bytes > CACHE_CAP {
            let Some(oldest) = lru.map.iter().min_by_key(|(_, (_, t))| *t).map(|(k, _)| *k) else {
                break;
            };
            if let Some((old, _)) = lru.map.remove(&oldest) {
                lru.bytes -= old.len();
            }
        }
        html
    }

    /// HTML bytes held now.
    #[cfg(test)]
    fn bytes(&self) -> usize {
        self.inner.lock().map(|l| l.bytes).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> ItemId {
        ItemId::parse("it_0123456789").unwrap()
    }

    fn plain(src: &str) -> String {
        render(
            src,
            Mode {
                lines: false,
                item: item(),
            },
        )
        .to_string()
    }

    fn lines(src: &str) -> String {
        render(
            src,
            Mode {
                lines: true,
                item: item(),
            },
        )
        .to_string()
    }

    /// No executable markup and no non-allowlisted URL in an attribute.
    fn assert_safe(html: &str) {
        let low = html.to_ascii_lowercase();
        assert!(!low.contains("<script"), "{html}");
        // Escaped text holds no `<`, so each `<...>` is a tag we wrote.
        for tag in low
            .split('<')
            .skip(1)
            .map(|t| t.split('>').next().unwrap_or(t))
        {
            assert!(!tag.contains(" on"), "handler in <{tag}> of {html}");
        }
        for (i, _) in low
            .match_indices("href=\"")
            .chain(low.match_indices("src=\""))
        {
            let rest = &low[i..];
            let v = &rest[rest.find('"').unwrap() + 1..];
            let v = &v[..v.find('"').unwrap()];
            assert!(allowed(v), "url {v} in {html}");
        }
        // Only our own tags: every `<` opens a known element.
        for (i, _) in html.match_indices('<') {
            let tag: String = html[i + 1..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '/')
                .collect();
            let tag = tag.trim_start_matches('/');
            assert!(
                [
                    "p",
                    "a",
                    "img",
                    "em",
                    "strong",
                    "code",
                    "pre",
                    "table",
                    "thead",
                    "tbody",
                    "tr",
                    "th",
                    "td",
                    "div",
                    "sup",
                    "ul",
                    "ol",
                    "li",
                    "input",
                    "del",
                    "h1",
                    "h2",
                    "h3",
                    "blockquote",
                    "hr",
                    "br",
                ]
                .contains(&tag),
                "tag {tag:?} in {html}"
            );
        }
    }

    #[test]
    fn sanitizer_corpus() {
        let corpus = [
            "<script>alert(1)</script>",
            "x <script>alert(1)</script> y",
            "<img src=x onerror=alert(1)>",
            "inline <img src=x onerror=alert(1)> html",
            "[a](javascript:alert(1))",
            "[a](JaVaScRiPt:alert(1))",
            "[a](<java\tscript:alert(1)>)",
            "[a](javascript&#58;alert(1))",
            "[a](javascript&colon;alert(1))",
            "[a](data:text/html,<script>alert(1)</script>)",
            "[a](vbscript:msgbox(1))",
            "![i](javascript:alert(1))",
            "![i](data:image/png;base64,AAAA)",
            "![i](vbscript:x)",
            "<javascript:alert(1)>",
            "[r]\n\n[r]: javascript:alert(1)",
            "| a | b |\n|---|---|\n| <script>x</script> | <img src=x onerror=alert(1)> |",
            "| a |\n|---|\n| [x](javascript:alert(1)) |",
            "t[^1]\n\n[^1]: <script>alert(1)</script> <b onclick=x>b</b>",
            "t[^1]\n\n[^1]: [x](data:text/html,x)",
            "<div onmouseover=\"x\">\n\n*md*\n\n</div>",
            "<!-- comment --><iframe src=javascript:x></iframe>",
            "`<script>` and ```\n<script>\n```",
            "[![i](javascript:x)](javascript:y)",
            "&lt;script&gt;",
        ];
        for src in corpus {
            assert_safe(&plain(src));
            assert_safe(&lines(src));
        }
        assert!(plain("<script>x</script>").contains("&lt;script&gt;"));
        assert_eq!(plain("[a](javascript:alert(1))"), "<p>a</p>\n");
    }

    #[test]
    fn allowed_links_pass() {
        assert!(plain("[a](https://x.test/p)").contains("href=\"https://x.test/p\""));
        assert!(plain("[a](http://x.test)").contains("href=\"http://x.test\""));
        assert!(plain("[a](mailto:a@x.test)").contains("href=\"mailto:a@x.test\""));
        assert!(plain("[a](docs/a.md#h)").contains("href=\"docs/a.md#h\""));
        assert!(plain("<https://x.test>").contains("href=\"https://x.test\""));
        assert!(plain("<a@x.test>").contains("href=\"mailto:a@x.test\""));
    }

    #[test]
    fn images_only_from_this_item() {
        let route = "/api/items/it_0123456789/attachments/at_00000000aa";
        assert!(plain("![p](at_00000000aa)").contains(&format!("<img src=\"{route}\" alt=\"p\"")));
        assert!(plain(&format!("![p]({route})")).contains(&format!("<img src=\"{route}\"")));
        // Other item's route, remote image: a link with the alt text.
        let other = "![p](/api/items/it_ffffffffff/attachments/at_00000000aa)";
        assert!(!plain(other).contains("<img"));
        assert!(plain(other).contains(">p</a>"));
        assert_eq!(
            plain("![p](https://x.test/i.png)"),
            "<p><a href=\"https://x.test/i.png\">p</a></p>\n"
        );
        assert_eq!(plain("![p](at_XYZ)"), "<p><a href=\"at_XYZ\">p</a></p>\n");
    }

    #[test]
    fn line_spans() {
        let src = "# H\n\n- a\n- b\n\n| x |\n|---|\n| 1 |\n\n```\ncode\n```\n\n---\n\npara\nmore\n\nr[^1]\n\n[^1]: note\n";
        let out = lines(src).replace('\n', "");
        for want in [
            "<div data-l=\"1-1\"><h1>",
            "<div data-l=\"3-4\"><ul>",
            "<div data-l=\"6-8\"><table>",
            "<div data-l=\"10-12\"><pre>",
            "<div data-l=\"14-14\"><hr />",
            "<div data-l=\"16-17\"><p>para",
            "<div data-l=\"19-19\"><p>r",
            "<div data-l=\"21-21\"><div class=\"footnote-definition\"",
        ] {
            assert!(out.contains(want), "{want} missing in {out}");
        }
        assert_eq!(out.matches("<div data-l=").count(), 8, "{out}");
        assert!(!plain(src).contains("data-l"));
        // No trailing newline still maps the last line.
        assert_eq!(lines("a"), "<div data-l=\"1-1\">\n<p>a</p>\n</div>\n");
    }

    #[test]
    fn ui_and_cli_bytes_equal() {
        let src = "# T\n\n![p](at_00000000aa) [l](https://x.test) <b>x</b>\n\nr[^1]\n\n[^1]: n\n";
        let mode = Mode {
            lines: true,
            item: item(),
        };
        let cache = Cache::default();
        let ui = cache.get(src, mode);
        let cli = render(src, mode);
        assert_eq!(ui.as_bytes(), cli.as_bytes());
        assert!(Arc::ptr_eq(&ui, &cache.get(src, mode)));
    }

    #[test]
    fn cache_cap_evicts_oldest() {
        let cache = Cache::default();
        let mode = Mode {
            lines: false,
            item: item(),
        };
        let big = |n: usize| format!("{n}{}", "x".repeat(1 << 20));
        let first = cache.get(&big(0), mode);
        for n in 1..6 {
            let _ = cache.get(&big(n), mode);
            assert!(cache.bytes() <= CACHE_CAP);
        }
        assert!(
            !Arc::ptr_eq(&first, &cache.get(&big(0), mode)),
            "oldest evicted"
        );
        let last = cache.get(&big(5), mode);
        assert!(Arc::ptr_eq(&last, &cache.get(&big(5), mode)));
        // Larger than the cap: served, not held.
        let huge = "y".repeat(CACHE_CAP + 1);
        let before = cache.bytes();
        assert!(cache.get(&huge, mode).len() > CACHE_CAP);
        assert_eq!(cache.bytes(), before);
    }
}
