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
    /// `data-l="from-to"` per depth-0 block and `data-sl` per-line marks (markdown attachments only).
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
    // R6 range: the depth-0 rule plus trailing lines of only blockquote `>` markers dropped. A
    // line in `code` (sorted source lines holding code text) is content, not markers.
    let mark = |range: std::ops::Range<usize>, code: &[usize]| {
        let mut s = src[range.clone()].trim_end();
        while let Some(cut) = s.rfind('\n') {
            let tail = &s[cut..];
            if !tail.chars().all(|c| c == '>' || c.is_whitespace())
                || code.binary_search(&line(range.start + cut + 1)).is_ok()
            {
                break;
            }
            s = s[..cut].trim_end();
        }
        let to = line((range.start + s.len()).max(range.start + 1) - 1);
        format!("<sl {}-{to}>", line(range.start))
    };

    let mut out: Vec<Event<'_>> = Vec::new();
    let mut closes: Vec<Close> = Vec::new();
    // Per open tag: is it a blockquote (its child blocks get `data-sl`).
    let mut quotes: Vec<bool> = Vec::new();
    // Per open tag: its `data-sl` placeholder in `out`, filled at `End` once its code lines are known.
    let mut pending: Vec<Option<(usize, std::ops::Range<usize>, &str)>> = Vec::new();
    let mut code_lines: Vec<usize> = Vec::new();
    // Next source line of the open code block and whether its line `<span>` is open.
    let mut code: Option<(usize, bool)> = None;
    let mut depth = 0usize;
    // Markdown attachments (spec docs) may open with YAML frontmatter: blanked, so dropped, with
    // offsets kept (E12). pulldown-cmark also matches metadata blocks mid-doc, and any `---` pair
    // at the start: only a leading (after a BOM) YAML-shaped block is dropped, the rest stay text.
    // A leading UTF-8 BOM is never text and hides the block from pulldown-cmark: always blanked.
    let bom = if src.starts_with('\u{feff}') { 3 } else { 0 };
    let front = mode
        .lines
        .then(|| {
            let yaml = OPTIONS.union(Options::ENABLE_YAML_STYLE_METADATA_BLOCKS);
            let doc = &src[bom..];
            match Parser::new_ext(doc, yaml).into_offset_iter().next() {
                Some((Event::Start(Tag::MetadataBlock(_)), r))
                    if r.start == 0 && yaml_like(&doc[r.clone()]) =>
                {
                    Some(bom + r.end)
                }
                _ => None,
            }
        })
        .flatten()
        .unwrap_or(bom);
    let masked: String;
    let body = match front {
        0 => src,
        end => {
            // One ASCII char per byte keeps every later offset valid in `src`.
            let blank = src.as_bytes()[..end]
                .iter()
                .map(|&b| if b == b'\n' { '\n' } else { ' ' });
            masked = blank.chain(src[end..].chars()).collect();
            masked.as_str()
        }
    };
    for (ev, range) in Parser::new_ext(body, OPTIONS).into_offset_iter() {
        let top = mode.lines && depth == 0;
        let in_quote = quotes.last() == Some(&true);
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
                quotes.push(matches!(tag, Tag::BlockQuote(_)));
                let sl = match &tag {
                    Tag::Item | Tag::TableHead | Tag::TableRow => Some(""),
                    Tag::List(_) | Tag::BlockQuote(_) if in_quote => Some("\n"),
                    Tag::Paragraph | Tag::Heading { .. } | Tag::CodeBlock(_) | Tag::Table(_)
                        if in_quote =>
                    {
                        Some("")
                    }
                    _ => None,
                };
                if mode.lines && matches!(tag, Tag::CodeBlock(_)) {
                    code = Some((0, false));
                }
                let (tag, close) = filter(tag, mode.item);
                closes.push(close);
                out.extend(tag.map(Event::Start));
                pending.push(sl.filter(|_| mode.lines).map(|nl| {
                    out.push(Event::Html("".into()));
                    (out.len() - 1, range, nl)
                }));
            }
            Event::Text(text) if code.is_some() => {
                let Some((next, open)) = code.as_mut() else {
                    unreachable!()
                };
                if !*open {
                    *next = line(range.start);
                }
                for seg in text.split_inclusive('\n') {
                    if !*open {
                        out.push(Event::Html(
                            format!("<span data-sl=\"{next}-{next}\">").into(),
                        ));
                        *open = true;
                    }
                    code_lines.push(*next);
                    let body = seg.strip_suffix('\n');
                    out.push(Event::Text(body.unwrap_or(seg).to_owned().into()));
                    if body.is_some() {
                        out.push(Event::Html("</span>\n".into()));
                        *open = false;
                        *next += 1;
                    }
                }
            }
            Event::End(end) => {
                depth -= 1;
                quotes.pop();
                if let Some(Some((ix, range, nl))) = pending.pop() {
                    out[ix] = Event::Html(format!("{}{nl}", mark(range, &code_lines)).into());
                }
                if let Some((_, true)) = code.take() {
                    out.push(Event::Html("</span>".into()));
                }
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
            Event::Rule if mode.lines && in_quote => {
                out.push(Event::Rule);
                out.push(Event::Html(
                    format!("{}\n", mark(range, &code_lines)).into(),
                ));
            }
            ev => out.push(ev),
        }
        if top && leaf {
            out.push(Event::Html("</div>\n".into()));
        }
    }
    let mut html = String::with_capacity(src.len() + src.len() / 2);
    if mode.lines {
        let mut w = Marks(html);
        // Writing into a `String` cannot fail.
        let _ = html::write_html_fmt(&mut w, out.into_iter());
        html = w.0;
    } else {
        html::push_html(&mut html, out.into_iter());
    }
    html.into()
}

/// Turns each trusted `<sl from-to>` write into ` data-sl="from-to"` on the last tag written (DS9).
struct Marks(String);

impl std::fmt::Write for Marks {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        // Escaped text holds no `<`, so only `render` writes a string starting `<sl `.
        let Some(v) = s
            .strip_prefix("<sl ")
            .and_then(|v| v.trim_end().strip_suffix('>'))
        else {
            self.0.push_str(s);
            return Ok(());
        };
        debug_assert!(v.bytes().all(|b| b.is_ascii_digit() || b == b'-'), "{v}");
        let gt = self.0.rfind('>').unwrap_or(self.0.len());
        let at = if self.0[..gt].ends_with(" /") {
            gt - 2
        } else {
            gt
        };
        self.0.insert_str(at, &format!(" data-sl=\"{v}\""));
        Ok(())
    }
}

/// A metadata block (delimiters included) that reads as YAML: a `key:` line first, then only
/// `key:` lines, indented lines, or list items under a key with no value, and no blank line.
/// A key is `[A-Za-z0-9_-]+`, optionally quoted, followed by `:` and a space or the line end.
fn yaml_like(block: &str) -> bool {
    let lines: Vec<&str> = block.trim_end().lines().collect();
    let inner = lines
        .get(1..lines.len().saturating_sub(1))
        .unwrap_or_default();
    // For a `key:` line, whether its value is empty, `None` for any other line.
    let key = |l: &str| {
        let (k, v) = l.split_once(':')?;
        let k = ['"', '\'']
            .iter()
            .find_map(|&q| k.strip_prefix(q)?.strip_suffix(q))
            .unwrap_or(k);
        let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
        (!k.is_empty() && k.bytes().all(ident) && (v.is_empty() || v.starts_with(' ')))
            .then(|| v.trim().is_empty())
    };
    // Whether the last key line had no value, so a list may follow.
    let mut open = false;
    inner.first().is_some_and(|l| key(l).is_some())
        && inner.iter().all(|l| match key(l) {
            Some(empty) => {
                open = empty;
                true
            }
            None if l.starts_with("- ") || *l == "-" => open,
            None => l.starts_with(char::is_whitespace) && !l.trim().is_empty(),
        })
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
            if tag.starts_with("span") {
                assert!(
                    tag.strip_prefix("span data-sl=\"").is_some_and(|v| v
                        .trim_end_matches('"')
                        .bytes()
                        .all(|b| b.is_ascii_digit() || b == b'-')),
                    "<{tag}> in {html}"
                );
            }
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
                    "span",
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
        // With lines, the corpus keeps its marks.
        assert!(lines(corpus[16]).contains("<tr data-sl=\"3-3\">"));
        // A mark in the source is text, never an attribute.
        for (src, want) in [
            ("<sl 1-1>", "<p>&lt;sl 1-1&gt;</p>"),
            ("- <sl 9-9>", "<li data-sl=\"1-1\">&lt;sl 9-9&gt;</li>"),
            ("> <sl 9-9>", "<p data-sl=\"1-1\">&lt;sl 9-9&gt;</p>"),
            (
                "```\n<sl 9-9>\n```",
                "<span data-sl=\"2-2\">&lt;sl 9-9&gt;</span>",
            ),
        ] {
            let html = lines(src);
            assert_safe(&html);
            assert!(html.contains(want), "{want} missing in {html}");
            assert_eq!(
                html.matches("data-sl=").count(),
                usize::from(src != "<sl 1-1>"),
                "{html}"
            );
        }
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

    /// E12: a doc's YAML frontmatter is not body text; later blocks keep their source lines.
    #[test]
    fn frontmatter_dropped_from_docs() {
        let src = "---\nstatus: approved\ntitle: café\n---\n\n# Tasks\n";
        assert_eq!(lines(src), "<div data-l=\"6-6\">\n<h1>Tasks</h1>\n</div>\n");
        // Posts and descriptions keep it as written.
        assert!(plain(src).contains("status: approved"));
    }

    /// E12: a leading `---` block that is not YAML (blank lines, Markdown) renders as before.
    #[test]
    fn leading_rule_pair_kept() {
        let out = lines("---\n# T\n\npara\n---\nrest\n");
        for want in ["<hr />", "<h1>T</h1>", "para", "<p>rest</p>"] {
            assert!(out.contains(want), "{want} missing in {out}");
        }
        // A blank line inside YAML-shaped lines is not frontmatter either.
        assert!(lines("---\na: 1\n\nb: 2\n---\n").contains("a: 1"));
        // Lists and indented continuations are frontmatter.
        let doc = "---\ntags:\n- x\n  - y\nnote: >\n  long\n---\n\nz\n";
        assert_eq!(lines(doc), "<div data-l=\"9-9\">\n<p>z</p>\n</div>\n");
    }

    /// E12: a UTF-8 BOM before the frontmatter does not keep it in the body.
    #[test]
    fn frontmatter_after_bom_dropped() {
        let out = lines("\u{feff}---\nstatus: approved\n---\n\n# Tasks\n");
        assert_eq!(out, "<div data-l=\"5-5\">\n<h1>Tasks</h1>\n</div>\n");
        // A BOM is never body text, with or without frontmatter.
        assert_eq!(
            lines("\u{feff}# H\n"),
            "<div data-l=\"1-1\">\n<h1>H</h1>\n</div>\n"
        );
        assert_eq!(plain("\u{feff}# H\n"), "<h1>H</h1>\n");
    }

    /// E12: a leading `---` pair around one Markdown line keeps it; real spec frontmatter is
    /// dropped and the next block keeps its source line.
    #[test]
    fn frontmatter_cases() {
        // (leading block, text that must stay, or "" when the block is frontmatter)
        for (block, kept) in [
            ("---\n# H: x\n---\n", "<h1>H: x</h1>"),
            ("---\n> Quote: x\n---\n", "Quote: x"),
            ("---\n* item: x\n---\n", "item: x"),
            ("---\n1. Step: one\n---\n", "Step: one"),
            ("---\n**Note**: x\n---\n", "<strong>Note</strong>: x"),
            // A link reference definition renders nothing: both rules stay.
            (
                "---\n[link]: https://x.y\n---\n",
                "<hr />\n</div>\n<div data-l=\"3-3\">\n<hr />",
            ),
            ("---\n| a: b |\n---\n", "| a: b |"),
            ("---\n<div>: x\n---\n", "&lt;div&gt;: x"),
            ("\u{feff}---\n# H: x\n---\n", "<h1>H: x</h1>"),
            // A list item belongs under a key with no value.
            ("---\na: 1\n- x\n---\n", "a: 1"),
            ("---\n- x\nb: 1\n---\n", "b: 1"),
            ("---\nTitle: Intro\n---\n", ""),
            ("---\nstatus: null\nowner: ~\nempty:\n---\n", ""),
            (
                "---\ntitle: \"Spec: one\"\nalias: 'a: b'\n\"quoted\": x\n'k-1_b': y\n---\n",
                "",
            ),
            (
                "---\ncreatedAt: 2026-11-25T10:00:00Z\nupdatedAt: 2026-11-25T10:00:00.123+02:00\n---\n",
                "",
            ),
            (
                "---\nurl: https://example.com:8080/a?b=c\nref: http://x.y/z:1\n---\n",
                "",
            ),
            ("---\nstatus: approved\n...\n", ""),
            (
                "---\r\nstatus: approved\r\ntags:\r\n- a\r\n  - b\r\n---\r\n",
                "",
            ),
            ("\u{feff}---\nstatus: approved\n---\n", ""),
        ] {
            let out = lines(&format!("{block}\nend\n"));
            let end = block.lines().count() + 2;
            let tail = format!("<div data-l=\"{end}-{end}\">\n<p>end</p>\n</div>\n");
            if kept.is_empty() {
                assert_eq!(out, tail, "{block:?}");
            } else {
                assert!(out.starts_with("<div data-l=\"1-"), "{block:?}: {out}");
                assert!(out.contains(kept), "{block:?}: {kept:?} missing in {out}");
                assert!(out.ends_with(&tail), "{block:?}: {out}");
            }
        }
    }

    /// E12: only a block at offset 0 is frontmatter; a mid-doc `---` pair renders as before.
    #[test]
    fn mid_doc_rule_pair_kept() {
        let src = "intro\n\n---\n## Section\n\nbody\n\n---\n\nmore\n";
        let out = lines(src);
        assert!(out.contains("<h2>Section</h2>"), "{out}");
        assert!(out.contains("<p>body</p>"), "{out}");
        assert_eq!(out.matches("<hr />").count(), 2, "{out}");
        // Later blocks keep their source lines.
        let flat = out.replace('\n', "");
        for want in [
            "<div data-l=\"1-1\"><p>intro",
            "<div data-l=\"3-3\"><hr />",
            "<div data-l=\"4-4\"><h2>",
            "<div data-l=\"6-6\"><p>body",
            "<div data-l=\"8-8\"><hr />",
            "<div data-l=\"10-10\"><p>more",
        ] {
            assert!(flat.contains(want), "{want} missing in {flat}");
        }
        // A second metadata-shaped block after real frontmatter stays body text.
        let doc = "---\na: 1\n---\n\nx\n\n---\ny: 2\n---\n";
        assert!(lines(doc).contains("y: 2"), "{}", lines(doc));
        assert!(!lines(doc).contains("a: 1"));
    }

    /// Mixed document: paragraph, nested and task list, table, code, blockquote children, ordered list.
    const MIX: &str = "# H\n\npara *em\nphasis* one\nline two\n\n- a\n  - b\n- [x] c\n\n| x | y |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n\n```rust\nfn a() {}\nlet b;\n```\n\n> q1\n> q2\n>\n> - qa\n> - qb\n>\n> ---\n>\n> > inner\n>\n> ```\n> c1\n> c2\n> ```\n>\n> ## qh\n>\n> | t |\n> |---|\n> | v |\n\n1. one\n2. two\n\nend\n\n    indented\n    code\n";

    /// `lines(MIX)` before R6 marks.
    const MIX_TODAY: &str = "<div data-l=\"1-1\">\n<h1>H</h1>\n</div>\n<div data-l=\"3-5\">\n<p>para <em>em\nphasis</em> one\nline two</p>\n</div>\n<div data-l=\"7-9\">\n<ul>\n<li>a\n<ul>\n<li>b</li>\n</ul>\n</li>\n<li><input disabled=\"\" type=\"checkbox\" checked=\"\"/>\nc</li>\n</ul>\n</div>\n<div data-l=\"11-14\"><table><thead><tr><th>x</th><th>y</th></tr></thead><tbody>\n<tr><td>1</td><td>2</td></tr>\n<tr><td>3</td><td>4</td></tr>\n</tbody></table>\n</div>\n<div data-l=\"16-19\">\n<pre><code class=\"language-rust\">fn a() {}\nlet b;\n</code></pre>\n</div>\n<div data-l=\"21-40\">\n<blockquote>\n<p>q1\nq2</p>\n<ul>\n<li>qa</li>\n<li>qb</li>\n</ul>\n<hr />\n<blockquote>\n<p>inner</p>\n</blockquote>\n<pre><code>c1\nc2\n</code></pre>\n<h2>qh</h2>\n<table><thead><tr><th>t</th></tr></thead><tbody>\n<tr><td>v</td></tr>\n</tbody></table>\n</blockquote>\n</div>\n<div data-l=\"42-43\">\n<ol>\n<li>one</li>\n<li>two</li>\n</ol>\n</div>\n<div data-l=\"45-45\">\n<p>end</p>\n</div>\n<div data-l=\"47-48\">\n<pre><code>indented\ncode\n</code></pre>\n</div>\n";

    /// Output with every R6 mark removed.
    fn unmarked(html: &str) -> String {
        let mut out = html.replace("</span>", "");
        while let Some(i) = out.find(" data-sl=\"") {
            let end = i + 10 + out[i + 10..].find('"').unwrap() + 1;
            out.replace_range(i..end, "");
        }
        out.replace("<span>", "")
    }

    #[test]
    fn per_line_marks() {
        let out = lines(MIX);
        for want in [
            "<li data-sl=\"7-8\">a\n<ul>\n<li data-sl=\"8-8\">b</li>",
            "<li data-sl=\"9-9\"><input disabled=\"\" type=\"checkbox\" checked=\"\"/>\nc</li>",
            "<thead><tr data-sl=\"11-11\"><th>x</th>",
            "<tr data-sl=\"13-13\"><td>1</td>",
            "<tr data-sl=\"14-14\"><td>3</td>",
            "<code class=\"language-rust\"><span data-sl=\"17-17\">fn a() {}</span>\n<span data-sl=\"18-18\">let b;</span>\n</code>",
            "<blockquote>\n<p data-sl=\"21-22\">q1\nq2</p>\n<ul data-sl=\"24-25\">\n<li data-sl=\"24-24\">qa</li>\n<li data-sl=\"25-25\">qb</li>",
            "<hr data-sl=\"27-27\" />\n<blockquote data-sl=\"29-29\">\n<p data-sl=\"29-29\">inner</p>",
            "<pre><code data-sl=\"31-34\"><span data-sl=\"32-32\">c1</span>\n<span data-sl=\"33-33\">c2</span>\n</code></pre>",
            "<h2 data-sl=\"36-36\">qh</h2>\n<table data-sl=\"38-40\"><thead><tr data-sl=\"38-38\">",
            "<tr data-sl=\"40-40\"><td>v</td></tr>",
            "<li data-sl=\"42-42\">one</li>\n<li data-sl=\"43-43\">two</li>",
            "<pre><code><span data-sl=\"47-47\">indented</span>\n<span data-sl=\"48-48\">code</span>\n</code>",
        ] {
            assert!(out.contains(want), "{want:?} missing in {out}");
        }
        // Paragraphs outside a blockquote carry no per-line attribute (DS10).
        assert!(out.contains("<p>para <em>em"), "{out}");
        assert!(out.contains("<p>end</p>"), "{out}");
        assert_eq!(out.matches("data-sl=").count(), 26, "{out}");
        assert_safe(&out);
        // A trailing code line of only `>` is content, not a quote marker line.
        for (src, want) in [
            ("- a\n\n      x\n      >\n", "<li data-sl=\"1-4\">"),
            (">     x\n>     >\n", "<code data-sl=\"1-2\">"),
            // A trailing marker line of a quote nested inside the block is not content.
            ("- a\n  > b\n  >\n", "<li data-sl=\"1-2\">"),
            (
                "> - a\n>   > b\n>   >\n",
                "<ul data-sl=\"1-2\">\n<li data-sl=\"1-2\">",
            ),
        ] {
            let out = lines(src);
            assert!(out.contains(want), "{want:?} missing in {out}");
        }
    }

    #[test]
    fn depth0_wrappers_unchanged() {
        let out = lines(MIX);
        let wrappers = |h: &str| -> Vec<String> {
            h.match_indices("<div data-l=")
                .map(|(i, _)| h[i..i + h[i..].find('>').unwrap() + 1].to_owned())
                .collect()
        };
        assert_eq!(wrappers(&out), wrappers(MIX_TODAY));
        assert_eq!(unmarked(&out), MIX_TODAY);
    }

    #[test]
    fn no_marks_without_lines() {
        assert!(!plain(MIX).contains("data-sl"));
        assert!(!plain(MIX).contains("<span"));
        assert_eq!(plain(MIX), unmarked(&plain(MIX)));
    }

    #[test]
    fn paragraph_breaks_match_source_lines() {
        for (src, want) in [
            ("a\nb\nc", "<p>a\nb\nc</p>"),
            ("a  \nb\\\nc", "<p>a<br />\nb<br />\nc</p>"),
            (
                "a *b\nc* **d\ne** f",
                "<p>a <em>b\nc</em> <strong>d\ne</strong> f</p>",
            ),
            (
                "[a\nb](https://x.test) c\nd",
                "<p><a href=\"https://x.test\">a\nb</a> c\nd</p>",
            ),
            ("> a\n> b  \n> c", "<p data-sl=\"1-3\">a\nb<br />\nc</p>"),
        ] {
            let out = lines(src);
            assert!(out.contains(want), "{want:?} missing in {out}");
            let p = &out[out.find("<p").unwrap()..out.find("</p>").unwrap()];
            assert_eq!(p.matches('\n').count() + 1, src.lines().count(), "{src:?}");
        }
        // A break inside a code span renders as a space: fewer breaks than lines.
        let out = lines("a `b\nc` d");
        assert!(out.contains("<p>a <code>b c</code> d</p>"), "{out}");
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
