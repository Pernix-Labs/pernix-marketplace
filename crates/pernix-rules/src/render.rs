//! Worker and doc author prompt render (spec-engine design C3; R6.1-R6.4, R6.6). Texts are
//! the old `render-task-spec.sh` (claude-marketplace `b4650fd`) with DV1 and DV8 applied.
//! Deterministic: output depends only on the arguments.

use core::fmt::Write as _;

use pernix_model::{AttachmentId, GitSha, ItemId};

use crate::tasks::{Line, Task};

/// Item data every task spec names.
#[derive(Clone, Copy, Debug)]
pub struct Ctx<'a> {
    pub item: ItemId,
    pub title: &'a str,
    pub requirements: Option<AttachmentId>,
    pub design: Option<AttachmentId>,
    /// `.claude/orca-spec/standards.md`; blank adds nothing (R6.5).
    pub standards: Option<&'a str>,
    /// tasks.md `## All tasks` body (R7.5); blank adds nothing.
    pub all_tasks: Option<&'a str>,
}

/// `render --verify` on a task with `Verify: none`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerifyNone;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Requirements,
    Design,
    TestCases,
    Dag,
    Closeout,
}

impl Phase {
    pub const ALL: [Self; 5] = [
        Self::Requirements,
        Self::Design,
        Self::TestCases,
        Self::Dag,
        Self::Closeout,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Requirements => "requirements",
            Self::Design => "design",
            Self::TestCases => "test-cases",
            Self::Dag => "dag",
            Self::Closeout => "closeout",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == s)
    }
}

/// The task line as `- [ ] <coord> <title>` (ticks never reach a spec, R5.6), then fields
/// as `  - <name>: <value>` and body lines verbatim.
pub fn task_block(t: &Task<'_>, out: &mut String) {
    let _ = writeln!(out, "- [ ] {} {}", t.coord, t.title);
    for l in &t.lines {
        let _ = match l {
            Line::Field(name, value) => writeln!(out, "  - {name}: {value}"),
            Line::Body(raw) => writeln!(out, "{raw}"),
        };
    }
}

fn standards(s: Option<&str>, out: &mut String) {
    if let Some(s) = s.filter(|s| !s.trim().is_empty()) {
        out.push_str("\nSTANDARDS (human feedback — binding):\n");
        out.push_str(s);
    }
}

fn all_tasks(s: Option<&str>, out: &mut String) {
    if let Some(s) = s.filter(|s| !s.trim().is_empty()) {
        let _ = writeln!(
            out,
            "\nALL TASKS (spec-wide, binding):\n{}",
            s.trim_end_matches('\n')
        );
    }
}

fn spec_ref(c: &Ctx<'_>) -> String {
    format!("Pernix item {} ({})", c.item, c.title)
}

fn docs(c: &Ctx<'_>) -> String {
    let parts: Vec<String> = [(c.requirements, "Requirements"), (c.design, "Design")]
        .into_iter()
        .filter_map(|(at, name)| at.map(|at| format!("{at} ({name})")))
        .collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!(
            " Docs: pernix item download {} {}.",
            c.item,
            parts.join(", ")
        )
    }
}

/// Impl worker spec (R6.1).
pub fn impl_spec(t: &Task<'_>, c: &Ctx<'_>, out: &mut String) {
    let _ = write!(
        out,
        "ROLE: impl worker. One task, self-contained below. Spec: {}.{}\n\
         Rules: touch ONLY declared Files (+tests they imply). No Spec doc edits. No scope creep.\n\
         End = ONE commit (message normal style, mention task {}). Then worker_done per injected preamble;\n\
         body MUST carry: commit SHA, 1-line summary, leftovers if any. Failure = --outcome failed, never prose-only.\n\
         Blocked -> orca orchestration ask (blocking). Never idle-poll.\n\
         TASK:\n",
        spec_ref(c),
        docs(c),
        t.coord,
    );
    task_block(t, out);
    all_tasks(c.all_tasks, out);
    standards(c.standards, out);
}

/// Verifier spec for `sha` (R6.2). `Verify: none` renders nothing.
pub fn verify_spec(
    t: &Task<'_>,
    c: &Ctx<'_>,
    sha: &GitSha,
    note: Option<&str>,
    out: &mut String,
) -> Result<(), VerifyNone> {
    let check = match t.verify.unwrap_or("") {
        "" | "standard" => "Check: acceptance met, design followed, no scope creep, no unrelated edits, tests touched where task demands.".to_string(),
        "none" => return Err(VerifyNone),
        v => format!("Verify instruction (replaces standard): {v}"),
    };
    let design = c.design.map_or(String::new(), |at| {
        format!(" (pernix item download {} {at})", c.item)
    });
    let _ = writeln!(
        out,
        "ROLE: verifier. Task {} of {}. READ-ONLY — no file writes, no commits.\n\
         Diff under review: git show {sha}\n\
         Judge vs task acceptance below + the Design doc{design}.",
        t.coord,
        spec_ref(c),
    );
    if let Some(n) = note.filter(|n| !n.is_empty()) {
        let _ = writeln!(out, "Impl note: {n}");
    }
    let _ = write!(
        out,
        "{check}\n\
         Report: worker_done per injected preamble, --outcome succeeded (verification performed either way).\n\
         Body line 1 = APPROVE or REJECT: then numbered change requests, exact file:line where possible.\n\
         TASK UNDER VERIFICATION:\n"
    );
    task_block(t, out);
    all_tasks(c.all_tasks, out);
    standards(c.standards, out);
    Ok(())
}

/// Rework spec `n` (R6.3): the impl spec, then the verifier's change requests verbatim.
pub fn rework_spec(t: &Task<'_>, c: &Ctx<'_>, n: u8, requests: &str, out: &mut String) {
    let start = out.len();
    impl_spec(t, c, out);
    let keep = start
        + out
            .get(start..)
            .map_or(0, |s| s.trim_end_matches('\n').len());
    out.truncate(keep);
    let _ = writeln!(
        out,
        "\n\nREWORK {n} — verifier change requests (fix ALL, same rules as original task):\n{}",
        requests.trim_end_matches('\n')
    );
}

/// Doc author or closeout phase spec (R6.4). Each doc has its own author agent, so a brief never
/// relies on what the author of an earlier doc knew.
pub fn phase_spec(
    phase: Phase,
    spec_dir: &str,
    templates: Option<&str>,
    goal: Option<&str>,
    standards_text: Option<&str>,
    out: &mut String,
) {
    let _ = write!(
        out,
        "ROLE: senior systems architect. Phase: {}. Spec dir: {spec_dir}.\n\
         Style: ultra-terse. Drop articles/filler. Code+identifiers exact.\n\
         Blocked/need human input -> orca orchestration ask (blocking), never guess.\n\
         Never run pernix doc commands: the coordinator uploads and submits.\n",
        phase.as_str()
    );
    if phase != Phase::Closeout {
        let templates = templates.unwrap_or("docs/specs/_templates/");
        let _ = write!(
            out,
            "You are the author of this one doc. Work only from this brief, the approved earlier docs, the item, its rulings, the project rulings and the code.\n\
             Rules: write ONLY in {spec_dir}. Templates: {templates}. Frontmatter contract per template.\n\
             Done = doc drafted + status: pending-review flip. Then worker_done per injected preamble, body = doc path + 1-line summary + open points.\n\
             Then stay idle, terminal open: objections and change requests for this doc arrive here as a new task until its approval.\n\
             Never flip status: approved — coordinator's act, human's word.\n"
        );
    }
    let _ = match phase {
        Phase::Requirements => writeln!(
            out,
            "Deliver: {spec_dir}/requirements.md. EARS acceptance criteria. Delete '## Open questions' only when truly none."
        ),
        Phase::Design => writeln!(
            out,
            "Deliver: {spec_dir}/design.md. Read approved requirements.md first. Reuse analysis before new code. Mermaid graph where it pays."
        ),
        Phase::TestCases => writeln!(
            out,
            "Deliver: {spec_dir}/test-cases.md. Input: approved requirements.md + design.md. Grammar: ### TC<n> <title>, Covers: R-ids, one case per user-visible flow, shared preconditions once, no restated AC text."
        ),
        Phase::Dag => {
            out.push_str("Read approved requirements.md + design.md first.\n");
            out.push_str(DAG);
            writeln!(
                out,
                "MUST pass before pending-review flip: pernix spec validate {spec_dir}/tasks.md"
            )
        }
        Phase::Closeout => write!(
            out,
            "All tasks approved. Bring docs and comments in line with the shipped change. Never edit {spec_dir}.\n\
             Input: {spec_dir}/{{requirements,design,tasks}}.md + git diff of this branch vs its base.\n{CLOSEOUT}"
        ),
    };
    if let Some(g) = goal.filter(|g| !g.is_empty()) {
        let _ = writeln!(out, "GOAL:\n{g}");
    }
    standards(standards_text, out);
}

const DAG: &str = "\
Deliver: tasks.md per the DAG grammar (Deps/Files/Agent/Verify/Isolation).
Every task self-contained: worker sees only its block + docs refs. Declare Files write-sets honestly;
same file across tasks => order via Deps. Agent: default `any` — read the agent matrix
ONLY if goal or coordinator names agents; no preemptive read.
Grammar (one task; fields indented two spaces):
- [ ] <coord> <title>          coord = 1, 2.1, 4.1.2 …: unique, dotted numeric
  - Deps: 1, 2.1               optional; coords this task waits on; absent = root
  - Files: src/a.rs, src/b.rs  declared write-set; tasks sharing a file MUST be dep-ordered
  - Agent: any | <agent>[:<model-id>[:<effort>]]   optional, default any; valid values: pernix agents
  - Verify: standard           optional; standard | none | <custom instruction line>
  - Isolation: worktree        optional; task runs in a fresh child worktree, merged back on done
  - <body: purpose, leverage, acceptance criteria — self-contained; worker sees ONLY this + docs refs>
";

const CLOSEOUT: &str = "\
1. docs/architecture/ ABSENT -> skip step 1 entirely, create nothing. Present: update the existing doc
   covering the touched area. New doc ONLY when this spec introduced a large feature, an infrastructure
   concern, or a whole small service. Use docs/architecture/_template.md. Default = no new doc.
2. docs/adr/ ABSENT -> skip step 2 entirely. Present: ADR (docs/adr/_template.md) ONLY when this spec
   closed a real architectural alternative. Default = no ADR.
3. Stale sweep, always: grep docs/, README*, and code comments for names, paths, flows, or behavior
   this branch changed or removed. Fix or delete every stale reference. Nothing describing the old state stays.
Commit once. Done = worker_done per injected preamble, body = files touched (or \"no doc changes\") + stale refs fixed.
";
