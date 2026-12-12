//! Foreman `plan.md` (R5, R6, D5): `## Queue` entries, `## Candidates` and `## Human-owned`
//! bullets, the `Pernix charter` and `Standing human rulings` sections (project-store D10);
//! every other section is reported. Pure.

use pernix_model::text::{check_body, check_quote};
use pernix_model::wire::MigrateItem;
use pernix_model::{Assignee, ItemType, Millis, Status};
use pernix_rules::Fnv;

use super::group::title_of;
use super::report::Skip;
use super::specs::day;

pub const PATH: &str = "plan.md";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub plan: Box<str>,
    /// `vehicle:` value, for routing (D6).
    pub vehicle: Option<Box<str>>,
    pub line: u32,
    /// DISPATCHED.
    pub active: bool,
    /// HOLD.
    pub hold: bool,
    pub item: MigrateItem,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BulletKind {
    Candidate,
    Human,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bullet {
    pub kind: BulletKind,
    pub line: u32,
    pub item: MigrateItem,
}

/// `Pernix charter…` section: heading line, last non-blank line, body verbatim (D10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Charter {
    pub start: u32,
    pub end: u32,
    pub text: Box<str>,
}

/// One top-level bullet of `Standing human rulings…` (D10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ruling {
    pub line: u32,
    pub quote: Box<str>,
    pub given: Option<Millis>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub queue: Vec<Entry>,
    pub bullets: Vec<Bullet>,
    pub charter: Option<Charter>,
    pub rulings: Vec<Ruling>,
    pub skips: Vec<Skip>,
}

fn n(i: usize) -> u32 {
    u32::try_from(i + 1).unwrap_or(u32::MAX)
}

/// Section: heading text (or the title line for the part before the first `##`), first and
/// last 1-based lines, body lines with their numbers.
struct Section<'a> {
    heading: &'a str,
    start: u32,
    end: u32,
    lines: Vec<(u32, &'a str)>,
}

/// Lines with HTML comment lines removed (R6.1); a multi-line comment drops every line.
fn uncommented(text: &str) -> Vec<(u32, &str)> {
    let mut out = Vec::new();
    let mut open = false;
    for (i, raw) in text.split('\n').enumerate() {
        let l = raw.strip_suffix('\r').unwrap_or(raw);
        let t = l.trim();
        if open {
            open = !t.contains("-->");
            continue;
        }
        if t.starts_with("<!--") {
            open = !t.contains("-->");
            continue;
        }
        out.push((n(i), l));
    }
    out
}

fn sections(text: &str) -> Vec<Section<'_>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out: Vec<Section<'_>> = Vec::new();
    for (no, l) in uncommented(text) {
        if let Some(h) = l.strip_prefix("## ") {
            out.push(Section {
                heading: h.trim(),
                start: no,
                end: no,
                lines: Vec::new(),
            });
            continue;
        }
        if out.is_empty() {
            out.push(Section {
                heading: "",
                start: no,
                end: no,
                lines: Vec::new(),
            });
        }
        if let Some(s) = out.last_mut() {
            if s.heading.is_empty()
                && s.lines.iter().all(|(_, l)| l.trim().is_empty())
                && let Some(t) = l.strip_prefix("# ")
            {
                s.heading = t.trim();
            }
            if !l.trim().is_empty() {
                s.end = no;
            }
            s.lines.push((no, l));
        }
    }
    // A preamble of blank lines only is no section.
    out.retain(|s| {
        !(s.start == 1 && s.heading.is_empty() && s.lines.iter().all(|(_, l)| l.trim().is_empty()))
    });
    out
}

/// Parses plan.md. Non-UTF-8 is one skip of the whole file.
pub fn parse(bytes: &[u8]) -> Plan {
    let mut out = Plan::default();
    let Ok(text) = std::str::from_utf8(bytes) else {
        out.skips.push(Skip::new(PATH, None, None, "not UTF-8"));
        return out;
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let all = sections(text);
    for (i, s) in all.iter().enumerate() {
        match s.heading {
            "Queue" => queue(s, &mut out),
            "Candidates" => bullets(s, BulletKind::Candidate, &mut out),
            "Human-owned" => bullets(s, BulletKind::Human, &mut out),
            h if h.starts_with("Pernix charter") => {
                let next = all.get(i + 1).map(|n| n.start);
                let c = charter(text, s.start, next);
                let skip = |why| Skip::new(PATH, Some(c.start), Some(c.end), why);
                if out.charter.is_some() {
                    out.skips.push(skip("second charter section not migrated"));
                } else if check_body(&c.text).is_err() {
                    out.skips.push(skip("charter over 65536 B not migrated"));
                } else {
                    out.charter = Some(c);
                }
            }
            h if h.starts_with("Standing human rulings") => {
                let next = all.get(i + 1).map(|n| n.start);
                rulings(s, &raw_lines(text, s.start, next), &mut out);
            }
            h => {
                let h = if h.is_empty() { "header" } else { h };
                out.skips.push(Skip::new(
                    PATH,
                    Some(s.start),
                    Some(s.end),
                    format!("section \"{h}\" not migrated"),
                ));
            }
        }
    }
    out
}

/// Raw lines (numbered) after heading `start` up to the next section (or EOF), HTML comment
/// lines included.
fn raw_lines(text: &str, start: u32, next: Option<u32>) -> Vec<(u32, &str)> {
    let lines: Vec<&str> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let from = usize::try_from(start).unwrap_or(usize::MAX);
    let to = next.map_or(lines.len(), |n| {
        usize::try_from(n - 1).unwrap_or(usize::MAX)
    });
    lines
        .get(from..to.max(from))
        .unwrap_or(&[])
        .iter()
        .enumerate()
        .map(|(i, l)| (n(from + i), *l))
        .collect()
}

/// Raw lines after heading `start` up to the next section (or EOF), trailing blank lines
/// dropped. Raw, so HTML comment lines stay (R10.1).
fn charter(text: &str, start: u32, next: Option<u32>) -> Charter {
    let body: Vec<&str> = raw_lines(text, start, next)
        .into_iter()
        .map(|(_, l)| l)
        .collect();
    let keep = body
        .iter()
        .rposition(|l| !l.trim().is_empty())
        .map_or(0, |i| i + 1);
    Charter {
        start,
        end: start + u32::try_from(keep).unwrap_or(0),
        text: body[..keep].join("\n").into(),
    }
}

/// First `(YYYY-MM-DD)` in `h` at `T00:00:00Z`.
fn heading_date(h: &str) -> Option<Millis> {
    h.match_indices('(').find_map(|(i, _)| {
        let d = h.get(i + 1..i + 11)?;
        (h.get(i + 11..i + 12) == Some(")"))
            .then(|| day(d))
            .flatten()
    })
}

/// Each top-level `- ` bullet plus its indented continuation lines is one ruling, an indented
/// HTML comment in the continuation kept verbatim; every other non-blank line, and each comment
/// block outside a bullet, is skipped by line number (R10.2). `lines` are the raw section lines.
fn rulings(s: &Section<'_>, lines: &[(u32, &str)], out: &mut Plan) {
    let given = heading_date(s.heading);
    let mut cur: Option<(u32, Vec<&str>)> = None;
    let flush = |c: Option<(u32, Vec<&str>)>, out: &mut Plan| {
        if let Some((line, ls)) = c {
            let end = ls
                .iter()
                .rposition(|l| !l.trim().is_empty())
                .map_or(1, |i| i + 1);
            // An empty bullet would be a refused quote.
            if ls[0].trim().is_empty() && end == 1 {
                return not_migrated(line, out);
            }
            let quote = ls[..end].join("\n");
            if check_quote(&quote).is_err() {
                return out.skips.push(Skip::new(
                    PATH,
                    Some(line),
                    None,
                    "ruling over 8192 B not migrated",
                ));
            }
            out.rulings.push(Ruling {
                line,
                quote: quote.into(),
                given,
            });
        }
    };
    // First line of an open comment block outside a bullet.
    let mut block: Option<u32> = None;
    // An open comment block inside a bullet's continuation.
    let mut inner = false;
    for &(no, l) in lines {
        let t = l.trim();
        if inner {
            if let Some((_, ls)) = cur.as_mut() {
                ls.push(l);
            }
            inner = !t.contains("-->");
            continue;
        }
        if let Some(start) = block {
            if t.contains("-->") {
                comment_skip(start, no, out);
                block = None;
            }
            continue;
        }
        if t.starts_with("<!--") {
            let open = !t.contains("-->");
            if let Some((_, ls)) = cur.as_mut().filter(|_| l.starts_with([' ', '\t'])) {
                ls.push(l);
                inner = open;
            } else {
                flush(cur.take(), out);
                if open {
                    block = Some(no);
                } else {
                    comment_skip(no, no, out);
                }
            }
            continue;
        }
        if let Some(q) = l.strip_prefix("- ") {
            flush(cur.take(), out);
            cur = Some((no, vec![q]));
        } else if t.is_empty() || (l.starts_with([' ', '\t']) && cur.is_some()) {
            if let Some((_, ls)) = cur.as_mut() {
                ls.push(l);
            }
        } else {
            flush(cur.take(), out);
            not_migrated(no, out);
        }
    }
    // An unclosed comment runs to the section end, as `uncommented` reads it.
    if let Some(start) = block {
        comment_skip(start, lines.last().map_or(start, |&(no, _)| no), out);
    }
    flush(cur, out);
}

/// A comment line or block outside a bullet: one `line not migrated` skip.
fn comment_skip(start: u32, end: u32, out: &mut Plan) {
    let end = (end > start).then_some(end);
    out.skips
        .push(Skip::new(PATH, Some(start), end, "line not migrated"));
}

fn not_migrated(no: u32, out: &mut Plan) {
    out.skips
        .push(Skip::new(PATH, Some(no), None, "line not migrated"));
}

/// `### <PlanId> <name> — <STATE>`.
fn heading(h: &str) -> Option<(&str, &str, &str)> {
    let (left, state) = h.rsplit_once(" — ")?;
    let left = left.trim();
    let (id, name) = left.split_once(' ').unwrap_or((left, ""));
    (!id.is_empty()).then_some((id, name.trim(), state.trim()))
}

fn queue(s: &Section<'_>, out: &mut Plan) {
    let mut cur: Option<(u32, &str, Vec<&str>)> = None;
    let flush = |c: Option<(u32, &str, Vec<&str>)>, out: &mut Plan| {
        if let Some((no, h, kv)) = c {
            entry(no, h, &kv, out);
        }
    };
    for &(no, l) in &s.lines {
        if let Some(h) = l.strip_prefix("### ") {
            flush(cur.take(), out);
            cur = Some((no, h.trim(), vec![l]));
        } else if let Some((_, _, kv)) = cur.as_mut() {
            if key_value(l).is_some() {
                kv.push(l);
            } else if !l.trim().is_empty() {
                not_migrated(no, out);
            }
        } else if !l.trim().is_empty() {
            not_migrated(no, out);
        }
    }
    flush(cur, out);
}

/// `- key: value` (key one word).
fn key_value(l: &str) -> Option<(&str, &str)> {
    let (k, v) = l.strip_prefix("- ")?.split_once(':')?;
    let k = k.trim();
    (!k.is_empty() && !k.contains(char::is_whitespace)).then_some((k, v.trim()))
}

fn entry(no: u32, h: &str, lines: &[&str], out: &mut Plan) {
    let Some((id, name, state)) = heading(h) else {
        out.skips
            .push(Skip::new(PATH, Some(no), None, "malformed queue heading"));
        return;
    };
    let (status, human_go, active) = match state {
        "NEEDS-GO" | "HOLD" => (Status::Draft, false, false),
        "DISPATCHED" => (Status::Planned, true, true),
        s => {
            out.skips.push(Skip::new(
                PATH,
                Some(no),
                None,
                format!("unknown state {s}"),
            ));
            return;
        }
    };
    let get = |k: &str| {
        lines
            .iter()
            .filter_map(|l| key_value(l))
            .find(|(key, _)| *key == k)
            .map(|(_, v)| v)
    };
    let vehicle = get("vehicle");
    let created = get("added").and_then(|v| day(v.get(..10)?));
    let ty = if vehicle.is_some_and(|v| v.starts_with("spec")) {
        ItemType::Spec
    } else {
        ItemType::Task
    };
    out.queue.push(Entry {
        plan: id.into(),
        vehicle: vehicle.map(Into::into),
        line: no,
        active,
        hold: state == "HOLD",
        item: item(
            format!("plan:{id}"),
            no,
            ty,
            status,
            human_go,
            Assignee::None,
            title_of(name, id),
            lines.join("\n"),
            created,
        ),
    });
}

#[allow(clippy::too_many_arguments)]
fn item(
    source: String,
    line: u32,
    ty: ItemType,
    status: Status,
    human_go: bool,
    assignee: Assignee,
    title: Box<str>,
    description: String,
    created: Option<Millis>,
) -> MigrateItem {
    MigrateItem {
        source: source.into(),
        also: Box::new([]),
        origin: format!("{PATH}:{line}").into(),
        ty,
        created_status: status,
        status,
        human_go,
        assignee,
        title,
        description: description.into(),
        outcome: None,
        created,
        ended: None,
        docs: [None, None, None],
        files: Box::new([]),
    }
}

/// Trimmed, whitespace runs collapsed to one space (D2).
pub fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn bullets(s: &Section<'_>, kind: BulletKind, out: &mut Plan) {
    let mut cur: Option<(u32, Vec<&str>)> = None;
    for &(no, l) in &s.lines {
        if l.starts_with("- ") || l.starts_with("* ") {
            if let Some((start, ls)) = cur.take() {
                bullet(kind, start, &ls, out);
            }
            cur = Some((no, vec![l]));
        } else if let Some((_, ls)) = cur.as_mut() {
            ls.push(l);
        } else if !l.trim().is_empty() {
            not_migrated(no, out);
        }
    }
    if let Some((start, ls)) = cur {
        bullet(kind, start, &ls, out);
    }
}

/// `(YYYY-MM-DD` at the start of `s` -> (date, rest after the closing `)`).
fn leading_date(s: &str) -> Option<(Millis, &str)> {
    let rest = s.strip_prefix('(')?;
    let t = day(rest.get(..10)?)?;
    let after = rest.get(10..)?;
    Some((
        t,
        after.split_once(')').map_or(after, |(_, r)| r).trim_start(),
    ))
}

/// `Added YYYY-MM-DD` anywhere in `s`.
fn added(s: &str) -> Option<Millis> {
    s.match_indices("Added ")
        .find_map(|(i, m)| day(s.get(i + m.len()..i + m.len() + 10)?))
}

/// First sentence: up to the first `. ` (period kept), else the first line.
fn first_sentence(s: &str) -> &str {
    let line = s.lines().next().unwrap_or("");
    line.find(". ")
        .map_or(line, |i| line.get(..=i).unwrap_or(line))
        .trim()
}

fn bullet(kind: BulletKind, no: u32, lines: &[&str], out: &mut Plan) {
    let end = lines
        .iter()
        .rposition(|l| !l.trim().is_empty())
        .map_or(1, |i| i + 1);
    let text = lines.get(..end).unwrap_or(lines).join("\n");
    let body = text.get(2..).unwrap_or("").trim_start();
    let hash = Fnv::new().bytes(normalize(&text).as_bytes()).finish();
    let (source, status, human_go, assignee, created, rest) = match kind {
        BulletKind::Candidate => {
            let (created, rest) = leading_date(body).map_or((None, body), |(t, r)| (Some(t), r));
            (
                format!("cand:{hash:016x}"),
                Status::Draft,
                false,
                Assignee::None,
                created,
                rest,
            )
        }
        BulletKind::Human => (
            format!("human:{hash:016x}"),
            Status::Planned,
            true,
            Assignee::Human,
            added(&text),
            body,
        ),
    };
    let fallback = source.clone();
    out.bullets.push(Bullet {
        kind,
        line: no,
        item: item(
            source,
            no,
            ItemType::Task,
            status,
            human_go,
            assignee,
            title_of(first_sentence(rest), &fallback),
            text,
            created,
        ),
    });
}
