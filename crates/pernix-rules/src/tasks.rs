//! Tasks parser and DAG validator (spec-engine design C1, C2; R1, R2). Pure, line based,
//! borrowed from the input. Grammar and message texts follow the old `parse-tasks.sh` and
//! `validate-dag.sh`; coords compare as strings everywhere (R1.4).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use pernix_model::text::{parse_agent_name, parse_model_name};
use pernix_model::{
    Coord, DagRefusal, Effort, IssueLevel, Pick, TaskIssue, own_model, parse_coord,
};

use crate::matrix::{Matrix, MatrixSource, own_check, wide_without_row};

pub use pernix_model::TaskIssue as Issue;

/// Deps deeper than this warn (R2.3).
pub const MAX_DEPTH: u32 = 10;
/// `TasksInvalid.first` holds at most this many issues.
pub const FIRST_ISSUES: usize = 20;

/// The recognized field names, in grammar order.
pub const FIELDS: [&str; 5] = ["Deps", "Files", "Agent", "Verify", "Isolation"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed<'a> {
    pub tasks: Vec<Task<'a>>,
    /// Body of the `## All tasks` section (spec-wide rules, R7.5) up to the next `# `/`## `
    /// heading or task line, trimmed. Before the first task only.
    pub all_tasks: Option<&'a str>,
    /// Parse errors, in line order.
    pub issues: Vec<Issue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task<'a> {
    pub coord: &'a str,
    pub title: &'a str,
    pub ticked: bool,
    /// 1-based line of the task line.
    pub line: u32,
    pub deps: Vec<&'a str>,
    pub files: Vec<&'a str>,
    pub agent: Option<&'a str>,
    pub verify: Option<&'a str>,
    pub isolation: Option<&'a str>,
    /// Fields and body lines in document order (R1.6, R6.1).
    pub lines: Vec<Line<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line<'a> {
    /// `  - <name>: <value>`, value trimmed.
    Field(&'a str, &'a str),
    /// Any other indented line, verbatim.
    Body(&'a str),
}

fn issue(level: IssueLevel, line: Option<u32>, coord: Option<&str>, msg: String) -> Issue {
    TaskIssue {
        level,
        line,
        coord: coord.and_then(|c| parse_coord(c).ok()),
        message: msg.into(),
    }
}

fn error(line: Option<u32>, coord: Option<&str>, msg: String) -> Issue {
    issue(IssueLevel::Error, line, coord, msg)
}

fn warn(coord: Option<&str>, msg: String) -> Issue {
    issue(IssueLevel::Warn, None, coord, msg)
}

/// Parses bytes: invalid UTF-8 is one issue naming the byte offset (R1.5).
pub fn parse_bytes(b: &[u8]) -> Result<Parsed<'_>, Issue> {
    match core::str::from_utf8(b) {
        Ok(s) => Ok(parse(s)),
        Err(e) => Err(error(
            None,
            None,
            format!("invalid UTF-8 at byte {}", e.valid_up_to()),
        )),
    }
}

/// Parses a tasks.md. One BOM stripped, CRLF read as LF, frontmatter skipped (R1.1-R1.5).
pub fn parse(src: &str) -> Parsed<'_> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut out = Parsed {
        tasks: Vec::new(),
        all_tasks: None,
        issues: Vec::new(),
    };
    let mut cur = false;
    let mut front = false;
    let mut seen_task = false;
    let mut seen_section = false;
    // Byte offset where the open `## All tasks` body starts.
    let mut section: Option<usize> = None;
    // Inside a ``` fence in that body: headings and task lines there do not end it.
    let mut fence = false;
    let mut off = 0;
    for (i, raw) in src.split('\n').enumerate() {
        let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
        let start = off;
        off += raw.len() + 1;
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(b) = section {
            if line.trim_start().starts_with("```") {
                fence = !fence;
            }
            if !fence
                && (line.starts_with("## ") || line.starts_with("# ") || line.starts_with("- ["))
            {
                section = None;
                out.all_tasks = src.get(b..start).map(str::trim).filter(|s| !s.is_empty());
            } else {
                continue; // section body, fenced lines included, is never a task
            }
        }
        if !front && all_tasks_heading(line) {
            cur = false;
            if seen_task || seen_section {
                out.issues.push(error(
                    Some(n),
                    None,
                    format!("line {n}: All tasks section must come once, before the first task"),
                ));
            } else {
                seen_section = true;
                section = Some(off.min(src.len()));
            }
            continue;
        }
        if n == 1 && line == "---" {
            front = true;
            continue;
        }
        if front {
            front = line != "---";
            continue;
        }
        if line.starts_with("- [") {
            cur = false;
            seen_task = true;
            match task_line(line, n) {
                Ok(t) => {
                    out.tasks.push(t);
                    cur = true;
                }
                Err(msg) => out
                    .issues
                    .push(error(Some(n), None, format!("line {n}: {msg}"))),
            }
            continue;
        }
        let indented = line.starts_with([' ', '\t']);
        if line.trim().is_empty() {
            continue;
        }
        if !indented {
            cur = false; // `## `, frontmatter-free prose, comments
            continue;
        }
        if let (true, Some(t)) = (cur, out.tasks.last_mut()) {
            t.push(line);
        }
    }
    if let Some(b) = section {
        out.all_tasks = src.get(b..).map(str::trim).filter(|s| !s.is_empty());
    }
    out
}

/// `## All tasks`, whitespace collapsed, case ignored.
fn all_tasks_heading(line: &str) -> bool {
    let mut w = line.split_whitespace();
    w.next() == Some("##")
        && w.next().is_some_and(|x| x.eq_ignore_ascii_case("all"))
        && w.next().is_some_and(|x| x.eq_ignore_ascii_case("tasks"))
        && w.next().is_none()
}

fn task_line(line: &str, n: u32) -> Result<Task<'_>, String> {
    let b = line.as_bytes();
    let ticked = match (b.get(3), b.get(4), b.get(5)) {
        (Some(b' '), Some(b']'), None | Some(b' ' | b'\t')) => false,
        (Some(b'x' | b'X'), Some(b']'), None | Some(b' ' | b'\t')) => true,
        _ => {
            return Err(format!(
                "task marker must be `- [ ]`, `- [x]` or `- [X]`: {line}"
            ));
        }
    };
    let rest = line.get(5..).unwrap_or("").trim_start();
    let (tok, title) = rest
        .split_once(char::is_whitespace)
        .map_or((rest, ""), |(t, r)| (t, r.trim_start()));
    let coord = tok.strip_suffix('.').unwrap_or(tok);
    if parse_coord(coord).is_err() {
        return Err(format!("task line lacks numeric coord: {line}"));
    }
    Ok(Task {
        coord,
        title,
        ticked,
        line: n,
        deps: Vec::new(),
        files: Vec::new(),
        agent: None,
        verify: None,
        isolation: None,
        lines: Vec::new(),
    })
}

impl<'a> Task<'a> {
    fn push(&mut self, line: &'a str) {
        let item = line.trim_start().strip_prefix("- ");
        let field = item.and_then(|s| {
            let (name, value) = s.split_once(':')?;
            FIELDS.contains(&name).then(|| (name, value.trim()))
        });
        let Some((name, value)) = field else {
            self.lines.push(Line::Body(line));
            return;
        };
        self.lines.push(Line::Field(name, value));
        let split = || {
            value
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|s| !s.is_empty())
        };
        // First occurrence wins (R1.1).
        let seen = self
            .lines
            .iter()
            .filter(|l| matches!(l, Line::Field(f, _) if *f == name))
            .count()
            > 1;
        if seen {
            return;
        }
        match name {
            "Deps" => self.deps = split().map(|d| d.strip_suffix('.').unwrap_or(d)).collect(),
            "Files" => self.files = split().collect(),
            "Agent" => self.agent = Some(value),
            "Verify" => self.verify = Some(value),
            _ => self.isolation = Some(value),
        }
    }
}

/// Validation result (R2.4): task count, longest dep chain, every issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub tasks: u32,
    pub depth: u32,
    pub issues: Vec<Issue>,
}

impl Check {
    pub fn errors(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.level == IssueLevel::Error)
            .count()
    }

    pub fn ok(&self) -> bool {
        self.errors() == 0
    }
}

/// Validates a parsed plan in stages (R2.5): structure, cycles, shared files, agent hints,
/// depth. A stage with errors stops the later ones. `m` None = offline (no matrix).
pub fn validate(p: &Parsed<'_>, m: Option<&Matrix>) -> Check {
    let mut c = Check {
        tasks: u32::try_from(p.tasks.len()).unwrap_or(u32::MAX),
        depth: 0,
        issues: p.issues.clone(),
    };
    let Some(g) = structure(p, &mut c.issues) else {
        return c;
    };
    let Some(depth) = cycles(p, &g, &mut c.issues) else {
        return c;
    };
    c.depth = depth;
    shared_files(p, &g, &mut c.issues);
    if c.ok() {
        agent_hints(p, m, &mut c.issues);
    }
    if c.ok() && depth > MAX_DEPTH {
        c.issues.push(warn(
            None,
            format!("dep-chain depth {depth} > {MAX_DEPTH} — long serial chains stall parallelism"),
        ));
    }
    c
}

/// Dep edges as task indices, built once the graph is sound.
struct Graph {
    deps: Vec<Vec<usize>>,
}

fn structure(p: &Parsed<'_>, out: &mut Vec<Issue>) -> Option<Graph> {
    let mut index: HashMap<&str, usize> = HashMap::with_capacity(p.tasks.len());
    for (i, t) in p.tasks.iter().enumerate() {
        if index.insert(t.coord, i).is_some() {
            out.push(error(
                Some(t.line),
                Some(t.coord),
                format!("duplicate coord {}", t.coord),
            ));
        }
    }
    if p.tasks.is_empty() {
        out.push(error(None, None, "no tasks found".into()));
    }
    for t in &p.tasks {
        let c = t.coord;
        if t.deps.contains(&c) {
            out.push(error(
                Some(t.line),
                Some(c),
                format!("task {c}: depends on itself"),
            ));
        }
        if t.verify == Some("") {
            out.push(error(
                Some(t.line),
                Some(c),
                format!("task {c}: empty Verify — use standard | none | <instruction>"),
            ));
        }
        if let Some(v) = t.isolation.filter(|v| *v != "worktree") {
            out.push(error(
                Some(t.line),
                Some(c),
                format!("task {c}: Isolation must be `worktree` (or omit), got: {v}"),
            ));
        }
    }
    for t in &p.tasks {
        for d in t
            .deps
            .iter()
            .filter(|d| **d != t.coord && !index.contains_key(*d))
        {
            out.push(error(
                Some(t.line),
                Some(t.coord),
                format!("task {}: unknown dep {d}", t.coord),
            ));
        }
    }
    if out.iter().any(|i| i.level == IssueLevel::Error) {
        return None;
    }
    let deps = p
        .tasks
        .iter()
        .map(|t| {
            t.deps
                .iter()
                .filter_map(|d| index.get(d).copied())
                .collect()
        })
        .collect();
    Some(Graph { deps })
}

/// Longest chain (tasks on it) and cycle detection, iterative DFS (no recursion on deep
/// chains). None when a cycle was reported.
fn cycles(p: &Parsed<'_>, g: &Graph, out: &mut Vec<Issue>) -> Option<u32> {
    const NEW: u32 = 0;
    const VISITING: u32 = u32::MAX;
    let n = p.tasks.len();
    let mut depth = vec![NEW; n];
    let mut on_cycle = vec![false; n];
    let mut found = false;
    let mut max = 0;
    for root in 0..n {
        if depth.get(root) != Some(&NEW) {
            continue;
        }
        // (node, next dep position)
        let mut stack = vec![(root, 0usize)];
        if let Some(d) = depth.get_mut(root) {
            *d = VISITING;
        }
        while let Some(&mut (v, ref mut pos)) = stack.last_mut() {
            let next = g.deps.get(v).and_then(|ds| ds.get(*pos)).copied();
            *pos += 1;
            match next {
                Some(w) => match depth.get(w).copied() {
                    Some(NEW) => {
                        if let Some(d) = depth.get_mut(w) {
                            *d = VISITING;
                        }
                        stack.push((w, 0));
                    }
                    Some(VISITING) => {
                        if let Some(seen @ false) = on_cycle.get_mut(w) {
                            *seen = true;
                            found = true;
                            let c = p.tasks.get(w).map_or("", |t| t.coord);
                            out.push(error(
                                None,
                                Some(c),
                                format!("dependency cycle through {c}"),
                            ));
                        }
                    }
                    _ => {}
                },
                None => {
                    stack.pop();
                    let best = g
                        .deps
                        .get(v)
                        .into_iter()
                        .flatten()
                        .filter_map(|w| depth.get(*w).copied())
                        .filter(|d| *d != VISITING)
                        .max()
                        .unwrap_or(0);
                    if let Some(d) = depth.get_mut(v) {
                        *d = best + 1;
                        max = max.max(best + 1);
                    }
                }
            }
        }
    }
    (!found).then_some(max)
}

/// Two tasks writing one file must be ordered by a dep path (R2.2).
fn shared_files(p: &Parsed<'_>, g: &Graph, out: &mut Vec<Issue>) {
    let mut by_file: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, t) in p.tasks.iter().enumerate() {
        for f in &t.files {
            let v = by_file.entry(f).or_default();
            if v.last() != Some(&i) {
                v.push(i);
            }
        }
    }
    // First shared file per pair, in the order of the first task's Files (old script).
    let mut hits: Vec<(usize, usize, &str)> = Vec::new();
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    for (a, t) in p.tasks.iter().enumerate() {
        for f in &t.files {
            for &b in by_file.get(f).into_iter().flatten().filter(|b| **b > a) {
                if seen.insert((a, b)) {
                    hits.push((a, b, f));
                }
            }
        }
    }
    hits.sort_by_key(|h| (h.0, h.1));
    // shortcut: one DFS per sharing pair; fine for hand-written plans, add a reach memo if plans grow to thousands of sharing tasks.
    let mut mark = vec![0u32; p.tasks.len()];
    let mut stamp = 0u32;
    for (a, b, f) in hits {
        let mut reach = |from: usize, to: usize| {
            stamp = stamp.wrapping_add(1);
            reaches(g, from, to, &mut mark, stamp)
        };
        if !reach(a, b) && !reach(b, a) {
            let (ca, cb) = (coord_at(p, a), coord_at(p, b));
            out.push(error(
                None,
                Some(ca),
                format!(
                    "tasks {ca} and {cb} both write {f} but neither depends on the other — order them via Deps"
                ),
            ));
        }
    }
}

fn coord_at<'a>(p: &Parsed<'a>, i: usize) -> &'a str {
    p.tasks.get(i).map_or("", |t| t.coord)
}

fn reaches(g: &Graph, from: usize, to: usize, mark: &mut [u32], stamp: u32) -> bool {
    let mut stack = vec![from];
    while let Some(v) = stack.pop() {
        if v == to {
            return true;
        }
        for &w in g.deps.get(v).into_iter().flatten() {
            if let Some(m) = mark.get_mut(w).filter(|m| **m != stamp) {
                *m = stamp;
                stack.push(w);
            }
        }
    }
    false
}

/// A parsed `Agent:` value: `any` or `<agent>[:<model-id>[:<effort>]]` (RG3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint<'a> {
    Any,
    Agent {
        agent: &'a str,
        model: Option<&'a str>,
        effort: Option<&'a str>,
    },
}

const GRAMMAR: &str = "expected any | <agent>[:<model-id>[:<effort>]]";

/// Syntax of one hint.
pub fn hint(v: &str) -> Result<Hint<'_>, String> {
    if v == "any" {
        return Ok(Hint::Any);
    }
    let (agent, rest) = v.split_once(':').map_or((v, None), |(a, r)| (a, Some(r)));
    if parse_agent_name(agent).is_err() {
        return Err(GRAMMAR.into());
    }
    // An agent without a row keeps the old name shape (R1.4), with or without a matrix.
    let model_ok = |m: &str| parse_model_name(m).is_ok() && !wide_without_row(agent, Some(m));
    // Own names may hold `:` (`openrouter/qwen/qwen3-coder:free`): the part after the last `:`
    // is the effort only when it is a known effort of the agent, else the whole rest is the model.
    let known = |e: &str| match (own_model::of(agent), Effort::parse(e)) {
        (_, Some(Effort::Low | Effort::Medium | Effort::High)) => true,
        (Some(row), Some(_)) => row.efforts.contains(&e),
        (None, Some(_)) => true,
        (_, None) => false,
    };
    let split = rest.and_then(|r| r.rsplit_once(':'));
    let (model, effort) = match split {
        Some((m, e)) if known(e) => (Some(m), Some(e)),
        _ if rest.is_none_or(model_ok) => (rest, None),
        Some((_, e)) => return Err(format!("unknown effort '{e}'")),
        None => return Err(GRAMMAR.into()),
    };
    if model.is_some_and(|m| !model_ok(m)) {
        return Err(GRAMMAR.into());
    }
    Ok(Hint::Agent {
        agent,
        model,
        effort,
    })
}

fn listed<'a>(it: impl Iterator<Item = &'a str>) -> String {
    let v: Vec<&str> = it.collect();
    if v.is_empty() {
        "none".into()
    } else {
        v.join(", ")
    }
}

/// Matrix check of one hint (R2.6). Ok(Some(msg)) = warning.
fn hint_check(h: Hint<'_>, m: &Matrix) -> Result<Option<String>, String> {
    let Hint::Agent {
        agent,
        model,
        effort,
    } = h
    else {
        return if m.agents().is_empty() {
            Err("agent any: the agent matrix lists no agent".into())
        } else {
            Ok(None)
        };
    };
    let Some(a) = m.agent(agent) else {
        return Err(format!(
            "unknown agent '{agent}' (listed: {})",
            listed(m.agents().iter().map(|a| a.name.as_str()))
        ));
    };
    if let Some(r) = own_check(agent, model, effort.and_then(Effort::parse)) {
        return r.map(|()| None).map_err(|e| e.cli());
    }
    if m.source != MatrixSource::Orca {
        return Ok((model.is_some() || effort.is_some()).then(|| {
            format!(
                "model and effort not checked: agent matrix is {}",
                source_name(m.source)
            )
        }));
    }
    let Some(model) = model else { return Ok(None) };
    let Some(me) = a.models.iter().find(|x| x.id.as_str() == model) else {
        return Err(format!(
            "unknown model '{model}' for {agent} (listed: {})",
            listed(a.models.iter().map(|x| x.id.as_str()))
        ));
    };
    match effort.and_then(Effort::parse) {
        Some(e) if !me.efforts.contains(&e) => Err(format!(
            "effort '{}' not listed for {agent}:{model} (listed: {})",
            effort.unwrap_or_default(),
            listed(me.efforts.iter().map(Effort::as_str))
        )),
        _ => Ok(None),
    }
}

fn source_name(s: MatrixSource) -> &'static str {
    match s {
        MatrixSource::Orca => "orca",
        MatrixSource::AgentsOnly => "agents-only",
        MatrixSource::Stale => "stale",
        MatrixSource::Unavailable => "unavailable",
    }
}

fn agent_hints(p: &Parsed<'_>, m: Option<&Matrix>, out: &mut Vec<Issue>) {
    let full = m.filter(|m| m.source != MatrixSource::Unavailable);
    for t in &p.tasks {
        let c = t.coord;
        let v = t.agent.unwrap_or("any");
        let prefix = |msg: &str| format!("task {c}: Agent '{v}' — {msg}");
        let h = match hint(v) {
            Ok(h) => h,
            Err(msg) => {
                out.push(error(Some(t.line), Some(c), prefix(&msg)));
                continue;
            }
        };
        match (full, m, h) {
            (Some(m), _, h) => match hint_check(h, m) {
                Ok(None) => {}
                Ok(Some(w)) => out.push(warn(Some(c), prefix(&w))),
                Err(e) => out.push(error(Some(t.line), Some(c), prefix(&e))),
            },
            (None, Some(m), Hint::Any) => out.push(error(
                Some(t.line),
                Some(c),
                format!("task {c}: {}", any_unavailable(m)),
            )),
            _ => {}
        }
    }
    if full.is_none() {
        let why = match m {
            None => "no agent matrix (offline)".to_string(),
            Some(m) => format!(
                "agent matrix unavailable{}",
                m.reason
                    .as_deref()
                    .map_or(String::new(), |r| format!(": {r}"))
            ),
        };
        out.push(warn(
            None,
            format!("agent hints checked for syntax only: {why}"),
        ));
    }
}

fn any_unavailable(m: &Matrix) -> String {
    format!(
        "agent any needs the agent matrix: {}",
        m.reason.as_deref().unwrap_or("unavailable")
    )
}

/// The pick of a hint (RG3): `any` or absent = the matrix default agent (else the first)
/// and its default model (else the first), effort none. `any` at `Unavailable` refuses
/// with the matrix reason.
pub fn pick(h: Option<&str>, m: &Matrix) -> Result<Pick, Issue> {
    let v = h.unwrap_or("any");
    let bad = |msg: String| error(None, None, format!("Agent '{v}' — {msg}"));
    match hint(v).map_err(bad)? {
        Hint::Any => {
            if m.source == MatrixSource::Unavailable {
                return Err(error(None, None, any_unavailable(m)));
            }
            let a = m
                .agents()
                .iter()
                .find(|a| a.is_default)
                .or_else(|| m.agents().first())
                .ok_or_else(|| bad("the agent matrix lists no agent".into()))?;
            let model = a
                .models
                .iter()
                .find(|x| x.is_default)
                .or_else(|| a.models.first())
                .map(|x| x.id);
            Ok(Pick {
                agent: a.name,
                model,
                effort: None,
            })
        }
        Hint::Agent {
            agent,
            model,
            effort,
        } => Ok(Pick {
            agent: parse_agent_name(agent).map_err(|_| bad(GRAMMAR.into()))?,
            model: model.and_then(|x| parse_model_name(x).ok()),
            effort: effort.and_then(Effort::parse),
        }),
    }
}

/// Submit / approve gate for Tasks (RG6, R2.1-R2.2): structure only, no matrix; warnings pass.
pub fn plan_check(bytes: &[u8]) -> Result<(), DagRefusal> {
    let issues = match parse_bytes(bytes) {
        Ok(p) => validate_structure(&p),
        Err(i) => vec![i],
    };
    let errors: Vec<Issue> = issues
        .into_iter()
        .filter(|i| i.level == IssueLevel::Error)
        .collect();
    if errors.is_empty() {
        return Ok(());
    }
    Err(DagRefusal::TasksInvalid {
        errors: u16::try_from(errors.len()).unwrap_or(u16::MAX),
        first: errors.into_iter().take(FIRST_ISSUES).collect(),
    })
}

/// Stages 1-3 of [`validate`] (no agent hints).
fn validate_structure(p: &Parsed<'_>) -> Vec<Issue> {
    let mut issues = p.issues.clone();
    if let Some(g) = structure(p, &mut issues)
        && cycles(p, &g, &mut issues).is_some()
    {
        shared_files(p, &g, &mut issues);
    }
    issues
}

/// Topological order (Kahn), ties in document order. Unknown deps are ignored and
/// coords on a cycle are left out (callers validate first).
pub fn topo(p: &Parsed<'_>) -> Vec<usize> {
    let index: HashMap<&str, usize> = p
        .tasks
        .iter()
        .enumerate()
        .rev()
        .map(|(i, t)| (t.coord, i))
        .collect();
    let n = p.tasks.len();
    let mut indeg = vec![0usize; n];
    let mut users: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, t) in p.tasks.iter().enumerate() {
        let mut ds: Vec<usize> = t
            .deps
            .iter()
            .filter_map(|d| index.get(d).copied())
            .collect();
        ds.sort_unstable();
        ds.dedup();
        for d in ds.into_iter().filter(|d| *d != i) {
            if let (Some(k), Some(u)) = (indeg.get_mut(i), users.get_mut(d)) {
                *k += 1;
                u.push(i);
            }
        }
    }
    let mut ready: BinaryHeap<Reverse<usize>> = (0..n)
        .filter(|i| indeg.get(*i) == Some(&0))
        .map(Reverse)
        .collect();
    let mut out = Vec::with_capacity(n);
    while let Some(Reverse(v)) = ready.pop() {
        out.push(v);
        for &u in users.get(v).into_iter().flatten() {
            if let Some(k) = indeg.get_mut(u) {
                *k -= 1;
                if *k == 0 {
                    ready.push(Reverse(u));
                }
            }
        }
    }
    out
}

/// Coord of a task as the model type (parse guaranteed the shape).
pub fn coord(t: &Task<'_>) -> Option<Coord> {
    parse_coord(t.coord).ok()
}

/// Title as the DAG record stores it: clipped to `check_title`'s 120 chars, the coord when
/// blank. The rendered spec keeps the full title.
pub fn record_title(t: &Task<'_>) -> Box<str> {
    let s: String = t.title.trim().chars().take(120).collect();
    match s.trim_end() {
        "" => t.coord.into(),
        s => s.into(),
    }
}
