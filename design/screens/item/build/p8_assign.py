"""Screen 8: Assignment and start, on the Assignments tab."""
from shell import *  # noqa: F403

PAGE = "08 Assignment and start"

HIST = [("#2", "claude · opus-5.5", "16 Nov 11:40", "—", "Running", "4e1b9c0"),
        ("#1", "claude · opus-5.5", "15 Nov 18:02", "15 Nov 18:31", "Failed: dispatch lost on restart", "2f8e7aa")]
HUMAN = item(CACHE, id="it_5d0c7e19a2", title="Run orca repo add on the Windows box", assignee_kind="Human",
             branch_shown=False, branch_text="None", skips="Code Review, QA, PR", agent="claude · opus-5.5")


def start_card(parent, mobile, locked=False):
    c = card(parent, "Start", gap=14)
    g = F(c, "Choices", d="v" if mobile else "h", gap=12, sh="fill")
    for lab, val, helper in (("Agent", "claude", "From the Pernix agent matrix."), ("Model", "opus-5.5", "Models claude accepts."),
                             ("Effort", "medium", "Passed to the worker.")):
        I("Select", g, {"State": "Read-only" if locked else "Filled", "Size": "Touch" if mobile else "Md",
                        "Label": lab, "Value": val, "Helper": helper}, fillw=True)
    T(c, "Start asks the foreman to start the worker in its own Orca terminal. The item moves to Specifying "
         "once the worker is running.", "caption-12", "ink-2", fill=True)
    return c


def current(parent, it, mobile, live, detail, heartbeat):
    c = card(parent, "Current assignment", gap=12, meta="Attempt #2")
    assignee(c, "Agent", it["agent"], "Full", detail, live)
    for k, v in (("Handle", it["handle"]), ("Worktree", "~/orca/workspaces/pernix/watch-cursor"),
                 ("Dispatch", "ctx_7b2b7c647a30"), ("Task", "task_1f07efe1b990"),
                 ("Started", "16 Nov 11:40"), ("Heartbeat", heartbeat), ("Last push", "4e1b9c0 · 6m ago")):
        kv(c, k, v, mono=k not in ("Started", "Heartbeat"), keyw=88 if mobile else 104)
    return c


def history_card(parent, mobile, rows_=HIST):
    c = card(parent, "Assignment history", gap=12, meta=f"{len(rows_)} attempts")
    if mobile:
        for i, (n, ag, st, en, why, sha) in enumerate(rows_):
            r = F(c, n, d="v", gap=4, pad=[8, 0, 8, 0], sh="fill", stroke="hairline" if i else None, sides=[1, 0, 0, 0] if i else None)
            a = row(r, 8)
            T(a, n, "mono-12", "ink-2")
            assignee(a, "Agent", ag)
            T(r, why, "label-13", "ink", fill=True)
            T(r, f"{st} → {en} · {sha}", "mono-12", "ink-2", fill=True)
        return c
    mdtable(c, ["#", "Agent", "Started", "Ended", "End reason", "Last push"],
            [[n, (lambda v: lambda b: assignee(b, "Agent", v))(ag), st, en, why, sha] for n, ag, st, en, why, sha in rows_],
            widths=[32, 170, 110, 110, None, 80])
    return c


def no_runs(parent, mobile):
    e = I("Empty state", parent, {"Size": "Mobile" if mobile else "Column", "Title": "No runs yet",
                                  "Body": "Each start adds an attempt here with its agent, terminal and end reason."}, fillw=True)
    cmd("instance.setProperties", {"ids": [e], "properties": {"Show action": False}})


def human_card(parent):
    c = card(parent, "You hold this item", gap=10)
    assignee(c, "Human", "You", "Full", "avataraps, aps-forvox")
    T(c, "No agent starts this item while you hold it. Steps that need your machine, such as orca repo add on Windows, "
         "stay with you. Skips Code Review, QA and PR, so Move to Done closes it.", "body-14", "ink", fill=True)
    l = col(c, 6, "Steps")
    for done, lab in ((True, "Install Orca 1.9 on win-dev"), (False, "orca repo add C:\\src\\pernix-marketplace"),
                      (False, "Confirm the board shows the repo")):
        I("Checkbox", l, {"Value": "On" if done else "Off", "Label": lab})
    return c


def notes_assign():
    return notes("08 Assignment and start", [
        ("Start", [
            "Start needs Planned, an agent and model from the Pernix agent matrix, and no dependency gated until start.",
            "The UI cannot start a worker itself: the daemon has no Orca terminal of its own, and worker-start must run in the caller's process. Start therefore records a start request.",
            "The foreman's watch receives the request and runs pernix item start, which runs orca orchestration worker-start. The item then moves to Specifying (Spec) or In Progress (One-Off).",
            "While the request waits, the item shows Start requested. You may cancel it until the worker starts.",
            "Only one Primary button per view: Start, or Request restart when the terminal is gone."]),
        ("Liveness", [
            "Working: output or heartbeat in the last minute. Idle: alive, no output. Blocked: the agent waits on input. Gone: the terminal no longer exists.",
            "No heartbeat within 5 minutes of start, a lost dispatch or a gone terminal raises Needs attention with its age."]),
        ("Assignment records", [
            "One record per dispatch attempt: dispatch id, task id, worktree, agent, model, handle, start and end time, end reason and last pushed SHA.",
            "End reasons: done, dropped, failed (with cause), superseded. Records are append-only and survive Done."]),
        ("Who may do what", [
            "You and the foreman start, restart and drop. Dropping moves the item back to Planned; the branch and its pushed commits stay.",
            "An item may be assigned to you. Agents then never start it, and it shows You as the assignee."]),
        ("Mobile", ["Selects open as bottom sheets. The history table becomes stacked rows."]),
    ])


def build_page():
    pg = page(PAGE)
    notes_assign()
    W = WATCH
    planned = item(W, status="Planned", assigned=False, branch_shown=False, pips=["Missing"] * 3, runs="0", no_reports=True)
    run = item(W, status="In Progress", pips=["Approved"] * 3, runs="2", actions=[("Secondary", "Move to…")])
    states = [
        ("Ready to start", item(planned, actions=[("Primary", "Start"), ("Secondary", "Edit")]), "ready", True),
        ("Start requested", item(planned, actions=[("Primary", "Start", "Loading")],
                                 banner=("Info", "Start requested", "Waiting for the foreman to start claude · opus-5.5.", "Cancel request")),
         "requested", False),
        ("Working", run, "working", False),
        ("Agent blocked on you", item(run, flags=[("Waiting on you", "12m")], live="term_8ca9cf · blocked · 12m", liveness="Blocked"),
         "blocked", False),
        ("Terminal gone", item(run, flags=[("Attention", "6m")], live="term_8ca9cf · gone · 6m", liveness="Gone",
                               actions=[("Primary", "Request restart"), ("Secondary", "Drop assignment")],
                               banner=("Error", "claude's terminal is gone", "No heartbeat since 14:02. The branch and its pushed commits stay.", "Open History")),
         "gone", False),
        ("Assigned to you", item(HUMAN, status="In Progress", runs="0", no_reports=True, threads="1",
                                 actions=[("Primary", "Move to Done")]), "human", False),
    ]
    for i, (label, it, kind, main_state) in enumerate(states):
        for dev in ("Desktop", "Mobile"):
            mob = dev == "Mobile"
            if mob:
                f, m = mobile(pg, f"08 Assignment and start · Mobile · {label} · Light", i, it, tab="Overview", dark=main_state)
            else:
                f, m, _ = desktop(pg, f"08 Assignment and start · Desktop · {label} · Light", i, it, tab="Assignments", dark=main_state)
            if kind in ("ready", "requested"):
                start_card(m, mob, locked=kind == "requested")
                no_runs(m, mob)
            elif kind == "human":
                human_card(m)
            else:
                live = {"working": None, "blocked": "Blocked", "gone": "Gone"}[kind]
                detail = it.get("live", "term_8ca9cf · working · 4m")
                current(m, it, mob, live, detail, {"working": "20 s ago", "blocked": "15 s ago", "gone": "14:02, 6m ago"}[kind])
                history_card(m, mob)
            if mob:
                tabbar(f)
