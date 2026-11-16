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


def load_components():
    res = _run([{"command": "component.list", "params": {}}])[0]
    for c in res:
        if c["folder"][1].endswith("— Light") and "=" not in c["name"]:
            C.setdefault(c["name"], c["id"])


# ---------------------------------------------------------------- instances
def I(name, parent, props=None, fillw=False, nm=None):
    ref = cmd("instance.create", {"component": C[name], "parent": parent, "x": 0, "y": 0})
    if props:
        cmd("instance.setProperties", {"ids": [ref], "properties": props})
    if fillw:
        setp(ref, sizingH="fill")
    if nm:
        setp(ref, name=nm)
    return ref


def ov(ref, mapping):
    """Fill a text layer that the component exposes no property for (listed as a gap in README)."""
    OV.append((ref, mapping))
    return ref


def slot(inst, name, comp, props=None, replace=True):
    ref = cmd("instance.slotInsert", {"id": inst, "slot": name, "component": C[comp], "replace": replace})
    if props:
        cmd("instance.setProperties", {"ids": [ref], "properties": props})
    return ref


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
    a = I("Assignee", parent, {"Kind": kind, "Density": density})
    ag = label.split(" ")[0]
    if kind == "Agent" and ag in ("opencode", "antigravity", "codex"):
        ov(a, {"@Avatar": {"Kind": ag, "Initial": ag[0].upper()}})
    if live and live != "Working":
        ov(a, {"@Liveness": {"State": live}})
    p = {"Name": label, "Detail": detail} if density == "Full" else {"Label": label}
    cmd("instance.setProperties", {"ids": [a], "properties": {k: v for k, v in p.items() if v}})
    return a


def banner(parent, tone, title, body, action, fillw=True):
    b = I("Banner", parent, {"Tone": tone, "Title": title, "Body": body}, fillw=fillw)
    slot(b, "Action", "Button", {"Variant": "Secondary", "Size": "Sm", "Label": action})
    return b


# ---------------------------------------------------------------- token-bound compositions
def row(parent, gap=8, name="Row", fill=True, cross="center", main=None, wrap=False, pad=None):
    return F(parent, name, d="h", gap=gap, sh="fill" if fill else None, cross=cross, main=main, wrap=wrap,
             cgap=gap if wrap else None, pad=pad)


def col(parent, gap=8, name="Column", fill=True, pad=None, w=None):
    return F(parent, name, d="v", gap=gap, sh="fill" if fill and w is None else None, pad=pad, w=w)


def card(parent, title=None, gap=12, pad=16, name=None, meta=None, w=None, fill="surface"):
    c = F(parent, name or title or "Card", d="v", gap=gap, pad=pad, fill=fill, stroke="border", r=8,
          sh=None if w else "fill", w=w)
    if title:
        h = row(c, 8, "Title row")
        T(h, title, "heading-14", "ink", fill=True)
        if meta:
            T(h, meta, "caption-12", "ink-2")
    return c


def eyebrow(parent, s):
    return T(parent, s, "eyebrow-10", "ink-2")


def kv(parent, key, value=None, keyw=104, mono=False):
    r = row(parent, 12, key, cross="min")
    k = F(r, "Key", d="h", w=keyw, pad=[2, 0, 0, 0])
    T(k, key, "caption-12", "ink-2")
    v = F(r, "Value", d="v", gap=6, sh="fill")
    if value is not None:
        T(v, value, "mono-12" if mono else "label-13", "ink", fill=True)
    return v


def divider(parent):
    return R(parent, 10, 1, fill="hairline", name="Divider", sh="fill")


def md(parent, blocks, pad=24, w=None):
    """Rendered markdown, built from the system's Pernix/md-* and body styles (06.3)."""
    c = card(parent, pad=pad, gap=12, name="Markdown", w=w)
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
            b = F(c, "Code", d="v", gap=0, pad=[12, 14, 12, 14], fill="surface-inset", stroke="border", r=6, sh="fill")
            for ln in val:
                T(b, ln, "mono-13", "ink", fill=True)
        elif kind == "quote":
            q = row(c, 12, "Quote", cross="min")
            R(q, 3, 22, fill="control", name="Bar")
            T(q, val, "body-14", "ink-2", fill=True)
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


def result(parent, kind):
    """PASS / FAIL / BLOCKED / WAIVED: dot plus word in the shared feedback colours (no system chip exists)."""
    tone = {"PASS": ("positive-50", "positive-600"), "FAIL": ("negative-50", "negative-600"),
            "BLOCKED": ("caution-50", "caution-600"), "WAIVED": ("sunken", "ink-2"),
            "Changes requested": ("negative-50", "negative-600"), "Approved": ("positive-50", "positive-600"),
            "Running": ("info-50", "info-600"), "Resolved": ("positive-50", "positive-600")}[kind]
    c = F(parent, "Result", d="h", gap=5, pad=[2, 8, 2, 7], fill=tone[0], r=999, cross="center")
    dot(c, tone[1])
    T(c, kind, "micro-11", tone[1])
    return c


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
    f = F(None, name, d="v", w=w, h=fixed, fill="canvas", clip=bool(fixed))
    if not fixed:
        setp(f, minHeight=900 if device == "Desktop" else 852)
    FRAMES.append((pg, f, rowi, 0 if device == "Desktop" else 1, name.replace("· Light", "· Dark") if dark else None))
    return f


def overlay(frame, w, h):
    sc = R(frame, w, h, fill="scrim", name="Scrim")
    setp(sc, absolute=True, x=0, y=0)
    return sc


def dialog(frame, title, desc, body_fn, buttons, size="Md"):
    """Desktop modal over a 1440 x 900 page."""
    overlay(frame, 1440, 900)
    d = I("Dialog", frame, {"Size": size, "Title": title, "Description": desc})
    setp(d, absolute=True, x=(1440 - (560 if size == "Md" else 400)) // 2, y=160)
    first = True
    if body_fn:
        for comp_, props in body_fn:
            setp(slot(d, "Body", comp_, props, replace=first), sizingH="fill")
            first = False
    first = True
    for v, lab in buttons:
        slot(d, "Footer", "Button", {"Variant": v, "Size": "Md", "Label": lab}, replace=first)
        first = False
    return d


def sheet(frame, title, body_fn, primary, secondary=None):
    """Mobile bottom sheet over a 393 x 852 screen."""
    overlay(frame, 393, 852)
    b = I("Bottom sheet", frame, {"Title": title})
    setp(b, absolute=True, x=0, y=400)
    first = True
    for comp_, props in body_fn:
        setp(slot(b, "Body", comp_, props, replace=first), sizingH="fill")
        first = False
    m = {"Primary action": primary}
    m["Secondary action"] = secondary or "Cancel"
    ov(b, m)
    BOTTOM.append((b, 852))
    return b


def page(name):
    return cmd("page.add", {"name": name})


# ---------------------------------------------------------------- build
def finish():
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
