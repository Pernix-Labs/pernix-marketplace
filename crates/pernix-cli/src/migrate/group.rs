//! Grouping (D4, DD1), status precedence, repo routing (D6) and source keys (D2): parsed
//! sources to one `MigrateItem` per planned item, in source order. Pure and deterministic.

use std::collections::BTreeMap;
use std::path::Path;

use pernix_model::wire::{MigrateItem, MigrateOutcome};
use pernix_model::{Assignee, ItemType, Status};

use super::plan::{self, Plan};
use super::registry::{self, Registry, Row};
use super::report::{Skip, Warn};
use super::specs::Specs;

/// Title limit (`check_title`): 120 chars after trim.
pub const TITLE_MAX: usize = 120;
/// Description limit (`check_body`).
pub const BODY_MAX: usize = 65536;
const TRUNCATED: &str = "\n\n[truncated by pernix migrate: over 64 KiB]";

/// `s` trimmed and cut to [`TITLE_MAX`] chars; `fallback` (cut the same way) when empty.
pub fn title_of(s: &str, fallback: &str) -> Box<str> {
    let cut = |s: &str| {
        s.trim()
            .chars()
            .take(TITLE_MAX)
            .collect::<String>()
            .trim()
            .to_owned()
    };
    let t = cut(s);
    if t.is_empty() {
        cut(fallback).into()
    } else {
        t.into()
    }
}

/// Routing facts of one run (D6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ctx {
    /// Basename of the target repo's main checkout.
    pub target: Box<str>,
    /// The canonical foreman dir lies inside the canonical repo checkout.
    pub foreman_inside: bool,
    /// Basename of the git checkout holding the foreman dir, or `unknown`.
    pub foreman_repo: Box<str>,
}

/// Basename of a checkout path.
pub fn target_name(repo: &Path) -> Box<str> {
    repo.file_name()
        .map_or_else(|| "unknown".into(), |n| n.to_string_lossy().into())
}

/// D6: `foreman` (canonical) inside `repo` (canonical).
pub fn inside(foreman: &Path, repo: &Path) -> bool {
    foreman.starts_with(repo)
}

/// D6: walks up from `foreman` to the first dir holding a `.git` entry (`has_git`, no `git`
/// spawn); its basename, else `unknown`.
pub fn foreman_repo(foreman: &Path, has_git: impl Fn(&Path) -> bool) -> Box<str> {
    foreman
        .ancestors()
        .find(|d| has_git(&d.join(".git")))
        .and_then(Path::file_name)
        .map_or_else(|| "unknown".into(), |n| n.to_string_lossy().into())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Keep,
    Other(Box<str>),
    Unscoped,
}

/// D6 `vehicle:` routing.
pub fn route_vehicle(vehicle: Option<&str>, target: &str) -> Route {
    let Some(v) = vehicle else {
        return Route::Unscoped;
    };
    let seps: &[char] = &[',', ' ', '(', ')', ';'];
    if v.split(seps).any(|t| t == target) {
        return Route::Keep;
    }
    match v.split(',').nth(1).map(str::trim) {
        Some(f) if !f.is_empty() && !f.contains(seps) => Route::Other(f.into()),
        _ => Route::Unscoped,
    }
}

/// D6 registry `repo` column routing; an empty or dash column names no repo.
pub fn route_repo(repo: &str, target: &str) -> Route {
    match repo {
        r if r == target => Route::Keep,
        "" | "-" | "—" => Route::Unscoped,
        r => Route::Other(r.into()),
    }
}

/// One record to send, with its `active` report flag (DISPATCHED).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub item: MigrateItem,
    pub active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grouped {
    /// Source order: spec dirs by name, Queue, Candidates and Human-owned, registry-only.
    pub records: Vec<Record>,
    pub skips: Vec<Skip>,
    pub warnings: Vec<Warn>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum RowStatus {
    Done { merged: bool },
    Superseded(Option<Box<str>>),
    Lost,
    Dispatched,
}

/// D5 registry status table; `None` = unknown status.
fn row_status(s: &str) -> Option<RowStatus> {
    let l = s.trim().to_ascii_lowercase();
    if l.starts_with("done") {
        let merged = l
            .match_indices('#')
            .any(|(i, _)| l.as_bytes().get(i + 1).is_some_and(u8::is_ascii_digit));
        Some(RowStatus::Done { merged })
    } else if l.starts_with("superseded") {
        let by = s
            .trim()
            .get("superseded by ".len()..)
            .filter(|_| l.starts_with("superseded by "));
        let target = by
            .and_then(|b| b.split_whitespace().next())
            .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_'))
            .filter(|t| !t.is_empty())
            .map(Into::into);
        Some(RowStatus::Superseded(target))
    } else if l.starts_with("lost in restart") {
        Some(RowStatus::Lost)
    } else if l.starts_with("dispatched") {
        Some(RowStatus::Dispatched)
    } else {
        None
    }
}

/// A plan id that links rows (D4 (c)).
fn linking(plan: &str) -> bool {
    !matches!(plan, "" | "—" | "-" | "one-off")
}

fn task_key(r: &Row) -> String {
    let id = [&*r.task, &*r.worktree]
        .into_iter()
        .find(|s| !s.is_empty() && *s != "—");
    // No id cell: keyed on the row text, as bullets are, so moving the row keeps its item.
    id.map_or_else(
        || {
            let h = pernix_rules::Fnv::new()
                .bytes(plan::normalize(&r.raw).as_bytes())
                .finish();
            format!("task:row-{h:016x}")
        },
        |t| format!("task:{t}"),
    )
}

#[derive(Default)]
struct G {
    spec: Option<usize>,
    queue: Vec<usize>,
    rows: Vec<usize>,
    task: Option<String>,
}

fn skip_route(route: Route, ctx: &Ctx, path: &str, line: u32, skips: &mut Vec<Skip>) -> bool {
    match route {
        Route::Keep => true,
        Route::Unscoped if ctx.foreman_inside => true,
        Route::Unscoped => {
            skips.push(Skip::new(
                path,
                Some(line),
                None,
                format!("unscoped: migrate from {}", ctx.foreman_repo),
            ));
            false
        }
        Route::Other(n) => {
            skips.push(Skip::new(path, Some(line), None, format!("other repo {n}")));
            false
        }
    }
}

/// Groups every source part into records (D4), routes them (D6) and reports the rest.
pub fn group(
    specs: &Specs,
    plan: Option<&Plan>,
    registry: Option<&Registry>,
    ctx: &Ctx,
) -> Grouped {
    let empty_plan = Plan::default();
    let empty_reg = Registry::default();
    let plan = plan.unwrap_or(&empty_plan);
    let reg = registry.unwrap_or(&empty_reg);
    let mut warnings = specs.warnings.clone();
    let mut plan_skips = plan.skips.clone();
    let mut reg_skips = reg.skips.clone();

    let queue: Vec<usize> = (0..plan.queue.len())
        .filter(|&i| {
            let e = &plan.queue[i];
            let r = route_vehicle(e.vehicle.as_deref(), &ctx.target);
            skip_route(r, ctx, plan::PATH, e.line, &mut plan_skips)
        })
        .collect();
    let bullets: Vec<usize> = (0..plan.bullets.len())
        .filter(|&i| {
            skip_route(
                Route::Unscoped,
                ctx,
                plan::PATH,
                plan.bullets[i].line,
                &mut plan_skips,
            )
        })
        .collect();
    let mut rows: Vec<(usize, RowStatus)> = Vec::new();
    for (i, r) in reg.rows.iter().enumerate() {
        if !skip_route(
            route_repo(&r.repo, &ctx.target),
            ctx,
            registry::PATH,
            r.line,
            &mut reg_skips,
        ) {
            continue;
        }
        match row_status(&r.status) {
            Some(s) => rows.push((i, s)),
            None => reg_skips.push(Skip::new(
                registry::PATH,
                Some(r.line),
                None,
                format!("unknown status {}", r.status),
            )),
        }
    }

    // (a): spec dir by slug.
    let spec_of = |w: &str| -> Vec<usize> {
        let w2 = w.strip_prefix("spec-").unwrap_or(w);
        (0..specs.dirs.len())
            .filter(|&d| *specs.dirs[d].slug == *w || *specs.dirs[d].slug == *w2)
            .collect()
    };
    let mut a_match: Vec<Option<usize>> = Vec::new();
    for (i, _) in &rows {
        let r = &reg.rows[*i];
        let m = spec_of(&r.worktree);
        if m.len() > 1 {
            let names: Vec<&str> = m.iter().map(|&d| &*specs.dirs[d].name).collect();
            warnings.push(Warn::new(
                registry::PATH,
                Some(r.line),
                format!(
                    "worktree {} matches {}; not joined to a spec dir",
                    r.worktree,
                    names.join(", ")
                ),
            ));
        }
        a_match.push((m.len() == 1).then(|| m[0]));
    }

    // Groups: spec dirs first, then unabsorbed Queue entries, then registry-only.
    let mut groups: Vec<G> = (0..specs.dirs.len())
        .map(|d| G {
            spec: Some(d),
            ..G::default()
        })
        .collect();
    let mut group_of_queue: BTreeMap<&str, usize> = BTreeMap::new();
    for &q in &queue {
        let e = &plan.queue[q];
        let mut dirs: Vec<usize> = rows
            .iter()
            .zip(&a_match)
            .filter(|((i, _), m)| m.is_some() && reg.rows[*i].plan == e.plan)
            .filter_map(|(_, m)| *m)
            .collect();
        dirs.sort_unstable();
        dirs.dedup();
        let g = if let [d] = dirs[..] {
            groups[d].queue.push(q);
            d
        } else {
            if dirs.len() > 1 {
                let names: Vec<&str> = dirs.iter().map(|&d| &*specs.dirs[d].name).collect();
                warnings.push(Warn::new(
                    plan::PATH,
                    Some(e.line),
                    format!("plan {} spans {}", e.plan, names.join(", ")),
                ));
            }
            groups.push(G {
                queue: vec![q],
                ..G::default()
            });
            groups.len() - 1
        };
        group_of_queue.entry(&e.plan).or_insert(g);
    }
    let mut by_plan: BTreeMap<&str, usize> = BTreeMap::new();
    let mut by_task: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_worktree: BTreeMap<&str, usize> = BTreeMap::new();
    for ((i, _), m) in rows.iter().zip(&a_match) {
        let r = &reg.rows[*i];
        let g = if let Some(d) = m {
            *d
        } else if let Some(&g) = group_of_queue.get(&*r.plan) {
            g
        } else if let Some(&g) = by_plan.get(&*r.plan).filter(|_| linking(&r.plan)) {
            g
        } else {
            let k = task_key(r);
            *by_task.entry(k.clone()).or_insert_with(|| {
                groups.push(G {
                    task: Some(k),
                    ..G::default()
                });
                groups.len() - 1
            })
        };
        groups[g].rows.push(*i);
        if linking(&r.plan) {
            by_plan.entry(&r.plan).or_insert(g);
        }
        by_worktree.entry(&r.worktree).or_insert(g);
    }

    let key_of = |g: &G| -> String {
        if let Some(d) = g.spec {
            format!("spec:{}", specs.dirs[d].name)
        } else if let Some(&q) = g.queue.first() {
            format!("plan:{}", plan.queue[q].plan)
        } else {
            g.task.clone().unwrap_or_default()
        }
    };
    let status_of: BTreeMap<usize, &RowStatus> = rows.iter().map(|(i, s)| (*i, s)).collect();

    let mut records = Vec::new();
    let mut bullets_done = false;
    for (gi, g) in groups.iter().enumerate() {
        if g.spec.is_none() && g.queue.is_empty() && !bullets_done {
            // Candidates and Human-owned sit between Queue entries and registry-only groups.
            records.extend(bullets.iter().map(|&b| Record {
                item: plan.bullets[b].item.clone(),
                active: false,
            }));
            bullets_done = true;
        }
        let own = key_of(g);
        let mut also: Vec<Box<str>> = Vec::new();
        let mut push_also = |k: String| {
            if k != own && !also.iter().any(|a| **a == *k) {
                also.push(k.into());
            }
        };
        for &q in &g.queue {
            push_also(format!("plan:{}", plan.queue[q].plan));
        }
        for &r in &g.rows {
            push_also(task_key(&reg.rows[r]));
        }
        let row_lines: Vec<&str> = g.rows.iter().map(|&r| &*reg.rows[r].raw).collect();
        let (mut item, active) = if let Some(d) = g.spec {
            let mut it = specs.dirs[d].item.clone();
            let queued: Vec<&str> = g
                .queue
                .iter()
                .map(|&q| &*plan.queue[q].item.description)
                .collect();
            it.description = join(&[&it.description, &queued.join("\n\n")]).into();
            // K1: a finished spec dir is never active, whatever its Queue entry says.
            let active = !it.status.is_terminal() && g.queue.iter().any(|&q| plan.queue[q].active);
            // R5.2 amendment: HOLD withholds the go of an unfinished, not running spec dir.
            if !it.status.is_terminal() && !active && g.queue.iter().any(|&q| plan.queue[q].hold) {
                it.created_status = Status::Draft;
                it.status = Status::Draft;
                it.human_go = false;
            }
            (it, active)
        } else if let Some(&q) = g.queue.first() {
            (plan.queue[q].item.clone(), plan.queue[q].active)
        } else {
            let first = &reg.rows[g.rows[0]];
            let last = g.rows[g.rows.len() - 1];
            let st = status_of.get(&last).copied().unwrap_or(&RowStatus::Lost);
            let (status, outcome, active) = match st {
                RowStatus::Done { merged: true } => {
                    (Status::Done, Some(MigrateOutcome::Merged), false)
                }
                RowStatus::Done { merged: false } => {
                    (Status::Done, Some(MigrateOutcome::Report), false)
                }
                RowStatus::Lost => (Status::Abandoned, Some(MigrateOutcome::Dropped), false),
                RowStatus::Dispatched => (Status::Planned, None, true),
                RowStatus::Superseded(t) => {
                    let target = t.as_deref().and_then(|t| {
                        let by_spec = spec_of(t);
                        let tg = by_worktree
                            .get(t)
                            .copied()
                            .or_else(|| (by_spec.len() == 1).then(|| by_spec[0]));
                        tg.filter(|&tg| tg != gi).map(|tg| key_of(&groups[tg]))
                    });
                    let o = target.map_or(MigrateOutcome::Dropped, |k| {
                        MigrateOutcome::Superseded(k.into())
                    });
                    (Status::Abandoned, Some(o), false)
                }
            };
            let it = MigrateItem {
                source: own.as_str().into(),
                also: Box::new([]),
                origin: format!("{}:{}", registry::PATH, first.line).into(),
                ty: ItemType::Task,
                created_status: Status::Planned,
                status,
                human_go: true,
                assignee: Assignee::None,
                title: title_of(&first.worktree, own.strip_prefix("task:").unwrap_or(&own)),
                description: "".into(),
                outcome,
                created: None,
                ended: None,
                docs: [None, None, None],
                files: Box::new([]),
            };
            (it, active)
        };
        if !row_lines.is_empty() {
            let reg_text = format!("## Registry\n\n{}", row_lines.join("\n"));
            item.description = join(&[&item.description, &reg_text]).into();
        }
        item.also = also.into();
        records.push(Record { item, active });
    }
    if !bullets_done {
        records.extend(bullets.iter().map(|&b| Record {
            item: plan.bullets[b].item.clone(),
            active: false,
        }));
    }

    // One record per source key: a repeated key (same normalized bullet) is reported.
    let mut seen: Vec<Box<str>> = Vec::new();
    let mut out = Vec::new();
    for mut r in records {
        let (path, line) = origin_parts(&r.item.origin);
        if seen.contains(&r.item.source) {
            let s = Skip::new(
                &path,
                line,
                None,
                format!("duplicate source key {}", r.item.source),
            );
            if path == plan::PATH {
                plan_skips.push(s)
            } else {
                reg_skips.push(s)
            }
            continue;
        }
        seen.push(r.item.source.clone());
        if r.item.description.len() > BODY_MAX {
            let cut = r
                .item
                .description
                .floor_char_boundary(BODY_MAX - TRUNCATED.len());
            let d = format!("{}{TRUNCATED}", &r.item.description[..cut]);
            r.item.description = d.into();
            warnings.push(Warn::new(&path, line, "description over 64 KiB, truncated"));
        }
        out.push(r);
    }
    plan_skips.sort_by_key(|s| s.line);
    reg_skips.sort_by_key(|s| s.line);
    let mut skips = specs.skips.clone();
    skips.extend(plan_skips);
    skips.extend(reg_skips);
    Grouped {
        records: out,
        skips,
        warnings,
    }
}

/// Non-empty parts joined by a blank line.
fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// `"<path>:<line>"` -> (path, line).
pub fn origin_parts(origin: &str) -> (String, Option<u32>) {
    match origin.rsplit_once(':') {
        Some((p, l)) => (p.to_owned(), l.parse().ok()),
        None => (origin.to_owned(), None),
    }
}
