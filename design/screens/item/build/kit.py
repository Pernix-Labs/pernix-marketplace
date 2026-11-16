"""Screen kit: instances of the Pernix design system plus token-bound frames, and the build driver.

The screens file starts as a copy of design/pernix.figcraft (`figcraft-cli run --in`), so every
component, text style and colour variable is the system's own. Nothing here defines a new style.
"""
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ITEM = os.path.dirname(HERE)
DESIGN = os.path.dirname(os.path.dirname(ITEM))
sys.path.insert(0, os.path.join(DESIGN, "build"))
sys.path.insert(0, os.path.join(DESIGN, "screens"))
import common  # noqa: E402
import core  # noqa: E402
from core import CMDS, BIND, STY, F, T, R, dot, setp, cmd  # noqa: E402,F401

DS = os.path.join(DESIGN, "pernix.figcraft")
SCRATCH = os.environ.get("TMPDIR", "/tmp")
PAPER, PAPER_LINE, PAPER_INK, PAPER_INK2 = "#FFF8E1", "#EADFB8", "#2B2614", "#6B6143"  # notes paper, as the system

C = {}          # component or set name -> id (Light sheets)
OV = []         # (instance ref, {old text: new text})
FRAMES = []     # (page ref, frame ref, row, col, dark name or None)
BOTTOM = []     # (sheet ref, frame height): pinned to the frame's bottom once its height is known


def _run(cmds, out=None):
    path = os.path.join(SCRATCH, "pernix-item.script.json")
    with open(path, "w") as f:
        json.dump(cmds, f)
    args = ["figcraft-cli", "run", path, "--in", DS, "--no-system-fonts"]
    if out:
        args += ["--out", out]
    r = subprocess.run(args, capture_output=True, text=True)
    res = [json.loads(l) for l in r.stdout.splitlines() if l.startswith("{")]
    bad = [x for x in res if not x.get("ok")]
    if r.returncode or bad:
        sys.exit(f"figcraft-cli failed: {bad[:3]} {r.stderr[-1500:]}")
    return [x.get("result") for x in res]


DEVICE = ["Desktop"]
HUG = []        # screen frames that hug their content
DEFER = []      # (layout frame, instance, slot): the frame becomes slot content once its children exist


def load_components():
    common.load()


def deferred(parent_inst, slot_name, name, gap=12, d="v"):
    f = F(None, name, d=d, gap=gap, w=300)
    DEFER.append((f, parent_inst, slot_name))
    return f


# ---------------------------------------------------------------- instances
def I(name, parent, props=None, fillw=False, nm=None):
    return common.inst(name, parent, props, fillw, nm)


def ov(ref, mapping):
    """Fill a text layer that the component exposes no property for (listed as a gap in README)."""
    OV.append((ref, mapping))
    return ref


def slot(inst, name, comp, props=None, replace=True):
    return common.slot(inst, name, comp, props, replace)


def icon(parent, name):
    return I("Icon/" + name, parent)


def btn(parent, label, variant="Secondary", size="Sm", state="Default", fillw=False):
    return I("Button", parent, {"Variant": variant, "Size": size, "State": state, "Label": label}, fillw=fillw)


def status(parent, s):
    return I("Status chip", parent, {"Status": s})


def flag(parent, f, age):
    return I("Flag chip", parent, {"Flag": f, "Age": age})


def pip(parent, state, letter):
    return I("Doc pip", parent, {"State": state, "Letter": letter})


def assignee(parent, kind="Agent", label="claude · opus-5.5", density="Compact", detail=None, live=None):
    if kind == "Human":
        label = "You"
    elif kind == "Unassigned":
        label = "Unassigned"
    return common.assignee(parent, label, density, detail, live or "Working")


def banner(parent, tone, title, body, action, fillw=True):
    b = I("Banner", parent, {"Tone": tone, "Size": "Mobile" if DEVICE[0] == "Mobile" else "Desktop", "Title": title,
                             "Body": body, "Show action": bool(action)}, fillw=fillw)
    if action:
        slot(b, "Action", "Button", {"Variant": "Secondary", "Size": "Sm", "Label": action})
    return b


# ---------------------------------------------------------------- token-bound compositions
def row(parent, gap=8, name="Row", fill=True, cross="center", main=None, wrap=False, pad=None):
    return F(parent, name, d="h", gap=gap, sh="fill" if fill else None, cross=cross, main=main, wrap=wrap,
             cgap=gap if wrap else None, pad=pad)


def col(parent, gap=8, name="Column", fill=True, pad=None, w=None):
    return F(parent, name, d="v", gap=gap, sh="fill" if fill and w is None else None, pad=pad, w=w)


def card(parent, title=None, gap=12, pad=16, name=None, meta=None, w=None, fill="surface"):
    """A Panel; returns the layout frame that becomes its Body slot content."""
    p = {"Size": DEVICE[0], "Show header": bool(title), "Show meta": bool(meta), "Show action": False}
    if title:
        p["Title"] = title
    if meta:
        p["Meta"] = meta
    pn = I("Panel", parent, p, fillw=w is None)
    if w:
        setp(pn, width=w)
    return deferred(pn, "Body", f"{name or title or 'Panel'} · body", gap)


def eyebrow(parent, s):
    return T(parent, s, "eyebrow-10", "ink-2")


def kv(parent, key, value=None, keyw=104, mono=False):
    z = DEVICE[0]
    if value is not None:
        return I("Key-value row", parent, {"Kind": "Mono" if mono else "Text", "Size": z, "Key": key,
                                           "Value": value}, fillw=True) and None
    k = I("Key-value row", parent, {"Kind": "Slot", "Size": z, "Key": key}, fillw=True)
    return deferred(k, "Value", f"{key} · value", 6)


def divider(parent):
    return R(parent, 10, 1, fill="hairline", name="Divider", sh="fill")


def md(parent, blocks, pad=24, w=None):
    """Rendered markdown in a Panel: Pernix/md-* styles, Checkbox tasks, Code block and Quote (06.3)."""
    c = card(parent, gap=12, name="Markdown", w=w)
    for kind, val in blocks:
        if kind in ("h1", "h2", "h3"):
            T(c, val, "md-" + kind, "ink", fill=True)
        elif kind == "p":
            T(c, val, "body-14", "ink", fill=True)
        elif kind == "ul":
            l = col(c, 6, "List", pad=[0, 0, 0, 4])
            for it in val:
                T(l, "•  " + it, "body-14", "ink", fill=True)
        elif kind == "tasks":
            l = col(c, 6, "Tasks")
            for done, it in val:
                I("Checkbox", l, {"Value": "On" if done else "Off", "Label": it})
        elif kind == "code":
            I("Code block", c, {"Code": "\n".join(val)}, fillw=True)
        elif kind == "quote":
            I("Quote", c, {"Text": val}, fillw=True)
        elif kind == "table":
            mdtable(c, val[0], val[1:])
        elif kind == "tablew":  # (rows, column widths)
            mdtable(c, val[0][0], val[0][1:], val[1])
    return c


def mdtable(parent, head, rows, widths=None):
    t = F(parent, "Table", d="v", stroke="border", r=6, sh="fill", clip=True)
    for i, r_ in enumerate([head] + rows):
        rr = F(t, "Row", d="h", gap=12, pad=[8, 12, 8, 12], sh="fill", cross="center",
               fill="surface-inset" if i == 0 else None, stroke="hairline" if i else None, sides=[1, 0, 0, 0] if i else None)
        for j, cell in enumerate(r_):
            w = widths[j] if widths else None
            box = F(rr, "Cell", d="h", gap=6, w=w, sh=None if w else "fill", cross="center")
            if callable(cell):
                cell(box)
            else:
                T(box, cell, "label-13-strong" if i == 0 else "label-13", "ink", fill=w is None)
    return t


RESULT = {"PASS": "Pass", "FAIL": "Fail", "BLOCKED": "Blocked", "WAIVED": "Waived", "Running": "Running",
          "Approved": "Approved", "Changes requested": "Changes requested", "Resolved": "Approved"}


def result(parent, kind):
    return I("Result", parent, {"Result": RESULT[kind], "Label": kind})


# ---------------------------------------------------------------- frames
def notes(title, groups, x=0):
    n = F(None, f"Notes — {title}", d="v", gap=20, pad=32, fill=PAPER, stroke=PAPER_LINE, r=12, w=520, x=x, y=0)
    T(n, "Notes", "eyebrow-10", PAPER_INK2)
    T(n, title, "heading-16", PAPER_INK, fill=True)
    for head, bullets in groups:
        g = F(n, head, d="v", gap=6, sh="fill")
        T(g, head, "label-13-strong", PAPER_INK, fill=True)
        for b in bullets:
            T(g, "•  " + b, "label-13", PAPER_INK2, fill=True)
    return n


def screen(pg, name, device, rowi, dark=False, fixed=None):
    """A top-level screen frame. Desktop 1440, Mobile 393 (iPhone 16)."""
    w = 1440 if device == "Desktop" else 393
    DEVICE[0] = device
    name = name.replace(" · Light", "").replace("06 Review and QA ·", "06 Review and QA reports ·")
    f = F(None, name, d="v", w=w, h=fixed, fill="canvas", clip=bool(fixed))
    if not fixed:
        setp(f, minHeight=900 if device == "Desktop" else 852)
        HUG.append(f)
    FRAMES.append((pg, f, rowi, 0 if device == "Desktop" else 1, name + " · Dark" if dark else None))
    return f


def overlay(frame, w, h):
    sc = R(frame, w, h, fill="scrim", name="Scrim")
    setp(sc, absolute=True, x=0, y=0)
    return sc


def dialog(frame, title, desc, body_fn, buttons, size="Md"):
    """Desktop modal over a 1440 x 900 page."""
    overlay(frame, 1440, 900)
    d = I("Dialog", frame, {"Size": size, "Heading": title, "Summary": desc})
    setp(d, absolute=True, x=(1440 - (560 if size == "Md" else 400)) // 2, y=160)
    first = True
    for comp_, props in body_fn or ():
        setp(slot(d, "Body", comp_, props, replace=first), sizingH="fill")
        first = False
    for k, (v, lab) in enumerate(buttons):
        slot(d, "Footer", "Button", {"Variant": v, "Size": "Md", "Label": lab}, replace=k == 0)
    return d


def sheet(frame, title, body_fn, primary, secondary=None, danger=False):
    """Mobile bottom sheet over a 393 x 852 screen."""
    overlay(frame, 393, 852)
    b = I("Bottom sheet", frame, {"Heading": title})
    setp(b, absolute=True, x=0, y=400)
    first = True
    for comp_, props in body_fn:
        setp(slot(b, "Body", comp_, props, replace=first), sizingH="fill")
        first = False
    slot(b, "Footer", "Button", {"Variant": "Danger" if danger else "Primary", "Size": "Touch", "Label": primary})
    slot(b, "Footer", "Button", {"Variant": "Secondary", "Size": "Touch", "Label": secondary or "Cancel"},
         replace=False)
    cmd("node.set", {"ids": [b], "sizingH": "fill"})
    BOTTOM.append((b, 852))
    return b


def page(name):
    return common.page(name)


def parts_page():
    if common.PARTS[0] is None:
        common.PARTS[0] = cmd("page.add", {"name": "_Slot content"})
        cmd("page.select", {"id": common.CUR[0]})
    return common.PARTS[0]


# ---------------------------------------------------------------- build
def finish():
    for f, inst, slot_name in DEFER:
        cmd("object.moveToPage", {"ids": [f], "page": parts_page()})
        cmd("node.set", {"ids": [f], "x": 0, "y": 0})
        c = core.comp(f)
        common.slot(inst, slot_name, c, fillw=True)
    for fr in HUG:  # slot content arrived after the frames were laid out: lay them out again
        cmd("node.set", {"ids": [fr], "sizingV": "hug"})
    for st, refs in STY.items():
        cmd("style.apply", {"ids": refs, "style": f"Pernix/{st}"})
    for (field, var), refs in BIND.items():
        cmd("variable.bind", {"ids": refs, "field": field, "variable": var})


def _resolve(base):
    """Find the text layers to fill inside instances: node.get only reads, so node ids stay stable."""
    gets = [{"command": "node.get", "params": {"id": ref}} for ref, _ in OV]
    gets += [{"command": "node.get", "params": {"id": fr}} for _, fr, *_ in FRAMES]
    n = len(base)
    gets += [{"command": "node.get", "params": {"id": ref}} for ref, _ in BOTTOM]
    res = _run(base + gets)
    sizes = {i: (r["width"], r["height"]) for i, r in enumerate(res[n + len(OV):n + len(OV) + len(FRAMES)])}
    pins = [{"command": "node.set", "params": {"ids": [ref], "y": fh - r["height"]}}
            for (ref, fh), r in zip(BOTTOM, res[n + len(OV) + len(FRAMES):])]
    sets = []
    pending = []  # (ov index, node dict)
    for i, r in enumerate(res[n:n + len(OV)]):
        pending.append((i, r))
    want = [dict(m) for _, m in OV]
    for depth in range(8):
        nxt = []
        for i, node in pending:
            for ch in node.get("children", []):
                if "@" + ch["name"] in want[i]:
                    pr = want[i].pop("@" + ch["name"])
                    if "visible" in pr:
                        sets.append({"command": "node.set", "params": {"ids": [ch["id"]], **pr}})
                    else:
                        sets.append({"command": "instance.setProperties", "params": {"ids": [ch["id"]], "properties": pr}})
                if ch["type"] == "TEXT" and ch.get("characters") in want[i]:
                    sets.append({"command": "node.set", "params": {"ids": [ch["id"]], "characters": want[i].pop(ch["characters"])}})
                elif ch.get("childCount"):
                    nxt.append((i, ch["id"]))
        nxt = [(i, nid) for i, nid in nxt if want[i]]
        if not nxt:
            break
        out = _run(base + [{"command": "node.get", "params": {"id": nid}} for _, nid in nxt])[n:]
        pending = [(i, r) for (i, _), r in zip(nxt, out)]
    missing = [(OV[i][0], m) for i, m in enumerate(want) if m]
    if missing:
        sys.exit(f"text layers not found: {missing[:5]}")
    return sets + pins, sizes


def layout(sizes, x0=600, gap=160):
    """Rows of states: Desktop, Mobile, then the Dark copies of the main state."""
    cmds, dark, rows, pages, ys = [], [], {}, {}, {}
    for k, (pg, fr, r_, c_, dn) in enumerate(FRAMES):
        pages[pg["$step"]] = pg
        rows.setdefault((pg["$step"], r_), []).append((k, fr, c_, dn))
    xs = [x0, x0 + 1440 + 120, x0 + 1440 + 120 + 393 + 120, x0 + 2 * (1440 + 120) + 393 + 120]
    for (ps, r_), items in sorted(rows.items()):
        y0 = ys.get(ps, 0)
        hmax = 0
        for k, fr, c_, dn in items:
            cmds.append({"command": "node.set", "params": {"ids": [fr], "x": xs[c_], "y": y0}})
            hmax = max(hmax, sizes[k][1])
            if dn:
                dark.append((pages[ps], fr, dn, xs[c_ + 2], y0))
        ys[ps] = y0 + hmax + gap
    for pg, fr, dn, x, y0 in dark:
        cmds += [{"command": "page.select", "params": {"id": pg}},
                 {"command": "edit.duplicate", "params": {"ids": [fr]}},
                 {"command": "node.set", "params": {"name": dn, "x": x, "y": y0}},
                 {"command": "variable.setMode", "params": {"collection": "Pernix", "mode": "dark"}}]
    return cmds


def build(out):
    finish()
    base = list(CMDS)
    sets, sizes = _resolve(base)
    _run(base + sets + layout(sizes), out=out)
    print(f"{len(base)} commands, {len(sets)} text fills, {len(FRAMES)} screens -> {out}")
