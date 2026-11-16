"""Helpers for the board screens: the shared screen kit (design/screens/common.py) plus frame and notes helpers."""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "design", "screens"))

import common  # noqa: E402
from common import core, inst, slot, fill, icon, assignee, assignee_props, page, goto, CUR  # noqa: E402,F401
from core import F, T, R, V, dot, setp, cmd, BIND, STY  # noqa: E402,F401
from sheets_a import ICONS, PAPER, PAPER_LINE, PAPER_INK, PAPER_INK2  # noqa: E402,F401

DARK = []        # (page, light frame ref, dark name, x, y)

# sample assignees by short key
AG = {"co": "claude · opus-5.5", "cs": "claude · sonnet-5.5", "cx": "codex · gpt-5.5", "oc": "opencode · glm-4.6",
      "ag": "antigravity · gemini-3", "you": "You", "un": "Unassigned"}


def asg(key, density="Compact"):
    return assignee_props(AG[key], density)


# ---- frames
def frame(name, x, y, w, h=None, d="v", **kw):
    return F(None, name, d=d, w=w, h=h, fill="canvas", clip=True, x=x, y=y, **kw)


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
