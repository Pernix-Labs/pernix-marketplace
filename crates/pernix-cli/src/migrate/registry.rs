//! Foreman `registry.md` (R7.1, D5 registry table): `repo | worktree | task | plan | status`
//! rows. Pure.

use super::report::Skip;

pub const PATH: &str = "registry.md";
const HEADER: [&str; 5] = ["repo", "worktree", "task", "plan", "status"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub line: u32,
    /// The row verbatim (R7.5).
    pub raw: Box<str>,
    pub repo: Box<str>,
    pub worktree: Box<str>,
    pub task: Box<str>,
    pub plan: Box<str>,
    pub status: Box<str>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Registry {
    pub rows: Vec<Row>,
    pub skips: Vec<Skip>,
}

/// Cells of a `| a | b |` line, trimmed; `None` when the line is not a table line.
fn cells(l: &str) -> Option<Vec<&str>> {
    let t = l.trim();
    let inner = t.strip_prefix('|')?;
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    Some(inner.split('|').map(str::trim).collect())
}

pub fn parse(bytes: &[u8]) -> Registry {
    let mut out = Registry::default();
    let Ok(text) = std::str::from_utf8(bytes) else {
        out.skips.push(Skip::new(PATH, None, None, "not UTF-8"));
        return out;
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut comment: Option<u32> = None;
    let skip = |a: u32, b: Option<u32>, r: &str, out: &mut Registry| {
        out.skips.push(Skip::new(PATH, Some(a), b, r));
    };
    for (i, raw) in text.split('\n').enumerate() {
        let no = u32::try_from(i + 1).unwrap_or(u32::MAX);
        let l = raw.strip_suffix('\r').unwrap_or(raw);
        let t = l.trim();
        if let Some(start) = comment {
            if t.contains("-->") {
                comment = None;
                skip(start, Some(no), "comment", &mut out);
            }
            continue;
        }
        if t.starts_with("<!--") {
            if t.contains("-->") {
                skip(no, None, "comment", &mut out);
            } else {
                comment = Some(no);
            }
            continue;
        }
        if t.is_empty() {
            continue;
        }
        if t.starts_with("foreman run:") {
            skip(no, None, "foreman run header", &mut out);
            continue;
        }
        let Some(c) = cells(l) else {
            skip(no, None, "not a registry row", &mut out);
            continue;
        };
        if c.iter()
            .all(|c| !c.is_empty() && c.bytes().all(|b| b == b'-' || b == b':'))
        {
            continue;
        }
        if c.len() == HEADER.len() && c.iter().zip(HEADER).all(|(a, b)| a.eq_ignore_ascii_case(b)) {
            skip(no, None, "table header", &mut out);
            continue;
        }
        let [repo, worktree, task, plan, status] = c[..] else {
            skip(no, None, "malformed row", &mut out);
            continue;
        };
        out.rows.push(Row {
            line: no,
            raw: l.into(),
            repo: repo.into(),
            worktree: worktree.into(),
            task: task.into(),
            plan: plan.into(),
            status: status.into(),
        });
    }
    if let Some(start) = comment {
        skip(start, None, "comment", &mut out);
    }
    out
}
