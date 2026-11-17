"""Pages: item atoms (chips, pips, badges, avatars, assignee), cards and columns, navigation, tabs, filter bar."""
import os

from core import *  # noqa: F403
from sheets_a import ICON, ICONS, LIB, page, sheet, section, notes

SKEY = {s: s.lower().replace(" ", "-") for s in STATUS}


def status_chip(st):
    k = SKEY[st]
    # r-xs corners and no dot, so a status never reads as a flag (flags are pills with a dot)
    f = F(None, f"Status={st}", d="h", pad=[3, 7, 3, 7], r=3, fill=f"status/{k}-wash", cross="center")
    T(f, st, "micro-11", f"status/{k}-ink")
    return comp(f)


def flag_chip(key):
    label, tok, style = FLAGS[key]
    fill, stroke, ink, dash = "surface", "control", "ink", None
    dtok = tok
    if style == "wash":
        fill, stroke, ink, dtok = "flag/waiting-wash", None, "flag/waiting-ink", "flag/waiting-ink"
    if style == "solid":
        fill, stroke, ink, dtok = "negative-solid", None, "on-solid", "on-solid"
    if style == "dashed":
        stroke, ink, dash = "negative-600", "negative-600", [3, 2]
    f = F(None, f"Flag={key}", d="h", gap=5, pad=[2, 8, 2, 7], r=999, fill=fill, stroke=stroke, dash=dash,
          cross="center")
    dot(f, dtok, 6)
    T(f, label, "micro-11", ink)
    age = T(f, "3h", "micro-11", "ink-3" if style in ("outline", "dashed") else ink)
    if style in ("wash", "solid"):
        setp(age, opacity=0.75)
    c = comp(f)
    tprop(c, "Age", age)
    return c


def pip(state):
    fill, stroke, ink, dash = {"Missing": (None, "control", "ink-3", [2, 2]),
                               "Draft": ("sunken", "control", "ink-2", None),
                               "Pending review": ("caution-50", "caution-600", "caution-600", None),
                               "Approved": ("positive-600", None, "on-solid", None),
                               "Changes requested": ("negative-50", "negative-600", "negative-600", None)}[state]
    f = F(None, f"State={state}", d="h", w=18, h=18, r=3, fill=fill, stroke=stroke, dash=dash, main="center",
          cross="center")
    t = T(f, "D", "micro-11", ink, align="center")
    c = comp(f)
    tprop(c, "Letter", t)
    return c


RESULT = {"Pass": ("positive-50", "positive-600", "PASS"), "Fail": ("negative-50", "negative-600", "FAIL"),
          "Blocked": ("caution-50", "caution-600", "BLOCKED"), "Waived": ("sunken", "ink-2", "WAIVED"),
          "Running": ("info-50", "info-600", "Running"), "Approved": ("positive-50", "positive-600", "Approved"),
          "Changes requested": ("negative-50", "negative-600", "Changes requested")}


def result_marker(kind):
    wash, ink, word = RESULT[kind]
    f = F(None, f"Result={kind}", d="h", gap=5, pad=[2, 8, 2, 7], r=999, fill=wash, cross="center")
    dot(f, ink, 6)
    t = T(f, word, "micro-11", ink)
    c = comp(f)
    tprop(c, "Label", t)
    return c


HEALTH = {"Positive": "positive-600", "Caution": "caution-600", "Negative": "negative-600", "Info": "info-600",
          "Neutral": "ink-3"}


def health(tone, size):
    f = F(None, f"Tone={tone}, Size={size}", d="h", gap=6, cross="center")
    dot(f, HEALTH[tone], 7)
    t = T(f, {"Positive": "Healthy", "Caution": "Degraded", "Negative": "Not reachable", "Info": "Local commits only",
              "Neutral": "Skipped"}[tone], "label-13-strong" if size == "Md" else "caption-12",
          "ink" if size == "Md" else "ink-2")
    c = comp(f)
    tprop(c, "Label", t)
    return c


ASSETS = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets", "agents")
LOGO = ("claude", "opencode", "antigravity")   # agents with a logo; any other agent gets its initial
OPENCODE = "M16 6H8v12h8V6zm4 16H4V2h16v20z"     # design/assets/agents/opencode.svg, 24 px box


def avatar(kind, size):
    d = 20 if size == "Sm" else 28
    rad = 5 if size == "Sm" else 7
    t = None
    if kind == "Human":
        f = F(None, f"Kind={kind}, Size={size}", d="h", w=d, h=d, r=999, fill="accent-50", main="center", cross="center")
        t = T(f, "A", "micro-11", "accent-ink")
    elif kind == "Unassigned":
        f = F(None, f"Kind={kind}, Size={size}", d="h", w=d, h=d, r=999, stroke="control", dash=[2, 2],
              main="center", cross="center")
    elif kind == "opencode":
        # monochrome mark: drawn as a vector so it follows ink in both modes
        f = F(None, f"Kind={kind}, Size={size}", d="h", w=d, h=d, r=rad, fill="surface", stroke="border",
              main="center", cross="center", clip=True)
        gh = round(d * 0.6)   # the mark is 16 x 20 inside its 24 box
        v = cmd("vector.create", {"path": OPENCODE, "x": 0, "y": 0, "width": round(gh * 0.8), "height": gh, "parent": f,
                                  "name": "opencode", "props": {"fill": col("ink"), "stroke": None}})
        bind(v, "fill", "ink")
    elif kind in LOGO:
        # brand logo image, the one raw-colour exception besides notes paper
        f = F(None, f"Kind={kind}, Size={size}", w=d, h=d, r=rad, clip=True)
        cmd("image.place", {"path": os.path.join(ASSETS, kind + ".png"), "x": 0, "y": 0, "width": d, "height": d,
                            "parent": f, "mode": "fill"})
    elif kind == "Other":
        f = F(None, f"Kind={kind}, Size={size}", d="h", w=d, h=d, r=rad, fill="sunken", stroke="control",
              main="center", cross="center")
        t = T(f, "G", "micro-11", "ink-2")
    else:
        f = F(None, f"Kind={kind}, Size={size}", d="h", w=d, h=d, r=rad, fill=AGENT[kind],
              main="center", cross="center")
        t = T(f, kind[0].upper(), "micro-11", "#FFFFFF")
    c = comp(f)
    if t:
        tprop(c, "Initial", t)
    return c


def liveness(state):
    tok = {"Working": "positive-600", "Idle": "ink-3", "Blocked": "caution-600", "Gone": "negative-600"}[state]
    f = F(None, f"State={state}", d="h", w=10, h=10, r=999, fill="surface", main="center", cross="center")
    dot(f, tok, 7)
    return comp(f)


def assignee(kind, density):
    f = F(None, f"Kind={kind}, Density={density}", d="h", gap=8 if density == "Full" else 6, cross="center")
    av_kind = {"Agent": "claude", "Human": "Human", "Unassigned": "Unassigned"}[kind]
    if density == "Compact":
        a = I(LIB["Avatar"][(av_kind, "Sm")], f, name="Avatar")
        lab = {"Agent": "opus-5.5", "Human": "You", "Unassigned": "Unassigned"}[kind]
        t = T(f, lab, "caption-12", "ink-2" if kind != "Unassigned" else "ink-3")
        c = comp(f)
        tprop(c, "Label", t)
        if kind == "Agent":
            swap(c, "Avatar", a)
        return c
    av = F(f, "Avatar", w=28, h=28)
    a = I(LIB["Avatar"][(av_kind, "Md")], av, name="Avatar")
    lv = None
    if kind == "Agent":
        lv = I(LIB["Liveness"]["Working"], av, name="Liveness")
        setp(lv, x=20, y=20)
    tx = F(f, "Text", d="v", gap=1)
    name = {"Agent": "opus-5.5", "Human": "You", "Unassigned": "Unassigned"}[kind]
    det = {"Agent": "term_8ca9cf · working · 2m", "Human": "avataraps, aps-forvox",
           "Unassigned": "Next start: claude · opus-5.5"}[kind]
    n = T(tx, name, "label-13-strong", "ink")
    d = T(tx, det, "mono-12" if kind == "Agent" else "caption-12", "ink-2")
    c = comp(f)
    tprop(c, "Name", n)
    tprop(c, "Detail", d)
    if lv:
        swap(c, "Avatar", a)
        swap(c, "Liveness", lv)
    return c


def count_badge(tone):
    fill, ink = {"Neutral": ("sunken", "ink-2"), "Accent": ("accent-solid", "on-solid"),
                 "Alert": ("flag/waiting-ink", "on-solid")}[tone]
    f = F(None, f"Tone={tone}", d="h", pad=[1, 6, 1, 6], r=999, fill=fill, cross="center", main="center")
    t = T(f, "3", "micro-11", ink)
    c = comp(f)
    tprop(c, "Count", t)
    return c


def atoms():
    pg = page("03.1 Status, flags, pips")
    s = sheet(pg, "03.1", "Status, flags, pips", "The item vocabulary. Status chips are square-cornered washes with no "
              "dot; flag chips are pills with a dot and carry their age; doc pips show the state of each Spec doc. Type badge and count badge.")
    body = section(s, "Status chip · Status", d="v", note="Lifecycle order. A One-Off never shows Specifying. r-xs corners, no dot: "
                    "the shape tells a status from a flag before the colour does. Where a status labels a column, a "
                    "rail segment or a move target, it uses the same square mark (8 px, 2 px corners).")
    LIB["Status chip"] = {st: status_chip(st) for st in STATUS}
    combine(list(LIB["Status chip"].values()), "Status chip", body, cols=9, gap=12)
    body = section(s, "Flag chip · Flag (text property Age)", d="v",
                   note="Flags are derived by the daemon and never set by hand. The age is time since the flag rose: "
                        "14m, 3h, 2d. Waiting on you is the only filled flag besides Needs attention.")
    LIB["Flag chip"] = {k: flag_chip(k) for k in FLAGS}
    combine(list(LIB["Flag chip"].values()), "Flag chip", body, cols=6, gap=12)
    body = section(s, "Doc pip · State (text property Letter)", d="v",
                   note="R, D and T for Requirements, Design and Tasks, always in that order.")
    LIB["Doc pip"] = {st: pip(st) for st in ("Missing", "Draft", "Pending review", "Approved", "Changes requested")}
    combine(list(LIB["Doc pip"].values()), "Doc pip", body, cols=5, gap=16)
    body = section(s, "Doc pips in use", d="h", gap=32)
    for cap, states in (("Specifying, Design waits on you", ("Approved", "Pending review", "Draft")),
                        ("Changes requested on Tasks", ("Approved", "Approved", "Changes requested")),
                        ("All approved", ("Approved", "Approved", "Approved")),
                        ("Just planned", ("Missing", "Missing", "Missing"))):
        g = F(body, cap, d="v", gap=6)
        row = F(g, "Doc pips", d="h", gap=3)
        for letter, st in zip("RDT", states):
            I(LIB["Doc pip"][st], row, {"Letter": letter})
        T(g, cap, "caption-12", "ink-2")
    body = section(s, "Type badge · Type", d="v")
    tb = {}
    for t in ("One-Off", "Spec"):
        f = F(None, f"Type={t}", d="h", pad=[1, 6, 1, 6], r=3, fill="sunken" if t == "One-Off" else None,
              stroke="control" if t == "Spec" else None, cross="center")
        T(f, t, "micro-11", "ink-2")
        tb[t] = comp(f)
    LIB["Type badge"] = tb
    combine(list(tb.values()), "Type badge", body, cols=2, gap=12)
    body = section(s, "Count badge · Tone (text property Count)", d="v")
    LIB["Count badge"] = {t: count_badge(t) for t in ("Neutral", "Accent", "Alert")}
    combine(list(LIB["Count badge"].values()), "Count badge", body, cols=3, gap=12)
    body = section(s, "Result · Result (text property Label)", d="v",
                   note="Outcomes inside reports: QA case results, review verdicts and CI checks. Same shape as the "
                        "status chip on the shared feedback washes, so it never reads as an item status.")
    LIB["Result"] = {k: result_marker(k) for k in RESULT}
    combine(list(LIB["Result"].values()), "Result", body, cols=7, gap=12)
    body = section(s, "Health · Tone × Size (text property Label)", d="v",
                   note="Dot plus word for the health of a service, repo or sync. Md heads a panel; Sm sits in rows.")
    LIB["Health"] = {(t, z): health(t, z) for z in ("Md", "Sm") for t in HEALTH}
    combine(list(LIB["Health"].values()), "Health", body, cols=5, gap=16)
    notes("Status, flags, pips", [
        ("Statuses (lifecycle)", [
            "Draft: captured, not ready. Foreman proposals wait here for your go.",
            "Planned: ready to start; may still wait on dependencies.",
            "Specifying (Spec only): the assignee writes Requirements, Design and Tasks.",
            "In Progress: the assignee implements; an assignee is required.",
            "Code Review: an independent agent runs assisted-review; the implementer may not review.",
            "QA: an independent agent runs cases, then execution.",
            "PR: PR open, CI running; red CI keeps the item in PR with the same assignee.",
            "Done: merged or delivered; sealed and read-only. Abandoned: dropped with a reason; read-only."]),
        ("Flags (derived, each with its age)", [
            "Blocked: an unresolved dependency, or the running-item cap is full.",
            "Waiting on you: an approval, a thread turn or a merge only you can give.",
            "Waiting on foreman: an auto-approved doc, a verdict or a round cap.",
            "Needs attention: dispatch failed or lost, terminal gone, or no heartbeat 5 min after spawn.",
            "Paused: fleet pause, with the pushed SHA recorded.",
            "Tampered: a sealed item's files changed after Done."]),
        ("Doc pips", ["Missing (dashed), Draft, Pending review, Approved (solid), Changes requested.",
                      "An edit to an approved doc resets it to Draft. Approval is sequential: R, then D, then T."]),
        ("Status versus flag", ["Status: one per item, square-cornered wash chip, word only. Columns, the board "
                                "rail, the status switcher and move targets use the square status mark.",
                                "Flag: zero or more, pill with a round dot, word and age. Never square."]),
        ("Rules", ["Show at most 3 flags on a card; the rest collapse to +n with all of them in the tooltip.",
                   "Never show a flag's internal name. Labels are the words above.",
                   "Result is for outcomes inside a report (PASS, FAIL, BLOCKED, WAIVED, Running, Approved, "
                   "Changes requested). Health is for services and repos. Neither replaces a status chip."]),
    ])

    pg = page("03.2 Assignee and avatars")
    s = sheet(pg, "03.2", "Assignee and avatars", "Who holds an item: an agent (with its model and terminal handle), "
              "you, or nobody. Agents are rounded squares showing their logo (claude, opencode, antigravity) or, without a logo, "
              "their initial. The human is a circle.")
    body = section(s, "Avatar · Kind × Size", d="v", note="claude, opencode and antigravity show their logo "
                    "(design/assets/agents/). codex and Other are the letter fallback: codex in its agent colour, Other "
                    "for any agent the system does not know yet, on a neutral tile (text property Initial).")
    combine(list(LIB["Avatar"].values()), "Avatar", body, cols=7, gap=16)
    body = section(s, "Liveness · State", d="v", note="Overlaid on the agent avatar's bottom-right corner.")
    LIB["Liveness"] = {st: liveness(st) for st in ("Working", "Idle", "Blocked", "Gone")}
    combine(list(LIB["Liveness"].values()), "Liveness", body, cols=4, gap=16)
    body = section(s, "Assignee · Kind × Density", d="v",
                    note="Compact on cards and table rows. Full in the item side panel and assignment history. Agent "
                         "kinds take instance swaps: Avatar (any agent Avatar of the same size) and, in Full, "
                         "Liveness.")
    LIB["Assignee"] = {(k, dn): assignee(k, dn) for dn in ("Compact", "Full") for k in ("Agent", "Human", "Unassigned")}
    combine(list(LIB["Assignee"].values()), "Assignee", body, cols=3, gap=24)
    notes("Assignee and avatars", [
        ("Rules", ["When the avatar shows an agent's logo, the label is the model only (opus-5.5): the logo already "
                   "names the agent. A letter avatar keeps <agent> · <model> (codex · gpt-5.5). Prose, such as a "
                   "banner sentence, always names the agent.",
                   "The handle shows only in Full density, in mono.",
                   "The human appears as You on every board. Both GitHub logins map to You on the one merged board.",
                   "Unassigned in Full density names what the next start will use.",
                   "An item may be assigned to you; then no liveness dot shows.",
                   "Liveness: Working (heartbeat < 5 min), Idle, Blocked, Gone (terminal missing)."]),
        ("Who may change it", ["The foreman sets the agent assignee when it starts the item.",
                               "You may assign yourself in Draft or Planned. Dropping an assignee moves the item "
                               "back to Planned."]),
    ])


# ---------------------------------------------------------------- cards and columns
FLAG_ROW = {"One-Off": ("Blocked", "1d"), "Spec": ("Waiting on you", "3h")}


def card(typ, state, size):
    w = 256 if size == "Desktop" else 361
    fill, stroke, shadow, rot = "surface", "border", None, None
    if state == "Hover":
        stroke, shadow = "control", "shadow-1"
    if state == "Selected":
        fill, stroke = "accent-25", "accent-solid"
    if state == "Dragging":
        stroke, shadow, rot = "control", "shadow-3", -2
    if state == "Read-only":
        fill = "surface-inset"
    name = f"Type={typ}, State={state}" + (f", Size={size}" if size == "Desktop" else "")
    f = F(None, name.replace(", Size=Desktop", ""), d="v", gap=8, pad=12 if size == "Desktop" else 14, w=w,
          fill=fill, stroke=stroke, r=8, shadow=shadow, rotation=rot, opacity=0.55 if state == "Offline" else None)
    top = F(f, "Top", d="h", gap=6, sh="fill", cross="center")
    idt = T(top, "it_3f9a01c2d4" if typ == "Spec" else "it_8b21e0f7a3", "mono-12", "ink-2")
    sp = F(top, "Spacer", d="h", sh="fill", h=1)
    if state == "Read-only":
        I(ICON["seal"], top)
    I(LIB["Type badge"][typ], top)
    title = T(f, "Watch command with cursor replay" if typ == "Spec" else "Copy install.sh with the per-marketplace "
              "ledger", "label-13-strong" if size == "Desktop" else "touch-15-strong", "ink", fill=True, maxl=2)
    flags = F(f, "Flags", d="h", gap=4, cgap=4, wrap=True, sh="fill")
    k, age = FLAG_ROW[typ]
    I(LIB["Flag chip"][k], flags, {"Age": age})
    foot = F(f, "Footer", d="h", gap=8, sh="fill", cross="center")
    asg = F(foot, "Assignee", d="h", sh="fill", cross="center")
    I(LIB["Assignee"][("Agent", "Compact")], asg)
    if typ == "Spec":
        docs = F(foot, "Docs", d="h", gap=3)
        for letter, st in zip("RDT", ("Approved", "Pending review", "Draft")):
            I(LIB["Doc pip"][st], docs, {"Letter": letter})
    c = comp(f)
    tprop(c, "Id", idt)
    tprop(c, "Title", title)
    slot(flags, "Flags")
    slot(asg, "Assignee")
    if typ == "Spec":
        slot(docs, "Docs")
    bprop(c, "Show flags", flags, True)
    return c


def column_header(st):
    k = SKEY[st]
    f = F(None, f"Status={st}", d="h", gap=6, pad=[4, 4, 4, 4], w=256, cross="center")
    swatch(f, f"status/{k}-ink", 8)
    T(f, st, "eyebrow-10", "ink")
    n = T(f, "5", "mono-12", "ink-2")
    F(f, "Spacer", d="h", sh="fill", h=1)
    I(LIB["Icon button"][("Ghost", "Default", "Sm")], f)
    c = comp(f)
    tprop(c, "Count", n)
    return c


def column(state):
    fill, stroke, dash = {"Default": ("sunken", None, None), "Drop allowed": ("accent-50", "accent-solid", [4, 3]),
                          "Drop rejected": ("negative-50", "negative-600", [4, 3])}[state]
    f = F(None, f"State={state}", d="v", gap=8, pad=8, w=272, fill=fill, stroke=stroke, dash=dash, r=8)
    hd = F(f, "Header", d="h", sh="fill")
    I(LIB["Column header"]["In Progress"], hd, fillw=True)
    txt = None
    if state == "Drop rejected":
        msg = F(f, "Rule", d="h", gap=6, pad=[8, 10, 8, 10], sh="fill", fill="surface", stroke="negative-600", r=6)
        txt = T(msg, "Needs an assignee. Start the item from Planned, or assign it first.", "caption-12",
                "negative-600", fill=True)
    if state == "Drop allowed":
        msg = F(f, "Hint", d="h", pad=[8, 10, 8, 10], sh="fill", r=6, stroke="accent-solid", dash=[4, 3])
        txt = T(msg, "Drop to move back to In Progress", "caption-12", "accent-ink", fill=True)
    cards = F(f, "Cards", d="v", gap=8, sh="fill")
    I(LIB["Item card"][("One-Off", "Default", "Desktop")], cards)
    I(LIB["Item card"][("Spec", "Default", "Desktop")], cards)
    c = comp(f)
    slot(hd, "Header")
    slot(cards, "Cards")
    if txt:
        tprop(c, "Message", txt)
    return c


RAIL = [("Draft", "3"), ("Planned", "4"), ("Specifying", "2"), ("In Progress", "3"), ("Code Review", "2"),
        ("QA", "2"), ("PR", "3"), ("Done", "18"), ("Abandoned", "1")]


def board_rail(pos):
    """Every status with its count; the window marks the columns in view. Click a status to scroll to it."""
    f = F(None, f"Position={pos}", d="h", gap=12, pad=[0, 24, 0, 24], w=1440, h=36, fill="canvas", cross="center")
    T(f, "Columns", "eyebrow-10", "ink-2")
    rail = F(f, "Rail", d="h", gap=2, pad=2, fill="sunken", r=8, cross="center")
    view = range(0, 5) if pos == "Start" else range(4, 9)
    counts = {}
    for i, (st, n) in enumerate(RAIL):
        on = i in view
        seg = F(rail, st, d="h", gap=5, pad=[0, 8, 0, 8], h=24, r=6, cross="center",
                fill="surface" if on else None, stroke="border" if on else None)
        swatch(seg, f"status/{SKEY[st]}-ink", 6)
        T(seg, st, "caption-12", "ink" if on else "ink-2")
        counts[st] = T(seg, n, "mono-12", "ink-2")
    F(f, "Spacer", d="h", sh="fill", h=1)
    T(f, "Shift + scroll moves sideways", "caption-12", "ink-2")
    nav = F(f, "Arrows", d="h", gap=4, cross="center")
    I(LIB["Icon button"][("Secondary", "Disabled" if pos == "Start" else "Default", "Sm")], nav,
      {"Icon": ICON["chevron-left"]})
    I(LIB["Icon button"][("Secondary", "Disabled" if pos == "End" else "Default", "Sm")], nav,
      {"Icon": ICON["chevron-right"]})
    c = comp(f)
    for st, t in counts.items():
        tprop(c, st, t)
    return c


def switcher(st):
    k = SKEY[st]
    f = F(None, f"Status={st}", d="h", gap=8, pad=[6, 8, 6, 8], w=361, fill="surface", stroke="border", r=8,
          cross="center")
    for_btn = F(f, "Previous", d="h", w=44, h=44, r=6, main="center", cross="center")
    I(ICON["chevron-left"], for_btn)
    mid = F(f, "Current", d="h", gap=8, sh="fill", main="center", cross="center")
    swatch(mid, f"status/{k}-ink", 8)
    T(mid, st, "touch-15-strong", "ink")
    n = T(mid, "5", "mono-12", "ink-2")
    I(ICON["chevron-down"], mid)
    nx = F(f, "Next", d="h", w=44, h=44, r=6, main="center", cross="center")
    I(ICON["chevron-right"], nx)
    c = comp(f)
    tprop(c, "Count", n)
    return c


def cards():
    pg = page("04.1 Item card")
    s = sheet(pg, "04.1", "Item card", w=1800, desc="The board's unit. Id, type, title, flags with age, assignee with agent and "
              "model, and for Spec items the R D T doc pips. Desktop 256 wide; Mobile full width.")
    body = section(s, "Item card · Type × State × Size", d="v",
                    note="Text properties Id and Title. Slots Flags, Assignee and Docs take chip, assignee and pip "
                         "instances. Boolean Show flags hides the flag row when an item has none. Columns: Default, "
                         "Hover, Selected, Dragging, Read-only (Done), Offline.")
    LIB["Item card"] = {}
    for typ in ("One-Off", "Spec"):
        for st in ("Default", "Hover", "Selected", "Dragging", "Read-only", "Offline"):
            LIB["Item card"][(typ, st, "Desktop")] = card(typ, st, "Desktop")
    combine(list(LIB["Item card"].values()), "Item card", body, cols=6, gap=24)
    body = section(s, "Item card · Mobile · Type × State", d="v", note="Full width (361 inside 16 px gutters), "
                   "touch-15 title, 14 px padding. Columns: Default, Selected, Read-only, Offline.")
    mob = {}
    for typ in ("One-Off", "Spec"):
        for st in ("Default", "Selected", "Read-only", "Offline"):
            mob[(typ, st)] = card(typ, st, "Mobile")
            LIB["Item card"][(typ, st, "Mobile")] = mob[(typ, st)]
    combine(list(mob.values()), "Item card · Mobile", body, cols=4, gap=24)
    body = section(s, "Skeleton card", d="h")
    sk = F(None, "Skeleton card", d="v", gap=10, pad=12, w=256, fill="surface", stroke="border", r=8)
    for wdt in (96, 220, 160):
        R(sk, wdt, 10, fill="sunken", r=3, name="Bar")
    row = F(sk, "Row", d="h", gap=6, cross="center")
    R(row, 20, 20, fill="sunken", r=5, name="Avatar")
    R(row, 110, 10, fill="sunken", r=3, name="Bar")
    LIB["Skeleton card"] = comp(sk)
    cmd("node.reparent", {"ids": [sk], "parent": body})
    notes("Item card", [
        ("Content", ["Id in mono, top left; type badge top right. Title wraps to two lines, then truncates.",
                     "Flags under the title, at most three plus +n. Assignee compact bottom left. Spec: R D T pips "
                     "bottom right.",
                     "No status chip on the board card: the column says the status. Lists and search results add one."]),
        ("States", ["Hover lifts with shadow-1. Selected: accent-25 wash and accent stroke (keyboard focus too).",
                    "Dragging: shadow-3 and a 2° tilt; the source slot shows a dashed placeholder.",
                    "Read-only: Done items, with the seal icon. Offline: the daemon is unreachable; cards dim and "
                    "cannot be dragged."]),
        ("Who may drag what", [
            "You may drag Draft ⇄ Planned, and any active item back to Planned (drops the assignment, confirms) "
            "or to Draft (reopens scope, confirms).",
            "Forward work moves (to Specifying, In Progress, Code Review, QA, PR, Done) are made by agents through "
            "the daemon. Dropping there is rejected with the rule's message.",
            "Done and Abandoned cards cannot be dragged. Abandon happens through a dialog with a reason."]),
        ("Mobile", ["Cards are full width with touch-15 titles. No drag: a long press opens Move to…, a sheet that "
                    "lists only the allowed targets and greys the rest with their rule."]),
    ])

    pg = page("04.2 Board column")
    s = sheet(pg, "04.2", "Board column", w=1640, desc="Column header, column with drop feedback, and the mobile status switcher "
              "that replaces side-by-side columns under 640 px.")
    body = section(s, "Column header · Status (text property Count)", d="v")
    LIB["Column header"] = {st: column_header(st) for st in STATUS}
    combine(list(LIB["Column header"].values()), "Column header", body, cols=3, gap=12)
    body = section(s, "Column · State", d="v", note="Slots Header and Cards. Drop feedback appears only while a "
                    "card is dragged: every allowed column turns accent, the hovered rejected column shows its rule.")
    LIB["Column"] = {st: column(st) for st in ("Default", "Drop allowed", "Drop rejected")}
    combine(list(LIB["Column"].values()), "Column", body, cols=3, gap=24)
    body = section(s, "Board rail (desktop) · Position", d="v", note="Sits under the filter bar. All nine statuses "
                    "with their counts (one text property per status); the raised segments are the columns in view. "
                    "Clicking a status scrolls the board to it; the arrows page by one column.")
    LIB["Board rail"] = {p: board_rail(p) for p in ("Start", "End")}
    combine(list(LIB["Board rail"].values()), "Board rail", body, cols=1, gap=16)
    body = section(s, "Status switcher (mobile) · Status", d="v", note="Previous and next step through statuses in "
                    "lifecycle order; tapping the centre opens a sheet listing all nine with counts.")
    LIB["Status switcher"] = {st: switcher(st) for st in STATUS}
    combine(list(LIB["Status switcher"].values()), "Status switcher", body, cols=3, gap=16)
    notes("Board column", [
        ("Rules", ["All nine columns sit side by side in lifecycle order and the board scrolls sideways. At 1440 "
                   "about five fit; the Board rail above them names all nine with counts and marks the ones in view, "
                   "so Done and Abandoned are always one click away.",
                   "Column text property Message carries the drop hint (Drop allowed) or the daemon's rule (Drop "
                   "rejected).",
                   "Count is the number of items after filters. The + in a header creates an item there; it exists "
                   "only on Draft and Planned.",
                   "Columns scroll independently. Order inside a column: Waiting on you first, then by age.",
                   "Drop rejected shows the daemon's error text for that rule, then the card returns home."]),
    ])


# ---------------------------------------------------------------- navigation, tabs, filter bar
NAV = [("Board", "board"), ("Needs you", "inbox"), ("Project", "folder"), ("System", "pulse")]


def alert_badge(parent, count="7"):
    """The Needs you count, drawn like Count badge · Alert so the bars can expose it as a text property."""
    b = F(parent, "Count badge", d="h", pad=[1, 6, 1, 6], r=999, fill="flag/waiting-ink", cross="center", main="center")
    return b, T(b, count, "micro-11", "on-solid")


def nav_cell(parent, item, state, icon):
    fill = {"Hover": "fill-hover", "Active": "accent-50"}.get(state)
    ink = "accent-ink" if state == "Active" else "ink-2"
    f = F(parent, f"Item={item}, State={state}" if parent is None else item, d="h", gap=6, pad=[0, 10, 0, 10], h=32,
          fill=fill, r=6, cross="center")
    box = F(f, "Icon", w=16, h=16)
    V(box, ICONS[icon][0], ink)
    T(f, item, "label-13-strong", "accent-ink" if state == "Active" else "ink")
    badge = alert_badge(f) if item == "Needs you" else (None, None)
    return f, badge


def nav_item(item, state, icon):
    f, (b, t) = nav_cell(None, item, state, icon)
    c = comp(f)
    if b:
        tprop(c, "Count", t)
        bprop(c, "Show count", b, True)
    return c


def tab_item(state, size):
    ink = {"Active": "ink", "Disabled": "ink-disabled"}.get(state, "ink-2")
    f = F(None, f"State={state}, Size={size}", d="v", gap=0, h=40 if size == "Md" else 44, cross="center",
          main="spaceBetween")
    row = F(f, "Label", d="h", gap=6, pad=[10, 4, 0, 4], cross="center",
            fill="fill-hover" if state == "Hover" else None, r=6)
    t = T(row, "Threads", "label-13-strong" if size == "Md" else "touch-15-strong", ink)
    n = T(row, "3", "mono-12", "ink-2" if state != "Disabled" else "ink-disabled")
    R(f, 10, 2, fill="accent-solid" if state == "Active" else None, name="Indicator", sh="fill")
    c = comp(f)
    tprop(c, "Label", t)
    tprop(c, "Count", n)
    bprop(c, "Show count", n, True)
    return c


PIP = {"Missing": (None, "control", "ink-3", [2, 2]), "Draft": ("sunken", "control", "ink-2", None),
       "Pending review": ("caution-50", "caution-600", "caution-600", None),
       "Approved": ("positive-600", None, "on-solid", None),
       "Changes requested": ("negative-50", "negative-600", "negative-600", None)}


def doc_tab(state, doc_state, size):
    """A tab with the doc's pip: Requirements, Design or Tasks over a rendered Spec doc."""
    ink = "ink" if state == "Active" else "ink-2"
    f = F(None, f"State={state}, Doc state={doc_state}, Size={size}", d="v", gap=0, h=40 if size == "Md" else 44,
          cross="center", main="spaceBetween")
    row = F(f, "Label", d="h", gap=6, pad=[10, 4, 0, 4], cross="center")
    fill, stroke, pink, dash = PIP[doc_state]
    p = F(row, "Pip", d="h", w=18, h=18, r=3, fill=fill, stroke=stroke, dash=dash, main="center", cross="center")
    lt = T(p, "D", "micro-11", pink, align="center")
    t = T(row, "Design", "label-13-strong" if size == "Md" else "touch-15-strong", ink)
    R(f, 10, 2, fill="accent-solid" if state == "Active" else None, name="Indicator", sh="fill")
    c = comp(f)
    tprop(c, "Label", t)
    tprop(c, "Letter", lt)
    return c


def filter_chip(kind, state):
    fill = {"Hover": "fill-hover", "Applied": "accent-50", "Open": "surface"}.get(state, "surface")
    stroke = {"Applied": None, "Open": "accent-solid"}.get(state, "control")
    f = F(None, f"Kind={kind}, State={state}", d="h", gap=4, pad=[0, 8, 0, 10], h=28, fill=fill, stroke=stroke,
          r=999, cross="center", ring=state == "Open")
    applied = state == "Applied"
    if kind == "Menu":
        lab = T(f, "Project", "label-13-strong" if applied else "label-13", "accent-ink" if applied else "ink-2")
        val = T(f, "pernix-marketplace +1" if applied else "All", "label-13-strong" if applied else "label-13",
                "accent-ink" if applied else "ink")
        I(ICON["close"] if applied else ICON["chevron-down"], f)
    else:
        if applied:
            box = F(f, "Check", w=16, h=16)
            V(box, ICONS["check"][0], "accent-ink")
        lab = T(f, "Mine", "label-13-strong" if applied else "label-13", "accent-ink" if applied else "ink")
        val = None
        setp(f, padding=[0, 10, 0, 10])
    c = comp(f)
    tprop(c, "Label", lab)
    if val:
        tprop(c, "Value", val)
    return c


def connection(state):
    tok = {"Connected": "positive-600", "Reconnecting": "caution-600", "Offline": "negative-600"}[state]
    f = F(None, f"State={state}", d="h", gap=6, pad=[3, 8, 3, 8], r=999,
          fill="negative-50" if state == "Offline" else None, cross="center")
    dot(f, tok, 7)
    T(f, {"Connected": "pernixd", "Reconnecting": "Reconnecting…", "Offline": "pernixd offline"}[state],
      "caption-12", "negative-600" if state == "Offline" else "ink-2")
    return comp(f)


def logo(parent, compact=False):
    f = F(parent, "Logo", d="h", gap=8, cross="center")
    mark = F(f, "Mark", d="h", w=24, h=24, r=6, fill="accent-solid", main="center", cross="center")
    V(mark, "M8 17 L8 7 L13 7 A3 3 0 0 1 13 13 L8 13", "on-solid", sw=2)
    T(f, "Pernix", "heading-14", "ink")
    if not compact:
        T(f, "Mission Control", "caption-12", "ink-2")
    return f


def navigation():
    pg = page("05.1 Navigation")
    s = sheet(pg, "05.1", "Navigation", w=1640, desc="Desktop top bar with nav items and daemon connection; mobile header and "
              "bottom tab bar; breadcrumb. Four destinations: Board, Needs you, Project, System.")
    body = section(s, "Nav item · Item × State", d="v")
    LIB["Nav item"] = {(it, st): nav_item(it, st, ic) for it, ic in NAV for st in ("Default", "Hover", "Active")}
    combine(list(LIB["Nav item"].values()), "Nav item", body, cols=3, gap=12)
    body = section(s, "Connection · State", d="v")
    LIB["Connection"] = {st: connection(st) for st in ("Connected", "Reconnecting", "Offline")}
    combine(list(LIB["Connection"].values()), "Connection", body, cols=3, gap=12)
    body = section(s, "Top bar (desktop) · Active × State", d="v",
                    note="52 high, full width (set the instance to fill), surface with a bottom border. Active marks "
                         "the destination of the page. State follows the daemon connection; No session is the "
                         "first-open state before the browser holds a session (logo only). Text property Needs you "
                         "sets the badge; Show count hides it when nothing waits. New item is Secondary so the page "
                         "keeps the one Primary.")
    tb = {}
    for st in ("Connected", "Reconnecting", "Offline"):
        for active, _ in NAV:
            f = F(None, f"Active={active}, State={st}", d="h", gap=24, pad=[0, 24, 0, 24], w=1440, h=52,
                  fill="surface", stroke="border", sides=[0, 0, 1, 0], cross="center")
            logo(f)
            nav = F(f, "Nav", d="h", gap=4, cross="center")
            for it, ic in NAV:
                _, badge = nav_cell(nav, it, "Active" if it == active else "Default", ic)
                if badge[0]:
                    bdg, cnt = badge
            F(f, "Spacer", d="h", sh="fill", h=1)
            I(LIB["Connection"][st], f)
            I(LIB["Button"][("Secondary", "Default" if st == "Connected" else "Disabled", "Md")], f,
              {"Label": "New item"})
            I(LIB["Avatar"][("Human", "Md")], f)
            c = comp(f)
            tprop(c, "Needs you", cnt)
            bprop(c, "Show count", bdg, True)
            tb[(active, st)] = c
    f = F(None, "Active=None, State=No session", d="h", gap=24, pad=[0, 24, 0, 24], w=1440, h=52, fill="surface",
          stroke="border", sides=[0, 0, 1, 0], cross="center")
    logo(f)
    tb[("None", "No session")] = comp(f)
    LIB["Top bar"] = tb
    combine(list(tb.values()), "Top bar", body, cols=1, gap=16)
    body = section(s, "Status bar (mobile)", d="v", note="Stands for the phone's own status bar in mobile frames: "
                    "47 high, surface, above the mobile header. Not part of the app.")
    f = F(None, "Status bar", d="h", pad=[0, 24, 0, 32], w=393, h=47, fill="surface", cross="center",
          main="spaceBetween")
    T(f, "9:41", "touch-15-strong", "ink")
    g = F(f, "Glyphs", d="h", gap=6, cross="center")
    for wdt, hgt in ((17, 11), (15, 11)):
        R(g, wdt, hgt, fill="ink", r=2, name="Glyph")
    bat = F(g, "Battery", d="h", w=25, h=12, pad=2, r=3, stroke="ink-2", cross="center")
    R(bat, 18, 8, fill="ink", r=1, name="Level")
    LIB["Status bar"] = comp(f)
    cmd("node.reparent", {"ids": [f], "parent": body})
    body = section(s, "Mobile header · Kind × State", d="v",
                    note="393 wide (iPhone 16), 52 high, under the status bar. Root on the four destinations with "
                         "the connection state (No session: logo only). Detail on an item: back, the item id (text "
                         "property Title) and More. Form on create and edit: back and a sans title.")
    mh = {}
    for kind, st in (("Root", "Connected"), ("Root", "Reconnecting"), ("Root", "Offline"), ("Root", "No session"),
                     ("Detail", "Connected"), ("Form", "Connected")):
        f = F(None, f"Kind={kind}, State={st}", d="h", gap=8, pad=[0, 8, 0, 16] if kind == "Root" else [0, 8, 0, 4],
              w=393, h=52, fill="surface", stroke="border", sides=[0, 0, 1, 0], cross="center")
        t = None
        if kind == "Root":
            logo(f, compact=True)
            F(f, "Spacer", d="h", sh="fill", h=1)
            if st != "No session":
                I(LIB["Connection"][st], f)
                nb = F(f, "New", d="h", w=44, h=44, r=6, main="center", cross="center")
                g = I(ICON["plus"], nb)
                if st != "Connected":
                    setp(g, opacity=0.45)
        else:
            bb = F(f, "Back", d="h", w=44, h=44, r=6, main="center", cross="center")
            I(ICON["chevron-left"], bb)
            if kind == "Detail":
                t = T(f, "it_3f9a01c2d4", "mono-12", "ink", fill=True)
                I(LIB["Icon button"][("Ghost", "Default", "Touch")], f)
            else:
                t = T(f, "New item", "touch-15-strong", "ink", fill=True)
                F(f, "End", w=44, h=44)
        c = comp(f)
        if t:
            tprop(c, "Title", t)
        mh[(kind, st)] = c
    LIB["Mobile header"] = mh
    combine(list(mh.values()), "Mobile header", body, cols=2, gap=16)
    body = section(s, "Mobile tab bar · Active", d="v", note="56 plus the 34 px home-indicator safe area. Text "
                    "property Needs you and boolean Show count as on the top bar.")
    tbm = {}
    for active, _ in NAV:
        f = F(None, f"Active={active}", d="v", w=393, fill="surface", stroke="border", sides=[1, 0, 0, 0])
        row = F(f, "Tabs", d="h", sh="fill", h=56)
        for it, ic in NAV:
            on = it == active
            cell = F(row, it, d="v", gap=3, sh="fill", sv="fill", main="center", cross="center")
            top = F(cell, "Icon", d="h", gap=2, cross="center")
            box = F(top, "Glyph", w=16, h=16)
            V(box, ICONS[ic][0], "accent-ink" if on else "ink-2")
            if it == "Needs you":
                bdg, cnt = alert_badge(top)
            T(cell, it, "micro-11", "accent-ink" if on else "ink-2")
        F(f, "Safe area", sh="fill", h=34)
        c = comp(f)
        tprop(c, "Needs you", cnt)
        bprop(c, "Show count", bdg, True)
        tbm[active] = c
    LIB["Mobile tab bar"] = tbm
    combine(list(tbm.values()), "Mobile tab bar", body, cols=2, gap=16)
    body = section(s, "Breadcrumb", d="v", note="Text properties Section, Project and Item; Show project hides the "
                    "middle step.")
    f = F(None, "Breadcrumb", d="h", gap=6, cross="center")
    a = T(f, "Board", "label-13", "accent-ink")
    I(ICON["chevron-right"], f)
    mid = F(f, "Project", d="h", gap=6, cross="center")
    b = T(mid, "pernix-marketplace", "label-13", "accent-ink")
    I(ICON["chevron-right"], mid)
    c3 = T(f, "it_3f9a01c2d4", "mono-12", "ink")
    bc = comp(f)
    tprop(bc, "Section", a)
    tprop(bc, "Project", b)
    tprop(bc, "Item", c3)
    bprop(bc, "Show project", mid, True)
    LIB["Breadcrumb"] = bc
    cmd("node.reparent", {"ids": [f], "parent": body})
    notes("Navigation", [
        ("Destinations", ["Board: every item, filtered. Needs you: items waiting on you, oldest first. Project: "
                          "charter, standing rulings, context. System: daemon, Orca connection, repos.",
                          "The Needs you badge counts items with the Waiting on you flag. It is the only alert count."]),
        ("Rules", ["Desktop: top bar only, no side bar; the board needs the width.",
                   "Mobile: status bar, header on top, tab bar at the bottom with the same four destinations.",
                   "Every screen uses these bars unchanged. Item pages and create or edit forms keep Board active "
                   "(they open from the board); Needs you, Project and System mark their own destination.",
                   "New item in the top bar is Secondary so the page's own next action is the one Primary.",
                   "Connection shows pernixd's state. Offline disables every write (New item, drag, actions) and "
                   "the board shows the last data it received.",
                   "No sign-in screen: the daemon hands the browser a session. Later remote phone access adds its "
                   "own entry, not a change to this navigation."]),
    ])

    pg = page("05.2 Tabs and segmented")
    s = sheet(pg, "05.2", "Tabs and segmented", "Tabs switch views of one item; segmented controls switch a mode "
              "inside a form or panel.")
    body = section(s, "Tab · State × Size (text properties Label, Count)", d="v")
    LIB["Tab"] = {(st, z): tab_item(st, z) for z in ("Md", "Touch") for st in ("Default", "Hover", "Active", "Disabled")}
    combine(list(LIB["Tab"].values()), "Tab", body, cols=4, gap=24)
    body = section(s, "Tab bar in use", d="v")
    bar = F(body, "Tab bar", d="h", gap=20, pad=[0, 4, 0, 4], w=720, stroke="border", sides=[0, 0, 1, 0])
    for lab, cnt, st in (("Overview", None, "Active"), ("Docs", "3", "Default"), ("Threads", "4", "Default"),
                         ("History", None, "Default"), ("Assignments", "2", "Default")):
        props = {"Label": lab, "Show count": cnt is not None}
        if cnt:
            props["Count"] = cnt
        I(LIB["Tab"][(st, "Md")], bar, props)
    body = section(s, "Doc tab · State × Doc state × Size (text properties Label, Letter)", d="v",
                    note="The Spec doc switcher: a tab carrying the doc's pip, so the state of Requirements, Design "
                         "and Tasks reads before you open them.")
    LIB["Doc tab"] = {(st, ds, z): doc_tab(st, ds, z) for z in ("Md", "Touch") for st in ("Default", "Active")
                      for ds in PIP}
    combine(list(LIB["Doc tab"].values()), "Doc tab", body, cols=5, gap=20)
    body = section(s, "Segmented control · Options × Selected", d="v")
    seg = {}
    for opts in (("One-Off", "Spec"), ("Write", "Preview")):
        for active in opts:
            f = F(None, f"Options={' | '.join(opts)}, Selected={active}", d="h", gap=2, pad=2, fill="sunken", r=8)
            for o in opts:
                on = o == active
                sg = F(f, o, d="h", pad=[0, 12, 0, 12], h=28, fill="surface" if on else None, r=6, cross="center",
                       stroke="border" if on else None)
                T(sg, o, "label-13-strong" if on else "label-13", "ink" if on else "ink-2")
            seg[(opts, active)] = comp(f)
    LIB["Segmented"] = seg
    combine(list(seg.values()), "Segmented", body, cols=4, gap=24)
    notes("Tabs and segmented", [
        ("Rules", ["Item page tabs: Overview, Docs (Spec only), Threads, Reports, History, Assignments. Count "
                   "shows docs, open threads, reports and attempts.",
                   "Tabs never scroll on desktop. On mobile the same tabs use Size Touch in one row that scrolls "
                   "sideways; the row is cut at the screen edge so the next tab shows it continues.",
                   "Inside Docs, the Doc tab switches Requirements, Design and Tasks and shows each doc's pip.",
                   "Segmented is for 2 options in a form: Write | Preview for markdown. Selected picks the option.",
                   "Item type at create time uses two Radios, because it explains each choice."]),
    ])

    pg = page("05.3 Filter bar")
    s = sheet(pg, "05.3", "Filter bar", w=1640, desc="Board filters: Orca project, then repo, Mine, type, flag and text. Desktop "
              "shows a bar under the top bar; mobile collapses to a search plus a Filters button that opens a sheet.")
    body = section(s, "Filter chip · Kind × State", d="v")
    LIB["Filter chip"] = {(k, st): filter_chip(k, st) for k in ("Menu", "Toggle")
                          for st in ("Default", "Hover", "Open", "Applied")}
    combine(list(LIB["Filter chip"].values()), "Filter chip", body, cols=4, gap=16)
    body = section(s, "Filter bar (desktop) · State", d="v", note="Full width (set the instance to fill). Slot "
                    "Controls takes the Search and the Filter chips, each in its own state (Open while its menu "
                    "shows); text property Count; Applied adds Clear filters.")
    fb = {}
    for st in ("Default", "Applied"):
        ap = st == "Applied"
        f = F(None, f"State={st}", d="h", gap=8, pad=[10, 24, 10, 24], w=1440, fill="canvas", cross="center")
        ctl = F(f, "Controls", d="h", gap=8, cross="center")
        I(LIB["Search"][("Filled" if ap else "Default", "Md")], ctl)
        for lab, val in (("Project", "pernix-marketplace +1"), ("Repo", "All"), ("Type", "All"), ("Flag", "Waiting on you")):
            applied = ap and lab in ("Project", "Flag")
            I(LIB["Filter chip"][("Menu", "Applied" if applied else "Default")], ctl,
              {"Label": lab, "Value": val if applied else "All"})
        I(LIB["Filter chip"][("Toggle", "Applied" if ap else "Default")], ctl, {"Label": "Mine"})
        F(f, "Spacer", d="h", sh="fill", h=1)
        n = T(f, "6 of 38 items" if ap else "38 items", "caption-12", "ink-2")
        c = comp(f)
        if ap:
            cl = I(LIB["Button"][("Ghost", "Default", "Sm")], f, {"Label": "Clear filters"})
        slot(ctl, "Controls")
        tprop(c, "Count", n)
        fb[st] = c
    LIB["Filter bar"] = fb
    combine(list(fb.values()), "Filter bar", body, cols=1, gap=16)
    body = section(s, "Filter row (mobile) · State", d="v", note="Slot Search takes the Touch Search; slot Applied "
                    "takes the applied chips; text property Count is the number on the Filters button.")
    fm = {}
    for st in ("Default", "Applied"):
        ap = st == "Applied"
        f = F(None, f"State={st}", d="v", gap=8, pad=[8, 16, 8, 16], w=393, fill="canvas")
        top = F(f, "Top", d="h", gap=8, sh="fill", cross="center")
        sw = F(top, "Search", d="h", sh="fill")
        srch = I(LIB["Search"][("Default", "Touch")], sw)
        setp(srch, sizingH="fill")
        fbtn = F(top, "Filters", d="h", gap=6, pad=[0, 12, 0, 12], h=44, fill="accent-50" if ap else "surface",
                 stroke=None if ap else "control", r=6, cross="center")
        I(ICON["filter"], fbtn)
        T(fbtn, "Filters", "touch-15-strong", "accent-ink" if ap else "ink")
        n = chips = None
        if ap:
            b = F(fbtn, "Count badge", d="h", pad=[1, 6, 1, 6], r=999, fill="accent-solid", cross="center",
                  main="center")
            n = T(b, "2", "micro-11", "on-solid")
            chips = F(f, "Applied", d="h", gap=6, sh="fill", wrap=True, cgap=6)
            I(LIB["Filter chip"][("Menu", "Applied")], chips, {"Label": "Project", "Value": "pernix-marketplace +1"})
            I(LIB["Filter chip"][("Menu", "Applied")], chips, {"Label": "Flag", "Value": "Waiting on you"})
        c = comp(f)
        slot(sw, "Search")
        if ap:
            tprop(c, "Count", n)
            slot(chips, "Applied")
        fm[st] = c
    LIB["Filter row"] = fm
    combine(list(fm.values()), "Filter row", body, cols=2, gap=16)
    notes("Filter bar", [
        ("Dimensions", ["Project is the Orca project. Repo is the second filter and lists only repos of the chosen "
                        "projects. Both are multi-select; empty means all.",
                        "Mine: items assigned to you, or waiting on you. Type: One-Off, Spec. Flag: any of the six "
                        "flags. Text: id, title, description."]),
        ("Behaviour", ["Filters combine with AND across dimensions and OR inside one dimension.",
                       "Filters are remembered per viewer on this device and restored on the next visit; nothing "
                       "on screen announces that.",
                       "The count shows matches out of all items. Clear filters appears only when one is applied.",
                       "Mobile: the Filters button opens the filter sheet (sheet 07.2); applied filters show as "
                       "chips under the search, each with its own clear."]),
    ])


def build():
    atoms()
    cards()
    navigation()
