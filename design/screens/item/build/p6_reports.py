"""Screen 6: Review and QA reports on the Reports tab."""
from shell import *  # noqa: F403

PAGE = "06 Review and QA reports"

REVIEW_1 = [("h2", "Code Review · round 1 · changes requested"),
            ("p", "Diff 3be0a41..7a03e51 on pernix/watch-cursor-replay. Reviewer codex · gpt-5.1, independent of the assignee."),
            ("h3", "Findings"),
            ("tablew", ([["#", "Severity", "Finding"],
                       ["1", "Major", "Cursor is written before the line is printed; a crash loses one event."],
                       ["2", "Major", "Self-exclusion compares pty ids, which change after re-attach."],
                       ["3", "Minor", "watch --json omits the item title."]], [24, 80, None])),
            ("p", "Verdict: changes requested. Back to In Progress for claude.")]

REVIEW_3 = [("h2", "Code Review · round 3 · changes requested"),
            ("p", "New commits c2d94f8..e5a10b3 only. Reviewer codex · gpt-5.1."),
            ("h3", "Findings"),
            ("tablew", ([["#", "Severity", "Finding"],
                       ["1", "Major", "Replay still re-sends event 412 after a crash between write and ack."],
                       ["2", "Minor", "The watch help text names the old --follow flag."]], [24, 80, None])),
            ("p", "Verdict: changes requested. Third rejection from Code Review: the foreman decides.")]

CASES = [("TC-01", "Watch prints a line for a change by another handle", "feature", "Approved"),
         ("TC-02", "Own changes are not printed", "feature", "Approved"),
         ("TC-03", "Daemon restart replays missed events once", "feature", "Approved"),
         ("TC-04", "Heartbeats never print", "feature", "Approved"),
         ("TC-05", "Foreman query watch sees a new item", "feature", "Changes requested"),
         ("TC-06", "Board loads with 200 items under 200 ms", "product", "Approved")]

RUN = [("TC-01", "PASS", "", ""), ("TC-02", "PASS", "", ""), ("TC-03", "FAIL", "Code", "Replayed event 412 twice"),
       ("TC-04", "PASS", "", ""), ("TC-05", "PASS", "", ""),
       ("TC-06", "WAIVED", "", "Needs the Windows host. Follow-up it_7e21b9c044"),
       ("TC-07", "BLOCKED", "Environment", "Orca socket not reachable in the QA worktree")]


def rounds(parent, mobile, cap=False):
    c = card(parent, "Code Review", gap=0, meta="Round cap 3")
    data = [("Round 1", "codex · gpt-5.1", "Changes requested", "3 findings", "review-1.md · 15 Nov 16:40"),
            ("Round 2", "codex · gpt-5.1", "Changes requested" if cap else "Approved", "1 finding" if cap else "0 findings", "review-2.md · 16 Nov 09:05")]
    if cap:
        data.append(("Round 3", "codex · gpt-5.1", "Changes requested", "2 findings", "review-3.md · 16 Nov 13:50"))
    for i, (rn, who, verdict, n, att) in enumerate(data):
        r = F(c, rn, d="v", gap=8, pad=[10, 0, 10, 0], sh="fill",
              stroke="hairline" if i else None, sides=[1, 0, 0, 0] if i else None)
        a = row(r, 12)
        T(a, rn, "label-13-strong", "ink")
        result(a, verdict)
        T(a, n, "caption-12", "ink-2")
        assignee(r, "Agent", who)
        T(r, att, "mono-12", "ink-2", fill=True)
    return c


def qa_card(parent, phase, mobile):
    c = card(parent, "QA", gap=0, meta="Phase 1 cases · phase 2 execution")
    data = [("Phase 1 · cases", "opencode · gpt-5.1", "Reviewed by antigravity", "Approved" if phase != "cases" else "Running",
             "docs/test-cases/feature/watch-cursor-replay.md")]
    if phase == "exec":
        data.append(("Phase 2 · run 1", "codex · gpt-5.1", "Head 9d41ac7", "Changes requested", "qa-run-1.md · 16 Nov 12:20"))
    for i, (ph, who, sub, res, att) in enumerate(data):
        r = F(c, ph, d="v", gap=6, pad=[10, 0, 10, 0], sh="fill", stroke="hairline" if i else None, sides=[1, 0, 0, 0] if i else None)
        a = row(r, 12)
        T(a, ph, "label-13-strong", "ink")
        result(a, res)
        T(a, sub, "caption-12", "ink-2")
        assignee(r, "Agent", who)
        T(r, att, "mono-12", "ink-2", fill=True)
    return c


def case_table(parent, mobile):
    c = card(parent, "Test cases · 6", gap=12, meta="Case review by antigravity · gemini-3-pro")
    if mobile:
        for cid, title, kind, verdict in CASES:
            r = col(c, 4, cid)
            a = row(r, 8)
            T(a, cid, "mono-12", "ink-2")
            result(a, verdict)
            T(r, title, "label-13", "ink", fill=True)
        return c
    mdtable(c, ["Case", "Title", "Folder", "Case review"],
            [[cid, title, kind, (lambda v: lambda b: result(b, v))(verdict)] for cid, title, kind, verdict in CASES],
            widths=[72, None, 96, 160])
    T(c, "TC-05: “Use a project filter, not a repo path, so the case survives a repo rename.” antigravity, 11:52",
      "caption-12", "ink-2", fill=True)
    return c


def run_table(parent, mobile):
    c = card(parent, "QA run 1 · head 9d41ac7", gap=12, meta="4 pass · 1 fail · 1 blocked · 1 waived")
    if mobile:
        for cid, res, cls, note in RUN:
            r = col(c, 4, cid)
            a = row(r, 8)
            T(a, cid, "mono-12", "ink-2")
            result(a, res)
            if cls:
                T(a, cls, "caption-12", "ink-2")
            if note:
                T(r, note, "label-13", "ink", fill=True)
        return c
    mdtable(c, ["Case", "Result", "Fail class", "Note"],
            [[cid, (lambda v: lambda b: result(b, v))(res), cls or "—", note or "—"] for cid, res, cls, note in RUN],
            widths=[72, 120, 120, None])
    T(c, "A code FAIL sends the item back to In Progress. A case FAIL returns to phase 1. An environment FAIL keeps the item in QA with a flag.",
      "caption-12", "ink-2", fill=True)
    return c


def notes_reports():
    return notes("06 Review and QA reports", [
        ("Code Review", [
            "An independent agent runs assisted-review on the branch diff. The daemon rejects a Code Review agent that is the item's assignee.",
            "Each round attaches review-<n>.md with a verdict and finding counts. Changes requested moves the item back to In Progress.",
            "After a fix made inside QA, Code Review reviews only the new commits."]),
        ("QA", [
            "Phase 1 cases: the QA agent writes cases under docs/test-cases/product/ (whole product) or docs/test-cases/feature/ (this item) on the item branch; a second agent reviews them. Phase 1 may start once Design is approved.",
            "Phase 2 execution: an agent other than the case author runs the cases and attaches a run report with PASS, FAIL or BLOCKED per case and the head SHA.",
            "Each FAIL is classed: code (back to In Progress), case (back to phase 1) or environment (stays in QA, flag set).",
            "A host-only case that cannot run here is waived with a reason and spawns a follow-up item."]),
        ("Round cap and override", [
            "Rounds are counted per stage. The third rejection from one stage sets Waiting on foreman.",
            "Override passes the cap and needs a reason. You or the foreman may override; the reason goes to History.",
            "Override is the only Danger action on this tab."]),
        ("Mobile", ["Tables become stacked rows: id and result first, then the title or note."]),
    ])


def build_page():
    pg = page(PAGE)
    notes_reports()
    W = WATCH
    base = item(W, pips=["Approved"] * 3, reports="3", actions=[("Secondary", "Move to…")])
    states = [
        ("Code Review rounds", item(base, status="Code Review", reports="2"), "review", True),
        ("QA phase 1, cases in review", item(base, status="QA"), "cases", False),
        ("QA phase 2, run report", item(base, status="QA", flags=[("Waiting on foreman", "8m")]), "exec", False),
        ("Round cap reached", item(base, status="Code Review", reports="3", flags=[("Waiting on foreman", "25m")],
                                   actions=[("Danger", "Override"), ("Secondary", "Move to…")],
                                   banner=("Warning", "Third rejection from Code Review",
                                           "The foreman decides: override with a reason, or move the item back to Planned.", "Open review-3.md")),
         "cap", False),
    ]
    for i, (label, it, kind, main_state) in enumerate(states):
        for dev in ("Desktop", "Mobile"):
            mob = dev == "Mobile"
            if mob:
                f, m = mobile(pg, f"06 Review and QA · Mobile · {label} · Light", i, it, tab="Reports", dark=main_state)
            else:
                f, m, _ = desktop(pg, f"06 Review and QA · Desktop · {label} · Light", i, it, tab="Reports", dark=main_state, side=False)
            if kind in ("review", "cap"):
                if mob:
                    rounds(m, True, kind == "cap")
                    md(m, (REVIEW_3[:3] + [("ul", ["1. Major: replay re-sends event 412 after a crash.",
                                                   "2. Minor: help text names the old --follow flag."])]) if kind == "cap" else
                       (REVIEW_1[:3] + [("ul", ["1. Major: cursor written before the line is printed.",
                                                "2. Major: self-exclusion compares pty ids.", "3. Minor: --json omits the title."])]), pad=16)
                else:
                    cols = row(m, 16, "Split", cross="min")
                    left = col(cols, 12, "Rounds", w=480)
                    rounds(left, False, kind == "cap")
                    md(cols, REVIEW_3 if kind == "cap" else REVIEW_1, pad=24)
            elif kind == "cases":
                if mob:
                    qa_card(m, "cases", True)
                    case_table(m, True)
                else:
                    cols = row(m, 16, "Split", cross="min")
                    left = col(cols, 12, "Stages", w=480)
                    rounds(left, False)
                    qa_card(left, "cases", False)
                    case_table(cols, False)
            else:
                if mob:
                    qa_card(m, "exec", True)
                    run_table(m, True)
                else:
                    cols = row(m, 16, "Split", cross="min")
                    left = col(cols, 12, "Stages", w=480)
                    rounds(left, False)
                    qa_card(left, "exec", False)
                    run_table(cols, False)
            if mob:
                tabbar(f)
