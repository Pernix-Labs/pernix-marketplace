"""Helpers for the board screens. Reuses design/build/core.py (nodes bound to Pernix variables and styles) and
instances the design system's components, which the screen file carries as a copy of design/pernix.figcraft."""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "design", "build"))

import core  # noqa: E402
from core import F, T, R, V, dot, setp, cmd, comp, BIND, STY  # noqa: E402,F401
from sheets_a import ICONS, PAPER, PAPER_LINE, PAPER_INK, PAPER_INK2  # noqa: E402,F401

# Light component sets of design/pernix.figcraft (ids are stable while that file is unchanged; build.py checks them).
SET = {
    "Button": 1058, "Icon button": 1135, "Input": 1233, "Textarea": 1311, "Search": 1351, "Select": 1474,
    "Multi-select": 1558, "Menu item": 1636, "Checkbox": 1766, "Radio": 1791, "Toggle": 1819, "Toggle row": 1842,
    "Status chip": 1892, "Flag chip": 1921, "Doc pip": 1936, "Type badge": 1983, "Count badge": 1993,
    "Avatar": 2054, "Liveness": 2067, "Assignee": 2105, "Item card": 2392, "Item card · Mobile": 2573,
    "Skeleton card": 2577, "Column header": 2686, "Column": 2857, "Status switcher": 2979, "Nav item": 3052,
    "Connection": 3065, "Top bar": 3136, "Mobile header": 3161, "Mobile tab bar": 3216, "Breadcrumb": 3220,
    "Tab": 3290, "Segmented": 3340, "Filter chip": 3389, "Table header": 3523, "Table row": 3589, "List row": 3741,
    "Item cite": 3985, "Dialog": 4233, "Toast": 4604, "Banner": 4668, "Empty state": 4751, "Error page": 4861,
}
ICON = {n: 777 + 4 * i for i, n in enumerate(
    ["chevron-down", "chevron-up", "chevron-right", "chevron-left", "check", "close", "plus", "search", "filter",
     "lock", "more", "drag", "link", "attach", "refresh", "alert", "info", "reply", "external", "copy", "board",
     "inbox", "folder", "pulse", "menu", "thread", "history", "seal", "arrow-right", "play"])}

CUR = [None]     # current page
PG = {}          # special pages: tmp, parts
DARK = []        # (page, light frame ref, dark name, x, y)
PART_X = [0]


def page(name):
    p = cmd("page.add", {"name": name})
    goto(p)
    return p


def goto(p):
    CUR[0] = p
    cmd("page.select", {"id": p})


def inst(name, parent=None, props=None, fillw=False, nm=None):
    p = {"component": SET[name]}
    if parent is not None:
        p["parent"] = parent
    r = cmd("instance.create", p)
    if props:
        cmd("instance.setProperties", {"ids": [r], "properties": props})
    if fillw:
        setp(r, sizingH="fill")
    if nm:
        setp(r, name=nm)
    return r


def icon(name, parent):
    return cmd("instance.create", {"component": ICON[name], "parent": parent})


def glyph(parent, name, tok):
    box = F(parent, "Icon", w=16, h=16)
    V(box, ICONS[name][0], tok, filled=ICONS[name][1])
    return box


def slotins(i, slot, component, props=None, replace=False, fillw=False):
    comp_id = SET.get(component, component) if isinstance(component, str) else component
    r = cmd("instance.slotInsert", {"id": i, "slot": slot, "component": comp_id, "replace": replace})
    if props:
        cmd("instance.setProperties", {"ids": [r], "properties": props})
    if fillw:
        setp(r, sizingH="fill")
    return r


# ---- edits a component does not expose as properties: done on an otherwise empty scratch page, so a page-wide
# find/replace or select-by-name touches only the instance being built.
def on_tmp():
    cmd("page.select", {"id": PG["tmp"]})


def from_tmp(ref, parent, fillw=False):
    cmd("page.select", {"id": CUR[0]})
    cmd("node.reparent", {"ids": [ref], "parent": parent})
    if fillw:
        setp(ref, sizingH="fill")
    return ref


def replace_text(*pairs):
    for a, b in pairs:
        cmd("edit.findReplace", {"find": a, "replace": b})


def nested(layer, props):
    cmd("select.byName", {"query": layer})
    cmd("instance.setProperties", {"properties": props})


def tweak(name, parent, props=None, texts=(), nests=(), fillw=False):
    """An instance with fixed text replaced or nested instances switched."""
    on_tmp()
    r = inst(name, None, props)
    replace_text(*texts)
    for layer, p in nests:
        nested(layer, p)
    return from_tmp(r, parent, fillw)


def part(name, w, fn, gap=12, d="v"):
    """Local slot content: a component on the Parts page that goes into a system component's slot."""
    on_tmp()
    f = F(None, name, d=d, gap=gap, w=w)
    fn(f)
    cmd("object.moveToPage", {"ids": [f], "page": PG["parts"]})
    c = comp(f)
    setp(c, x=PART_X[0], y=0)
    PART_X[0] += w + 80
    cmd("page.select", {"id": CUR[0]})
    return c


# ---- assignees: an Assignee instance with its avatar switched to the agent, wrapped as slot content
AG = {
    "co": ("Agent", "claude", "claude · opus-5.5"),
    "cs": ("Agent", "claude", "claude · sonnet-5.5"),
    "cx": ("Agent", "codex", "codex · gpt-5.5"),
    "oc": ("Agent", "opencode", "opencode · glm-4.6"),
    "ag": ("Agent", "antigravity", "antigravity · gemini-3"),
    "you": ("Human", None, "You"),
    "un": ("Unassigned", None, "Unassigned"),
}
ASG = {}


def build_assignees():
    for k, (kind, agent, label) in AG.items():
        def fn(f, kind=kind, agent=agent, label=label):
            inst("Assignee", f, {"Kind": kind, "Density": "Compact", "Label": label})
            if agent and agent != "claude":
                nested("Avatar", {"Kind": agent, "Initial": {"opencode": "O", "antigravity": "A"}.get(agent, "C")})
        ASG[k] = part(f"Assignee · {label}", 200, fn, d="h")
    ASG["empty"] = part("Empty slot", 1, lambda f: None)


def assignee(parent, key):
    """A compact assignee outside a slot (table rows, sheets)."""
    return cmd("instance.create", {"component": ASG[key], "parent": parent})


# ---- frames
def frame(name, x, y, w, h=None, d="v", **kw):
    f = F(None, name, d=d, w=w, h=h, fill="canvas", clip=True, x=x, y=y, **kw)
    return f


def dark(ref, name, x, y):
    DARK.append((CUR[0], ref, name, x, y))


def notes(title, groups):
    n = F(None, f"Notes — {title}", d="v", gap=20, pad=32, fill=PAPER, stroke=PAPER_LINE, r=12, w=520, x=0, y=0)
    T(n, "Notes", "eyebrow-10", PAPER_INK2)
    T(n, title, "heading-16", PAPER_INK, fill=True)
    for head, bullets in groups:
        g = F(n, head, d="v", gap=6, sh="fill")
        T(g, head, "label-13-strong", PAPER_INK, fill=True)
        for b in bullets:
            T(g, "•  " + b, "label-13", PAPER_INK2, fill=True)
    return n


def finish():
    for st, refs in STY.items():
        cmd("style.apply", {"ids": refs, "style": f"Pernix/{st}"})
    for (field, var), refs in BIND.items():
        cmd("variable.bind", {"ids": refs, "field": field, "variable": var})
    for pg, ref, name, x, y in DARK:
        cmd("page.select", {"id": pg})
        cmd("edit.duplicate", {"ids": [ref]})
        cmd("node.set", {"name": name, "x": x, "y": y})
        cmd("variable.setMode", {"collection": "Pernix", "mode": "dark"})
    cmd("page.delete", {"id": PG["tmp"]})
