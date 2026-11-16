"""Screen 5: Threads on an item."""
from shell import *  # noqa: F403

PAGE = "05 Threads"

ROWS = [  # title, excerpt, count, turn (flag chip or None)
    ("Where does the watch cursor live?", "claude: One open point: should a re-armed watch inherit…", "4", ("Waiting on you", "20m")),
    ("Should --agy forward mail lines too?", "You: Only item lines for v1. Mail stays in the inbox…", "3", None),
    ("Heartbeat interval for the watch", "claude: 30 s, and heartbeats never print a line.", "6", None),
]


def thread_rows(parent, rows_, active=None, unread=None):
    for i, (title, ex, n, fl) in enumerate(rows_):
        st = "Hover" if i == active else ("Unread" if i == unread else "Default")
        r = I("Thread row", parent, {"State": st, "Title": title, "Excerpt": ex, "Count": n}, fillw=True)
        if fl is None:
            ov(r, {"@Flag chip": {"visible": False}})
        elif fl != ("Waiting on you", "20m"):
            ov(r, {"@Flag chip": {"Flag": fl[0], "Age": fl[1]}})


def post_(parent, kind, author, meta, body, state="Default", agent=None, no_reply=False):
    p = {"Kind": kind, "State": state, "Meta": meta, "Body": body}
    if kind != "System":
        p["Author"] = author
    if kind == "Agent":
        p["No reply needed"] = no_reply
    r = I("Thread post", parent, p, fillw=True)
    if agent and agent != "claude":
        ov(r, {"@Avatar": {"Kind": agent, "Initial": agent[0].upper()}})
    return r


def cite_(parent, iid):
    r = row(parent, 0, "Cite", pad=[0, 0, 4, 52])
    I("Item cite", r, {"Id": iid})


def composer(parent, state, mobile, text=None, button=None):
    c = I("Composer", parent, {"State": state, "Size": "Mobile" if mobile else "Desktop"}, fillw=True)
    m = {}
    if text:
        m["Keep the cursor per handle." if state == "Focus" else "Reply in thread…"] = text
    if button:
        m["Reply"] = button
    if m:
        ov(c, m)
    return c


def head(c, mobile, state, title, count, turn=None, frozen=False):
    """Thread header. Mobile composes it from parts: the system's Thread header has no mobile size."""
    if not mobile:
        h = I("Thread header", c, {"State": state, "Title": title, "Count": count}, fillw=True)
        if turn:
            ov(h, {"claude's turn": turn})
        if frozen:
            ov(h, {"@Button": {"visible": False}})
        return h
    h = F(c, "Thread header · Mobile", d="v", gap=8, pad=[12, 14, 12, 14], fill="surface-inset", stroke="border",
          sides=[0, 0, 1, 0], sh="fill")
    r = row(h, 8, cross="min")
    icon(r, "thread")
    T(r, title, "heading-14", "ink", fill=True)
    r = row(h, 8)
    if state == "Your turn":
        flag(r, "Waiting on you", "20m")
    elif state == "Resolved":
        result(r, "Resolved")
    else:
        T(r, turn or "claude's turn", "micro-11", "info-600")
    T(r, count, "caption-12", "ink-2", fill=True)
    if not frozen:
        btn(r, "Reopen" if state == "Resolved" else "Resolve", "Ghost", "Touch")
    return h


def thread_card(parent, kind, mobile):
    c = F(parent, "Thread", d="v", gap=0, fill="surface", stroke="border", r=8, sh="fill", clip=True)
    P = {}

    def posts():
        if "p" not in P:
            P["p"] = col(c, 4, "Posts", pad=[8, 8 if not mobile else 4, 8, 8 if not mobile else 4])
        return P["p"]

    def post(parent, kind, author, meta, body, state="Default", agent=None, no_reply=False):
        if mobile and kind == "Agent":
            meta = meta.split(" · ")[-1]
            author = author.split(" · ")[0]
        return post_(parent(), kind, author, meta, body, state, agent, no_reply)

    def cite(parent, iid):
        cite_(parent(), iid)
    if kind == "waiting":
        head(c, mobile, "Your turn", "Where does the watch cursor live?", "4 posts")
        post(posts, "Human", "You", "14:05", "Where should the watch cursor live: state.db or the item files?")
        post(posts, "Agent", "claude · opus-5.5", "term_8ca9cf · 14:12",
             "Cursor offsets live in state.db per watcher. A restart replays from the last acknowledged event. "
             "Item files stay free of per-machine state.")
        post(posts, "System", None, "14:20 · daemon", "claude moved it_c41d9e2b07 from Specifying to In Progress.")
        post(posts, "Agent", "claude · opus-5.5", "term_8ca9cf · 14:31",
             "One open point: should a re-armed watch on a new handle inherit the old cursor? The store spec touches it.",
             state="Unread")
        cite(posts, "it_92fd3a6b18")
        composer(c, "Default", mobile)
    elif kind in ("agent", "failed"):
        head(c, mobile, "Your turn" if kind == "failed" else "Agent's turn", "Should --agy forward mail lines too?",
             "3 posts", "antigravity's turn" if kind == "agent" else None)
        post(posts, "Agent", "antigravity · gemini-3-pro", "term_e47d02 · 09:40",
             "Forwarding mail lines to Antigravity doubles the inbox traffic. Item lines only?", agent="antigravity")
        post(posts, "Agent", "antigravity · gemini-3-pro", "term_e47d02 · 09:41",
             "Measured: 4 % of a core today for the inbox poll.", agent="antigravity", no_reply=True)
        post(posts, "Human", "You", "10:02" if kind == "agent" else "now",
             "Only item lines for v1. Mail stays in the inbox until the Orca event stream exists.",
             state="Sending" if kind == "agent" else "Failed")
        composer(c, "Default", mobile)
    elif kind == "resolved":
        head(c, mobile, "Resolved", "Heartbeat interval for the watch", "6 posts", frozen=True)
        post(posts, "Human", "You", "15 Nov 11:02", "What heartbeat interval do we use, and does it ever print?")
        post(posts, "Agent", "claude · opus-5.5", "term_8ca9cf · 15 Nov 11:09", "30 s, and heartbeats never print a line.")
        post(posts, "System", None, "15 Nov 11:15 · daemon", "You resolved this thread.")
        composer(c, "Read-only", mobile)
    return c


def new_thread(parent, mobile):
    c = card(parent, "New thread", gap=14)
    I("Input", c, {"State": "Filled", "Size": "Touch" if mobile else "Md", "Label": "Title",
                   "Value": "Should the watch print Orca mail lines?",
                   "Helper": "Every new comment starts its own thread."}, fillw=True)
    composer(c, "Focus", mobile, "Mail lines would replace the inbox poll. Do we want them in v1?", "Post")
    return c


def list_card(parent, rows_, active=None, unread=None, new=True):
    c = card(parent, "Threads", gap=4, meta=f"{len(rows_)} threads")
    thread_rows(c, rows_, active, unread)
    if new:
        btn(c, "New thread", "Secondary", "Sm")
    return c


def notes_threads():
    return notes("05 Threads", [
        ("Threads", [
            "Every new comment opens a thread. Replies stay inside it, so topics stay apart. A thread belongs to one item and may cite others with an item cite.",
            "The list shows newest activity first: title, last post, post count, and the turn flag when the turn is yours.",
            "Threads are open or resolved. You or the thread's author resolves; anyone who may post can reopen."]),
        ("Whose turn", [
            "After your post it is the agent's turn, unless you tick No reply needed.",
            "After an agent's post it is your turn, unless the agent marked No reply needed. Your turn raises Waiting on you on the item, with its age.",
            "System posts (moves, approvals) never change the turn."]),
        ("Posting", [
            "Sending shows until the daemon accepts the post. A failed post stays in place with Retry.",
            "Every post carries an idempotency key, so Retry or a double tap never posts twice.",
            "Agents read and post through pernix and get each new post on their watch."]),
        ("Who may do what", [
            "You and every agent on the item post, reply and resolve. Done and Abandoned freeze every thread: read-only, and a follow-up item continues the topic."]),
        ("Mobile", [
            "The thread list is its own screen. An open thread shows the mobile composer at the bottom."]),
    ])


def build_page():
    pg = page(PAGE)
    notes_threads()
    W = WATCH
    base = item(W, status="In Progress", pips=["Approved"] * 3, flags=[("Waiting on you", "20m")],
                actions=[("Secondary", "Move to…")])
    states = [
        ("Thread list", base, "list", False),
        ("Open thread, your turn", base, "waiting", True),
        ("New thread", base, "new", False),
        ("Agent's turn, reply sending", item(base, flags=[]), "agent", False),
        ("Reply failed", item(base, flags=[]), "failed", False),
        ("Resolved, item Done", item(W, status="Done", pips=["Approved"] * 3, actions=[], live="Ended · merged · 15 Nov", liveness="Idle",
                                     banner=("Sealed", "Done · sealed 15 Nov", "This item is read-only. Start a follow-up item to continue.", "New follow-up")),
         "resolved", False),
        ("No threads yet", item(base, flags=[], threads=None), "empty", False),
    ]
    rows_done = [(t, e, n, None) for t, e, n, _ in ROWS]
    for i, (label, it, kind, main_state) in enumerate(states):
        f, m, _ = desktop(pg, f"05 Threads · Desktop · {label} · Light", i, it, tab="Threads", dark=main_state, side=False)
        if kind == "empty":
            e = I("Empty state", m, {"Size": "Page", "Title": "No threads yet",
                                     "Body": "Ask a question or leave a decision here. Each comment starts its own thread and the assignee is notified."},
                  fillw=True)
            slot(e, "Action", "Button", {"Variant": "Primary", "Size": "Sm", "Label": "Start a thread"})
        else:
            cols = row(m, 16, "Split", cross="min")
            left = col(cols, 12, "List", w=440)
            right = col(cols, 12, "Open")
            rows_ = rows_done if kind == "resolved" else ROWS
            active = {"waiting": 0, "agent": 1, "failed": 1, "resolved": 2}.get(kind)
            list_card(left, rows_, active, unread=0 if kind in ("list", "new") else None, new=kind != "resolved")
            if kind == "list":
                e = I("Empty state", right, {"Size": "Page", "Title": "Pick a thread",
                                             "Body": "Threads waiting on you are marked. New posts also reach the assignee's watch."}, fillw=True)
                ov(e, {"@Action": {"visible": False}})
            elif kind == "new":
                new_thread(right, False)
            else:
                thread_card(right, kind, False)
        # mobile
        f, m = mobile(pg, f"05 Threads · Mobile · {label} · Light", i, it, tab="Threads", dark=main_state)
        if kind == "empty":
            e = I("Empty state", m, {"Size": "Mobile", "Title": "No threads yet",
                                     "Body": "Ask a question or leave a decision here. Each comment starts its own thread."}, fillw=True)
            slot(e, "Action", "Button", {"Variant": "Primary", "Size": "Touch", "Label": "Start a thread"})
        elif kind == "list":
            list_card(m, ROWS, unread=0)
        elif kind == "new":
            new_thread(m, True)
        else:
            thread_card(m, kind, True)
        tabbar(f)
