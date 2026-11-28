//! `docs/specs/*` to Spec records (R4, D5 spec table). Pure: the caller reads the bytes.

use std::path::Path;

use pernix_model::wire::{MigrateDoc, MigrateFile, MigrateItem, MigrateOutcome};
use pernix_model::{Assignee, DocGate, ItemType, Millis, Status, text::check_file_name};

use super::group::title_of;
use super::report::{Skip, Warn};
use crate::media::{self, HEAD, Refused};

/// One file of a spec dir. `bytes` may be empty when `len` is over `FILE_MAX` (not read).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileIn {
    pub name: Box<str>,
    pub len: u64,
    pub bytes: Vec<u8>,
}

/// One entry directly under `docs/specs/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Dir {
        name: Box<str>,
        files: Vec<FileIn>,
        /// Subdirectory names (not migrated).
        dirs: Vec<Box<str>>,
    },
    File(Box<str>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecDir {
    pub name: Box<str>,
    pub slug: Box<str>,
    pub item: MigrateItem,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Specs {
    /// Spec dirs by name.
    pub dirs: Vec<SpecDir>,
    pub skips: Vec<Skip>,
    pub warnings: Vec<Warn>,
}

pub const ROOT: &str = "docs/specs";
const DOCS: [&str; 3] = ["requirements.md", "design.md", "tasks.md"];

/// `YYYY-MM-DD-<kebab-slug>` -> (date at 00:00:00Z, slug).
pub fn spec_name(name: &str) -> Option<(Millis, &str)> {
    let date = name.get(..10)?;
    let slug = name.get(10..)?.strip_prefix('-')?;
    let digits = date.bytes().enumerate().all(|(i, b)| {
        if i == 4 || i == 7 {
            b == b'-'
        } else {
            b.is_ascii_digit()
        }
    });
    let kebab = !slug.is_empty()
        && slug.split('-').all(|w| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        });
    if !digits || !kebab {
        return None;
    }
    Some((day(date)?, slug))
}

/// Strict `YYYY-MM-DDTHH:MM:SSZ`, years 0000-9999 (same answers as the store's parser).
pub fn parse_utc_seconds(s: &str) -> Option<Millis> {
    let b = s.as_bytes();
    let sep = [
        (4, b'-'),
        (7, b'-'),
        (10, b'T'),
        (13, b':'),
        (16, b':'),
        (19, b'Z'),
    ];
    if b.len() != 20 || !sep.iter().all(|&(i, c)| b[i] == c) {
        return None;
    }
    let field = |from: usize, to: usize| {
        let d = &b[from..to];
        d.iter()
            .all(u8::is_ascii_digit)
            .then(|| d.iter().fold(0, |n, c| n * 10 + i64::from(c - b'0')))
    };
    let (y, mo, d) = (field(0, 4)?, field(5, 7)?, field(8, 10)?);
    let (h, mi, sec) = (field(11, 13)?, field(14, 16)?, field(17, 19)?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let month_days = match mo {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=12).contains(&mo) || !(1..=month_days).contains(&d) || h > 23 || mi > 59 || sec > 59 {
        return None;
    }
    // Days from civil (Hinnant), epoch 1970-01-01.
    let ya = if mo <= 2 { y - 1 } else { y };
    let era = ya.div_euclid(400);
    let yoe = ya - era * 400;
    let doy = (153 * ((mo + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(Millis(
        days * 86_400_000 + ((h * 60 + mi) * 60 + sec) * 1000,
    ))
}

/// `YYYY-MM-DD` at `00:00:00Z`.
pub fn day(date: &str) -> Option<Millis> {
    parse_utc_seconds(&format!("{date}T00:00:00Z"))
}

/// Frontmatter `key: value` pairs between a first-line `---` and the next `---`.
/// `None` when the file has no frontmatter. Each pair carries its 1-based line.
pub fn frontmatter(text: &str) -> Option<Vec<(u32, &str, &str)>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l));
    if lines.next()? != "---" {
        return None;
    }
    let mut out = Vec::new();
    for (l, no) in lines.zip(2..) {
        if l == "---" {
            return Some(out);
        }
        if let Some((k, v)) = l.split_once(':') {
            let v = v.split(" #").next().unwrap_or("").trim();
            out.push((no, k.trim(), v.trim_matches(['"', '\''])));
        }
    }
    None
}

struct Front {
    gate: DocGate,
    created: Option<Millis>,
    updated: Option<Millis>,
    approved: Option<Millis>,
    completed: Option<Millis>,
}

fn front(path: &str, text: &str, warnings: &mut Vec<Warn>) -> Front {
    let mut f = Front {
        gate: DocGate::Draft,
        created: None,
        updated: None,
        approved: None,
        completed: None,
    };
    let Some(pairs) = frontmatter(text) else {
        warnings.push(Warn::new(path, Some(1), "no frontmatter, gate draft"));
        return f;
    };
    let get = |k: &str| {
        pairs
            .iter()
            .find(|(_, key, _)| *key == k)
            .map(|&(no, _, v)| (no, v))
    };
    let mut time = |k: &str| match get(k) {
        None | Some((_, "" | "null" | "~")) => None,
        Some((no, v)) => {
            let t = parse_utc_seconds(v);
            if t.is_none() {
                warnings.push(Warn::new(
                    path,
                    Some(no),
                    format!("{k} {v:?} is not YYYY-MM-DDTHH:MM:SSZ"),
                ));
            }
            t
        }
    };
    f.created = time("createdAt");
    f.updated = time("updatedAt");
    f.approved = time("approvedAt");
    f.completed = time("completedAt");
    f.gate = match get("status") {
        Some((_, "draft")) => DocGate::Draft,
        Some((_, "pending-review")) => DocGate::PendingReview,
        Some((_, "approved")) => DocGate::Approved,
        Some((no, s)) => {
            warnings.push(Warn::new(
                path,
                Some(no),
                format!("unknown status {s:?}, gate draft"),
            ));
            DocGate::Draft
        }
        None => {
            warnings.push(Warn::new(path, None, "no status, gate draft"));
            DocGate::Draft
        }
    };
    f
}

/// The UTF-8 text of `f`, or the skip reason (R4.9, DD2, file name check).
fn text_of(f: &FileIn) -> Result<&str, String> {
    if check_file_name(&f.name).is_err() {
        return Err("file name not allowed".into());
    }
    let head = f.bytes.get(..HEAD.min(f.bytes.len())).unwrap_or_default();
    match media::sniff(Path::new(&*f.name), head, f.len) {
        Err(Refused::Svg) => return Err("SVG not migrated".into()),
        Err(Refused::TooLarge { limit }) => return Err(format!("over FILE_MAX ({limit} B)")),
        Err(Refused::NotImage) | Ok(_) => {}
    }
    std::str::from_utf8(&f.bytes).map_err(|_| "not UTF-8".into())
}

/// Parses every entry; spec dirs come back sorted by name.
pub fn parse(entries: &[Entry]) -> Specs {
    let mut out = Specs::default();
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| name(a).cmp(name(b)));
    for e in sorted {
        match e {
            Entry::File(n) => out.skips.push(Skip::new(
                &format!("{ROOT}/{n}"),
                None,
                None,
                "not a spec dir",
            )),
            Entry::Dir { name, files, dirs } => match spec_name(name) {
                None => out.skips.push(Skip::new(
                    &format!("{ROOT}/{name}"),
                    None,
                    None,
                    "not a spec dir",
                )),
                Some((date, slug)) => {
                    let item = spec_dir(name, date, files, dirs, &mut out);
                    out.dirs.push(SpecDir {
                        name: name.clone(),
                        slug: slug.into(),
                        item,
                    });
                }
            },
        }
    }
    out
}

fn name(e: &Entry) -> &str {
    match e {
        Entry::Dir { name, .. } | Entry::File(name) => name,
    }
}

fn spec_dir(
    name: &str,
    date: Millis,
    files: &[FileIn],
    dirs: &[Box<str>],
    out: &mut Specs,
) -> MigrateItem {
    let dir = format!("{ROOT}/{name}");
    let mut sorted_dirs: Vec<&Box<str>> = dirs.iter().collect();
    sorted_dirs.sort();
    for d in sorted_dirs {
        out.skips.push(Skip::new(
            &format!("{dir}/{d}"),
            None,
            None,
            "subdirectory not migrated",
        ));
    }
    let mut sorted: Vec<&FileIn> = files.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut docs: [Option<MigrateDoc>; 3] = [None, None, None];
    let mut others = Vec::new();
    let mut title = None;
    let mut completed = None;
    let mut origin = None;
    for f in sorted {
        let path = format!("{dir}/{}", f.name);
        let text = match text_of(f) {
            Ok(t) => t,
            Err(reason) => {
                out.skips.push(Skip::new(&path, None, None, reason));
                continue;
            }
        };
        let file = MigrateFile {
            name: f.name.clone(),
            text: text.into(),
        };
        let Some(k) = DOCS.iter().position(|d| **d == *f.name) else {
            others.push(file);
            continue;
        };
        let fm = front(&path, text, &mut out.warnings);
        if k == 0 {
            title = text.split('\n').enumerate().find_map(|(i, l)| {
                let t = l
                    .trim_end_matches('\r')
                    .strip_prefix("# Requirements:")?
                    .trim();
                Some((t.to_owned(), i + 1))
            });
        }
        if k == 2 {
            completed = fm.completed;
            tasks_warnings(&path, f, completed.is_some(), &mut out.warnings);
        }
        let line = if k == 0 {
            title.as_ref().map_or(1, |t| t.1)
        } else {
            1
        };
        origin.get_or_insert_with(|| format!("{path}:{line}"));
        if let Some(slot) = docs.get_mut(k) {
            *slot = Some(MigrateDoc {
                file,
                gate: fm.gate,
                created_at: fm.created,
                updated_at: fm.updated,
                approved_at: fm.approved,
            });
        }
    }
    let any_doc = docs.iter().any(Option::is_some);
    let created = docs
        .iter()
        .flatten()
        .filter_map(|d| d.created_at)
        .min()
        .unwrap_or(date);
    let (created_status, status, outcome) = match (completed, any_doc) {
        (Some(_), _) => (Status::Planned, Status::Done, Some(MigrateOutcome::Merged)),
        (None, true) => (Status::Planned, Status::Planned, None),
        (None, false) => (Status::Draft, Status::Draft, None),
    };
    let slug = name.get(11..).unwrap_or(name);
    MigrateItem {
        source: format!("spec:{name}").into(),
        also: Box::new([]),
        origin: origin.unwrap_or_else(|| format!("{dir}:1")).into(),
        ty: ItemType::Spec,
        created_status,
        status,
        human_go: any_doc,
        assignee: Assignee::None,
        title: title_of(title.as_ref().map_or("", |t| t.0.as_str()), slug),
        description: "".into(),
        outcome,
        created: Some(created),
        ended: completed,
        docs,
        files: others.into(),
    }
}

/// R4.6: tasks.md through the one parser; issues and "all ticked, no completedAt" warn.
fn tasks_warnings(path: &str, f: &FileIn, completed: bool, warnings: &mut Vec<Warn>) {
    match pernix_rules::tasks::parse_bytes(&f.bytes) {
        Err(i) => warnings.push(Warn::new(path, i.line, i.message)),
        Ok(p) => {
            for i in &p.issues {
                warnings.push(Warn::new(path, i.line, i.message.clone()));
            }
            if !completed && !p.tasks.is_empty() && p.tasks.iter().all(|t| t.ticked) {
                warnings.push(Warn::new(path, None, "all boxes ticked, no completedAt"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_utc_seconds;

    #[test]
    fn utc_seconds_matches_the_store_parser() {
        let cases = [
            "1970-01-01T00:00:00Z",
            "2026-11-28T12:34:56Z",
            "0000-01-01T00:00:00Z",
            "9999-12-31T23:59:59Z",
            "1969-12-31T23:59:59Z",
            "2024-02-29T00:00:00Z",
            "2000-02-29T00:00:00Z",
            "1900-02-29T00:00:00Z",
            "2023-02-29T00:00:00Z",
            "2026-04-31T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-00-01T00:00:00Z",
            "2026-01-00T00:00:00Z",
            "2026-01-01T24:00:00Z",
            "2026-01-01T00:60:00Z",
            "2026-01-01T00:00:60Z",
            "2026-01-01T00:00:00",
            "2026-01-01T00:00:00.000Z",
            "2026-01-01 00:00:00Z",
            "2026-1-01T00:00:00Z",
            "+026-01-01T00:00:00Z",
            "2026-01-01T00:00:0aZ",
            "2026-01-01",
            "",
            "0",
        ];
        for s in cases {
            assert_eq!(
                parse_utc_seconds(s),
                pernix_store::parse_utc_seconds(s),
                "{s:?}"
            );
        }
        assert!(parse_utc_seconds("2026-11-28T12:34:56Z").is_some());
    }
}
