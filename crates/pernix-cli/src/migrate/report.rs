//! Migrate report (D8): one line per item, project part (project-store D10), collision, skip
//! and warning, then the counts line.
//! Paths are relative to the repo (`docs/specs/...`) or the foreman dir (`plan.md`,
//! `registry.md`), never absolute.

use std::fmt::Write as _;

use pernix_model::wire::MigrateStatus;
use pernix_model::{ItemId, ItemType, Status};
use serde::Serialize;

/// A source part not migrated: `skip  <path>:<line>[-<end>]  <reason>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Skip {
    pub path: Box<str>,
    /// 1-based; `None` for a whole file or directory.
    pub line: Option<u32>,
    pub end: Option<u32>,
    pub reason: Box<str>,
}

/// `warn  <path>:<line>  <text>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Warn {
    pub path: Box<str>,
    pub line: Option<u32>,
    pub text: Box<str>,
}

impl Skip {
    pub fn new(
        path: &str,
        line: Option<u32>,
        end: Option<u32>,
        reason: impl Into<Box<str>>,
    ) -> Skip {
        Skip {
            path: path.into(),
            line,
            end,
            reason: reason.into(),
        }
    }
}

impl Warn {
    pub fn new(path: &str, line: Option<u32>, text: impl Into<Box<str>>) -> Warn {
        Warn {
            path: path.into(),
            line,
            text: text.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ItemLine {
    pub id: ItemId,
    pub source: Box<str>,
    #[serde(rename = "type")]
    pub ty: ItemType,
    pub status: Status,
    pub result: MigrateStatus,
    pub active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    Charter,
    Ruling,
}

/// `project <part> <result> (plan.md:<line>[-<end>])`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PartLine {
    pub part: Part,
    pub result: MigrateStatus,
    pub line: u32,
    pub end: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Collision {
    pub a: Box<str>,
    pub b: Box<str>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub created: usize,
    pub existing: usize,
    pub changed: usize,
    pub collisions: usize,
    pub skipped: usize,
    pub warnings: usize,
    /// `None` when plan.md has no charter section.
    pub charter: Option<MigrateStatus>,
    pub rulings_created: usize,
    pub rulings_existing: usize,
}

/// The `--json` document (CLI type, not wire).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    pub items: Vec<ItemLine>,
    pub project: Vec<PartLine>,
    pub collisions: Vec<Collision>,
    pub skips: Vec<Skip>,
    pub warnings: Vec<Warn>,
}

#[derive(Serialize)]
struct Doc<'a> {
    #[serde(flatten)]
    report: &'a Report,
    counts: Counts,
}

/// Kebab-case serde name of a unit enum value (`one-off`, `in-progress`, `created`).
fn word<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn at(out: &mut String, path: &str, line: Option<u32>, end: Option<u32>) {
    out.push_str(path);
    if let Some(l) = line {
        let _ = write!(out, ":{l}");
        if let Some(e) = end.filter(|e| *e != l) {
            let _ = write!(out, "-{e}");
        }
    }
}

impl Report {
    pub fn counts(&self) -> Counts {
        let n = |r| self.items.iter().filter(|i| i.result == r).count();
        let rulings = |r| {
            self.project
                .iter()
                .filter(|p| p.part == Part::Ruling && p.result == r)
                .count()
        };
        Counts {
            created: n(MigrateStatus::Created),
            existing: n(MigrateStatus::Existing),
            changed: n(MigrateStatus::Changed),
            collisions: self.collisions.len(),
            skipped: self.skips.len(),
            warnings: self.warnings.len(),
            charter: self
                .project
                .iter()
                .find(|p| p.part == Part::Charter)
                .map(|p| p.result),
            rulings_created: rulings(MigrateStatus::Created),
            rulings_existing: rulings(MigrateStatus::Existing),
        }
    }

    /// D8 text: items, project parts, collisions, skips, warnings, counts; one line each.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for i in &self.items {
            let _ = write!(
                out,
                "{}  {}  {}  {}  {}",
                i.id,
                i.source,
                word(&i.ty),
                word(&i.status),
                word(&i.result)
            );
            if i.active {
                out.push_str("  active");
            }
            out.push('\n');
        }
        for p in &self.project {
            let _ = write!(out, "project {} {} (", word(&p.part), word(&p.result));
            at(&mut out, super::plan::PATH, Some(p.line), p.end);
            out.push_str(")\n");
        }
        for c in &self.collisions {
            let _ = writeln!(out, "id collision: {} / {}", c.a, c.b);
        }
        for s in &self.skips {
            out.push_str("skip  ");
            at(&mut out, &s.path, s.line, s.end);
            let _ = writeln!(out, "  {}", s.reason);
        }
        for w in &self.warnings {
            out.push_str("warn  ");
            at(&mut out, &w.path, w.line, None);
            let _ = writeln!(out, "  {}", w.text);
        }
        let c = self.counts();
        let _ = write!(
            out,
            "created {} existing {} changed {} collisions {} skipped {} warnings {}",
            c.created, c.existing, c.changed, c.collisions, c.skipped, c.warnings
        );
        if !self.project.is_empty() {
            let charter = c.charter.map_or_else(|| "none".to_owned(), |r| word(&r));
            let _ = write!(
                out,
                " charter {charter}, rulings {} created {} existing",
                c.rulings_created, c.rulings_existing
            );
        }
        out.push('\n');
        out
    }

    /// `--json`: `{ items, project, collisions, skips, warnings, counts }`.
    pub fn json(&self) -> serde_json::Value {
        serde_json::to_value(Doc {
            report: self,
            counts: self.counts(),
        })
        .unwrap_or_default()
    }
}
