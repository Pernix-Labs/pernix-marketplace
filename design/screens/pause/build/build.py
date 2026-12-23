#!/usr/bin/env python3
"""Builds design/screens/pause/pause.figcraft: the design system (copied from design/pernix.figcraft, unchanged) plus
page 11 Pause agents (item it_5e6c8e4d04). Reuses the board kit for the app and board, and the item kit for the item
page and the build driver.
Run: python3 design/screens/pause/build/build.py && design/screens/pause/build/export.sh"""
import os
import sys

sys.dont_write_bytecode = True  # keep design/ free of __pycache__
HERE = os.path.dirname(os.path.abspath(__file__))
SCREENS = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(SCREENS, "item", "build"))
sys.path.insert(0, os.path.join(SCREENS, "board", "build"))
import kit  # noqa: E402
import shell  # noqa: E402
import app  # noqa: E402
from lib import F, inst, slot, setp  # noqa: E402

PAGE = "11 Pause agents"
D, M = 900, 852
P1, P2, P3 = "pernix-marketplace", "claude-marketplace", "forvox-services"
AGE = "12m"
PAUSED_BODY = f"Reason: Orca Restart · paused by you {AGE} ago"


# ---------------------------------------------------------------- the control
def pause_button(fr, mobile):
    """The Pause control sits in the app bar, left of the connection, on every page.
    shortcut: placed over the Top bar and Mobile header, which have no actions slot; add one to the system if built."""
    if mobile:
        b = inst("Button", fr, {"Variant": "Secondary", "Size": "Touch", "Label": "Pause"})
        setp(b, absolute=True, x=180, y=47 + 4)
    else:
        b = inst("Button", fr, {"Variant": "Secondary", "Size": "Md", "Label": "Pause agents"})
        setp(b, absolute=True, x=1048, y=10)
    return b


# ---------------------------------------------------------------- board, normal and paused
def cols(paused):
    """The sample board without its Paused flags; when paused, cards with an agent carry Paused."""
    out = []
    for spec in app.BOARD:
        status, count, cards = spec[:3]
        cards = [dict(c, flags=([("Paused", AGE)] if paused and c["asg"] not in ("un", "you") else [])
                      + [f for f in c["flags"] if f[0] != "Paused"]) for c in cards]
        out.append((status, count, cards))
    return out


def paused_banner(parent, size):
    b = inst("Banner", parent, {"Tone": "Warning", "Size": size,
                                "Title": f"Agents paused in {P1} and {P2}", "Body": PAUSED_BODY}, fillw=True)
    slot(b, "Action", "Button", {"Variant": "Secondary", "Size": "Sm", "Label": "Resume"})
    return b


def d_board(fr, paused=False):
    app.topbar(fr)
    app.filterbar(fr)
    if paused:
        paused_banner(F(fr, "Notice", d="v", pad=[8, 16, 0, 16], sh="fill"), "Desktop")
    app.rail(fr)
    app.board_columns(fr, cols(paused))
    pause_button(fr, False)


def m_board(fr, paused=False):
    app.mobile_top(fr)
    app.filter_row(fr)
    lst = app.mobile_list(fr)
    if paused:
        paused_banner(lst, "Mobile")
    inst("Status switcher", lst, {"Status": "In Progress", "Count": "3"}, fillw=True)
    for d in cols(paused)[3][2]:
        app.mcard(lst, d)
    app.tabbar(fr)
    pause_button(fr, True)


# ---------------------------------------------------------------- the Pause dialog
def multi(parent, size, tokens, state="Filled", helper="Every agent working in these projects gets the message."):
    p = {"State": state, "Size": size, "Label": "Projects", "Helper": helper}
    if not tokens:
        p["Value"] = "Choose projects"
    m = inst("Multi-select", parent, p, fillw=True)
    for i, t in enumerate(tokens):
        slot(m, "Tokens", "Token", {"Removable": "Yes", "Size": size, "Token": t}, replace=i == 0)
    return m


def project_menu(parent, size):
    m = inst("Menu", parent, {"Show search": False, "Show footer": False}, fillw=True)
    rows = [(P1, "4 agents working", "Selected"), (P2, "2 agents working", "Selected"),
            (P3, "No agents working", "Default")]
    for i, (lab, meta, st) in enumerate(rows):
        slot(m, "Items", "Menu item", {"Kind": "Multi", "State": st, "Size": size, "Label": lab, "Meta": meta},
             replace=i == 0, fillw=True)
    return m


def pause_body(touch, reason=None, tokens=(P1, P2), menu=False):
    size = "Touch" if touch else "Md"

    def fn(b):
        if tokens:
            multi(b, size, tokens, "Open" if menu else "Filled")
        else:
            multi(b, size, (), "Default", "Choose at least one project.")
        if menu:
            project_menu(b, size)
        inst("Input", b, {"State": "Filled" if reason else "Default", "Size": size, "Label": "Reason (optional)",
                          "Value": reason or "Why are you pausing?",
                          "Helper": "Shared with the agents in the pause message."}, fillw=True)
        g = inst("Field group", b, {"Direction": "Row", "Group": "Suggestions", "Show helper": False}, fillw=True)
        for i, lab in enumerate(("Orca Restart", "Machine Restart")):
            slot(g, "Options", "Filter chip", {"Kind": "Toggle", "State": "Applied" if lab == reason else "Default",
                                                "Label": lab}, replace=i == 0)
    return fn


PAUSE_SUM = "Agents in the chosen projects get a message to pause. Their work and branches stay."
DIALOGS = [  # label, body, primary label, primary state
    ("Pause dialog", pause_body, "Pause 2 projects", "Default"),
    ("Pause dialog · suggestion chosen", lambda t: pause_body(t, "Orca Restart"), "Pause 2 projects", "Default"),
    ("Pause dialog · projects open", lambda t: pause_body(t, menu=True), "Pause 2 projects", "Default"),
    ("Pause dialog · no project", lambda t: pause_body(t, tokens=()), "Pause agents", "Disabled"),
]


# ---------------------------------------------------------------- resume
def resume_body(touch):
    size = "Touch" if touch else "Md"

    def fn(b):
        m = inst("Menu", b, {"Show search": False, "Show footer": False}, fillw=True)
        for i, lab in enumerate((P1, P2)):
            slot(m, "Items", "Menu item", {"Kind": "Multi", "State": "Selected", "Size": size, "Label": lab,
                                           "Meta": f"Orca Restart · {AGE}"}, replace=i == 0, fillw=True)
        inst("Paragraph", b, {"Style": "Body" if touch else "Label",
                              "Text": "Their agents get a message to carry on where they stopped."}, fillw=True)
    return fn


# ---------------------------------------------------------------- overlays on kit screens
def d_dialog(fr, title, summary, body, buttons, size="Md"):
    kit.overlay(fr, 1440, D)
    d = app.dialog(fr, size, title, summary, body, buttons)
    setp(d, absolute=True, x=(1440 - (560 if size == "Md" else 400)) // 2, y=120)


def m_sheet(fr, title, summary, body, buttons):
    kit.overlay(fr, 393, M)
    s = app.sheet(fr, title, body, list(reversed(buttons)), sub=summary)
    setp(s, absolute=True, x=0, y=300)
    kit.BOTTOM.append((s, M))


def toast(fr, x, y, msg):
    t = inst("Toast", fr, {"Tone": "Success", "Message": msg, "Show action": False})
    setp(t, absolute=True, x=x, y=y)


# ---------------------------------------------------------------- the page
def notes():
    kit.notes(PAGE, [
        ("Placement", [
            "Pause agents sits in the top bar on every page, left of the connection. On a phone it is Pause in the "
            "header of the four main tabs, left of the connection and New item.",
            "It opens the Pause dialog (a bottom sheet on a phone). Pausing never needs the board to be open.",
        ]),
        ("Pause dialog", [
            "Projects: a Multi-select. It opens with every project that has a working agent chosen. Each project "
            "shows how many agents work in it.",
            "Reason is optional and goes into the message the agents get. Orca Restart and Machine Restart fill "
            "it with one click; you can still edit the text.",
            "The button names the count: Pause 2 projects. With no project chosen it is disabled.",
            "Pause is not destructive, so it is Primary, not Danger.",
        ]),
        ("Paused state", [
            "A Warning banner under the filter bar names the paused projects, the reason and who paused them when. "
            "With no reason it reads: No reason given.",
            "Cards whose agent is paused carry the Paused flag with its age. The item page shows the same flag and "
            "a banner for its project.",
        ]),
        ("Resume", [
            "Resume on the banner opens Resume agents with every paused project chosen. Untick one to keep it "
            "paused.",
            "A toast confirms. The banner and the Paused flags go away for the resumed projects.",
            "Opening Pause agents again lists paused projects too, so you can pause more without resuming.",
        ]),
    ])


def build_page():
    pg = kit.page(PAGE)
    notes()
    r = 0

    def row(label, dfn, mfn, dark=False):
        nonlocal r
        fd = kit.screen(pg, f"11 Pause agents · Desktop · {label}", "Desktop", r, dark, D)
        dfn(fd)
        fm = kit.screen(pg, f"11 Pause agents · Mobile · {label}", "Mobile", r, dark, M)
        mfn(fm)
        r += 1

    row("Board, Pause control", d_board, m_board)
    for label, body, primary, st in DIALOGS:
        buttons = [("Secondary", "Cancel", "Default"), ("Primary", primary, st)]
        row(label,
            lambda f, b=body, bt=buttons: (d_board(f), d_dialog(f, "Pause agents", PAUSE_SUM, b(False), bt)),
            lambda f, b=body, bt=buttons: (m_board(f), m_sheet(f, "Pause agents", PAUSE_SUM, b(True), bt)),
            dark=label == "Pause dialog · suggestion chosen")
    row("Paused", lambda f: d_board(f, True), lambda f: m_board(f, True), dark=True)
    it = shell.item(shell.WATCH, status="In Progress", pips=["Approved"] * 3, flags=[("Paused", AGE)],
                    actions=[("Secondary", "Move to…")],
                    banner=("Warning", f"Agents paused in {P1}",
                            PAUSED_BODY + ". The agent on this item waits until you resume.", "Resume"))
    f, m, _ = shell.desktop(pg, "11 Pause agents · Desktop · Item, paused", r, it, fixed=D)
    shell.description(m, it)
    pause_button(f, False)
    f, m = shell.mobile(pg, "11 Pause agents · Mobile · Item, paused", r, it, fixed=M)
    shell.description(m, it)
    r += 1
    rbt = [("Secondary", "Cancel", "Default"), ("Primary", "Resume 2 projects", "Default")]
    row("Resume dialog",
        lambda f: (d_board(f, True), d_dialog(f, "Resume agents", "Choose the projects to resume.",
                                              resume_body(False), rbt, "Sm")),
        lambda f: (m_board(f, True), m_sheet(f, "Resume agents", "Choose the projects to resume.",
                                             resume_body(True), rbt)))
    row("Resumed",
        lambda f: (d_board(f), toast(f, 24, D - 80, f"Agents resumed in {P1} and {P2}.")),
        lambda f: (m_board(f), toast(f, 16, M - 160, "Agents resumed in 2 projects.")))


if __name__ == "__main__":
    kit.load_components()
    build_page()
    kit.build(os.path.join(SCREENS, "pause", "pause.figcraft"))
