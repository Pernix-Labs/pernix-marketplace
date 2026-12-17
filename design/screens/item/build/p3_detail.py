"""Screen 3: Item detail, one row per status and notice."""
from shell import *  # noqa: F403

PAGE = "03 Item detail"

DEPS_OK = [("it_92fd3a6b18", "Store: orphan branch worktree bootstrap", "until implement", "Done", True),
           ("it_a6e3f20d94", "Engine API on two listeners", "until merge", "QA", False)]
DEPS_BLOCKED = [("it_a6e3f20d94", "Engine API on two listeners", "until start", "QA", False),
                ("it_92fd3a6b18", "Store: orphan branch worktree bootstrap", "until implement", "Done", True)]
FILES = [("design-notes.md", "Markdown · added by you · 2 notes sent", "4 KB", "md"),
         ("replay-after-restart.png", "Posted by you in “Where does the watch cursor live?” · 14:40", "212 KB", "image"),
         ("watch-latency.png", "Posted by claude in “Heartbeat interval for the watch” · 15 Nov", "118 KB", "image")]


def recent(main, it):
    ev = {
        "Draft": [("09:12", "you · in the UI", "Created as Draft")],
        "Planned": [("10:02", "you · in the UI", "Draft → Planned"), ("09:12", "you · in the UI", "Created as Draft")],
        "Abandoned": [("10:30", "you · in the UI", "Abandoned: superseded by it_c41d9e2b07"),
                      ("10:29", "you · in the UI", "Assignment of opencode ended: dropped"),
                      ("15 Nov", "foreman · term_0b7a11", "Assigned opencode · gpt-5.5")],
    }.get(it["status"])
    history(main, ev or [("14:02", f"{it['agent']} · {it['handle']}", it.get("last", "Moved to " + it["status"])),
                         ("11:40", "foreman · term_0b7a11", "Assigned " + it["agent"]),
                         ("10:02", "you · in the UI", "Draft → Planned")], "Recent history", "All in History")


def checks(parent, rows_):
    for nm, res, t in rows_:
        r = row(parent, 10, "Check")
        result(r, res)
        T(r, nm, "label-13", "ink", fill=True)
        T(r, t, "mono-12", "ink-2")


def state_cards(main, it, mobile):
    s, sub = it["status"], it.get("sub")
    if s == "Draft":
        description(main, it, [("p", "Windows CI misses the cargo cache. Root cause not confirmed yet."),
                               ("h3", "Open questions"),
                               ("ul", ["Is it the CRLF lock file or the runner image change on 12 Nov?",
                                       "Does the macOS key need the same fix?"])])
        return
    if s == "Planned":
        description(main, it)
        deps(main, DEPS_BLOCKED, mobile=mobile)
        return
    description(main, it)
    if s == "Specifying":
        stage(main, "Spec docs", "Sequential approval", [
            ("Requirements", "Approved by you · 15 Nov 16:20 · in the UI"),
            ("Design", "Submitted by claude 20m ago. Waits for you."),
            ("Tasks", "Not written yet. Starts once Design is approved.")])
    elif s == "In Progress":
        stage(main, "Implementation", "Tasks 5 of 9", [
            ("Last push", lambda v: T(v, "4e1b9c0 · 6m ago", "mono-12", "ink")),
            ("Next stage", "Code Review by an agent other than claude."),
        ])
    elif s == "Code Review":
        stage(main, "Code Review · round 2 of 3", "Reviewer is independent", [
            ("Reviewer", lambda v: assignee(v, "Agent", "codex · gpt-5.5")),
            ("Round 1", lambda v: (result(v, "Changes requested"), T(v, "3 findings · fixed in 2 commits", "caption-12", "ink-2"))),
            ("Round 2", lambda v: (result(v, "Running"), T(v, "Reviewing 7a03e51..c2d94f8", "mono-12", "ink-2"))),
        ])
    elif s == "QA" and sub == "cases":
        stage(main, "QA · phase 1 of 2: test cases", "Cases on the item branch", [
            ("Author", lambda v: assignee(v, "Agent", "opencode · gpt-5.5")),
            ("Case review", lambda v: assignee(v, "Agent", "antigravity · gemini-3")),
            ("Cases", lambda v: T(v, "docs/test-cases/feature/watch-cursor-replay.md · 12 cases", "mono-12", "ink", fill=True)),
        ])
    elif s == "QA":
        stage(main, "QA · phase 2 of 2: execution", "Head 9d41ac7", [
            ("Runner", lambda v: assignee(v, "Agent", "codex · gpt-5.5")),
            ("Results", lambda v: (lambda r: (result(r, "PASS"), T(r, "10", "label-13"), result(r, "FAIL"),
                                              T(r, "1", "label-13"), result(r, "WAIVED"), T(r, "1", "label-13")))(row(v, 6, wrap=True))),
            ("Fail class", "TC-07 is a code defect. The item goes back to In Progress when the run report is attached."),
        ])
    elif s == "PR":
        rows_ = {"ci": [("build · macos-14", "PASS", "4m"), ("build · windows-2022", "Running", "6m"),
                        ("build · ubuntu-24.04", "PASS", "3m")],
                 "red": [("build · macos-14", "PASS", "4m"), ("build · windows-2022", "FAIL", "7m"),
                         ("build · ubuntu-24.04", "PASS", "3m")],
                 "merge": [("build · macos-14", "PASS", "4m"), ("build · windows-2022", "PASS", "7m"),
                           ("build · ubuntu-24.04", "PASS", "3m")],
                 "merged": [("Merged into main", "PASS", "a91c3e2"), ("Worktree removed", "PASS", "2m"),
                            ("Branch deleted", "Running", "now")]}[sub]
        c = card(main, "Pull request #41", meta={"ci": "CI running", "red": "CI failed on retry 1",
                                                 "merge": "Ready to merge", "merged": "Cleanup"}[sub])
        checks(c, rows_)
    elif s == "Done" or s == "Abandoned":
        pass
    dl = [(a, b, c, "Done", True) for a, b, c, _, _ in DEPS_OK] if s in ("Done", "Abandoned") else DEPS_OK
    if not mobile:
        deps(main, dl)
        attachments(main, FILES)
        recent(main, it)
    else:
        deps(main, dl, mobile=True)
        attachments(main, FILES)
        recent(main, it)


def notes_detail():
    return notes("03 Item detail", [
        ("What the page shows", [
            "Header: type, id, status, doc pips (Spec), flags with age, title, and the actions the viewer may take.",
            "One notice under the header at most. The most severe wins: tampered, then failed or paused, then edited on two machines.",
            "Tabs: Overview, Docs (Spec only), Threads, Reports, History, Assignments. Mobile keeps four tabs; History and Assignments sit at the end of Overview.",
            "Details panel: assignee with liveness, agent and model, project (Orca project) and repo, branch, skips, Auto Approve and Auto Merge (Spec)."]),
        ("Statuses and moves", [
            "One-Off: Draft → Planned → In Progress → Code Review → QA → PR → Done.",
            "Spec: Draft → Planned → Specifying → In Progress → Code Review → QA → PR → Done. A One-Off never enters Specifying.",
            "Backward: Code Review → In Progress on changes requested. QA → In Progress on a code FAIL. QA → Code Review after a fix inside QA. PR → In Progress only when PR comments change approved scope.",
            "Red CI, a conflict or a rebase keeps the item in PR with the same assignee.",
            "Any active status → Planned when the assignment is dropped. Any active status → Draft when scope reopens. Any non-terminal status → Abandoned with a reason.",
            "Report-only One-Offs carry the skips Code Review, QA, PR and go In Progress → Done."]),
        ("Who may do what", [
            "You: every move the rules allow, Abandon, Override with a reason, edit Auto Approve, Auto Merge and skips.",
            "Foreman: moves its workflow drives, Abandon for items it created that nobody approved, or any item with the human's quoted words, Override with a reason.",
            "Assignee: moves its own work forward. It can never be the Code Review or QA agent of its own item.",
            "The daemon enforces every rule and returns the specific error; the UI shows it, it never decides."]),
        ("Description and attachments", [
            "The description is markdown, edited with the markdown editor (06.4) on the Edit page and rendered here.",
            "Attachments lists files and images. An image posted with a thread message shows under that message and here, with the thread it came from. Clicking an image opens it full size.",
            "Clicking a markdown file (or Annotate) opens it rendered for annotation: page 14 Markdown annotation."]),
        ("Dependencies and gate points", [
            "until start: the item cannot start until the dependency is Done.",
            "until implement: Specifying may run; In Progress waits.",
            "until merge: the work may run; the merge waits.",
            "An unresolved dependency shows the Blocked flag with its age. A lock icon marks a dependency that still holds."]),
        ("Immutability", [
            "Done and Abandoned are sealed and read-only, threads included. Follow-ups are new linked items.",
            "A sealed item whose files drift from the seal shows Tampered; restoring the sealed version is the only fix (Danger).",
            "Two machines editing the same item between syncs: the last writer wins and the losing values go to History. Info notice, no action required."]),
        ("Flags (derived, never set by hand)", [
            "Blocked: unresolved dependency or the running-item cap is full.",
            "Waiting on you: an approval, a thread turn or a merge only you can give.",
            "Waiting on foreman: an auto-approved doc, a verdict or a round cap.",
            "Needs attention: dispatch failed or lost, terminal gone, or no heartbeat within 5 minutes of start. Paused: fleet pause."]),
    ])


def build_page():
    pg = page(PAGE)
    notes_detail()
    W, CA = WATCH, CACHE
    states = [
        ("Draft", item(CA, status="Draft", assigned=False, branch_shown=False, threads="1", runs="0", no_reports=True,
                       actions=[("Primary", "Move to Planned"), ("Secondary", "Edit")]), False),
        ("Planned · blocked", item(W, status="Planned", assigned=False, branch_shown=False, runs="0", no_reports=True,
                                   pips=["Missing", "Missing", "Missing"], flags=[("Blocked", "1d")],
                                   actions=[("Primary", "Start", "Disabled"), ("Secondary", "Edit")]), False),
        ("Specifying", item(W, status="Specifying", pips=["Approved", "Pending review", "Missing"],
                            flags=[("Waiting on you", "20m")], actions=[("Primary", "Review Design")]), False),
        ("In Progress", item(W, status="In Progress", pips=["Approved", "Approved", "Approved"],
                             actions=[("Secondary", "Move to…")], last="Pushed 4e1b9c0"), True),
        ("Code Review · round 2", item(W, status="Code Review", pips=["Approved"] * 3, reports="2",
                                       actions=[("Secondary", "Move to…")], last="Requested review round 2"), False),
        ("QA · cases", item(W, status="QA", sub="cases", pips=["Approved"] * 3, reports="2",
                            actions=[("Secondary", "Move to…")], last="Attached test cases"), False),
        ("QA · execution", item(W, status="QA", sub="exec", pips=["Approved"] * 3, reports="3",
                                flags=[("Waiting on foreman", "8m")], actions=[("Secondary", "Move to…")],
                                last="Attached run report 1"), False),
        ("PR · CI running", item(W, status="PR", sub="ci", pips=["Approved"] * 3, reports="3",
                                 actions=[("Secondary", "Open PR")], last="Opened PR #41"), False),
        ("PR · CI failed", item(W, status="PR", sub="red", pips=["Approved"] * 3, reports="3",
                                banner=("Warning", "CI failed on windows-2022",
                                        "claude is fixing it on the same branch. The item stays in PR.", "Open run"),
                                actions=[("Secondary", "Open PR")], last="CI failed on windows-2022"), False),
        ("PR · merge waits for you", item(W, status="PR", sub="merge", pips=["Approved"] * 3, reports="3",
                                          flags=[("Waiting on you", "12m")],
                                          actions=[("Primary", "Approve merge"), ("Secondary", "Open PR")],
                                          last="CI green on 9d41ac7"), False),
        ("PR · merged, cleaning up", item(W, status="PR", sub="merged", pips=["Approved"] * 3, reports="3",
                                          banner=("Success", "Merged", "PR #41 merged into main. Cleanup is running.", "Open PR"),
                                          actions=[("Secondary", "Open PR")], last="Merged PR #41"), False),
        ("Done · sealed", item(W, status="Done", pips=["Approved"] * 3, reports="3", live="Ended · merged · 15 Nov", liveness="Idle",
                               banner=("Sealed", "Done · sealed 15 Nov", "This item is read-only. Start a follow-up item to continue.", "New follow-up"),
                               actions=[], last="Sealed"), False),
        ("Abandoned", item(CA, status="Abandoned", assigned=False, unassigned_detail="Assignment ended 15 Nov · dropped", branch_shown=False, threads="2", runs="1", no_reports=True,
                           banner=("Sealed", "Abandoned by you · 15 Nov", "“Superseded by it_c41d9e2b07.” This item is read-only.", "Open it_c41d9e2b07"),
                           actions=[], last="Abandoned"), False),
        ("Tampered", item(W, status="Done", pips=["Approved"] * 3, reports="3", flags=[("Tampered", "2h")],
                          live="Ended · merged · 15 Nov", liveness="Idle",
                          banner=("Error", "Tampered after sealing", "2 files differ from the seal: item.md, threads/t_02.jsonl.", "Show changes"),
                          actions=[("Danger", "Restore sealed version")], last="Seal check failed"), False),
        ("Edited on two machines", item(W, status="In Progress", pips=["Approved"] * 3,
                                        banner=("Info", "Edited on two machines", "Kept the title from mac-studio at 14:05. The other value is in history.", "View history"),
                                        actions=[("Secondary", "Move to…")], last="Title kept from mac-studio"), False),
    ]
    for i, (label, it, main_state) in enumerate(states):
        f, m, _ = desktop(pg, f"03 Item detail · Desktop · {label} · Light", i, it, dark=main_state)
        state_cards(m, it, False)
        f, m = mobile(pg, f"03 Item detail · Mobile · {label} · Light", i, it, dark=main_state)
        state_cards(m, it, True)
        mobile_details(m, it)
        tabbar(f)
