"""Shared by the three screen generators: the design-system lookup and the app shell every screen uses.

Every screens file starts as a copy of design/pernix.figcraft (`figcraft-cli run --in`), so instances link to the
system's own Light components. Components are found by name and variant here, never by a hard-coded id.
"""
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
DESIGN = os.path.dirname(HERE)
sys.path.insert(0, os.path.join(DESIGN, "build"))
import core  # noqa: E402
from core import cmd, setp, F  # noqa: E402

DS = os.path.join(DESIGN, "pernix.figcraft")
SETS = {}   # set or single component name -> id (Light sheets)
VAR = {}    # set name -> {frozenset(variant props): variant id}

NEEDS = "7"          # items waiting on you on the sample data, the same on every screen
DW, DH, MW, MH = 1440, 900, 393, 852
AGENTS = ("claude", "opencode", "antigravity", "codex")
LOGO = ("claude", "opencode", "antigravity")   # agents whose Avatar shows a logo


def agent_label(label):
    """'claude · opus-5.5' -> 'opus-5.5' when the avatar shows claude's logo; letter avatars keep the agent name."""
    agent, _, rest = label.partition(" · ")
    return rest if agent in LOGO and rest else label


def load():
    if SETS:
        return
    path = os.path.join(HERE, ".probe.json")
    with open(path, "w") as f:
        json.dump([{"command": "component.list", "params": {}}], f)
    r = subprocess.run(["figcraft-cli", "run", path, "--in", DS, "--no-system-fonts"], capture_output=True, text=True)
    os.remove(path)
    for c in json.loads(r.stdout.splitlines()[0])["result"]:
        if not c["folder"][1].endswith("— Light"):
            continue
        if "=" in c["name"]:
            props = frozenset(tuple(kv.split("=", 1)) for kv in c["name"].split(", "))
            VAR.setdefault(c["folder"][-1], {})[props] = c["id"]
        else:
            SETS.setdefault(c["name"], c["id"])


def cid(name, props=None):
    """Id of a component, or of the variant of set `name` that matches `props` (variant keys only)."""
    load()
    if not props:
        return SETS[name]
    want = set(props.items())
    hits = [i for k, i in VAR[name].items() if want <= k]
    if not hits:
        sys.exit(f"no variant of {name} with {props}")
    return hits[0]


def _resolve(props):
    out = {}
    for k, v in props.items():
        if isinstance(v, tuple):          # instance swap: (set name, variant props)
            v = cid(v[0], v[1])
        elif isinstance(v, str) and v.startswith("Icon/"):
            v = cid(v)
        out[k] = v
    return out


def inst(name, parent=None, props=None, fillw=False, nm=None):
    p = {"component": cid(name), "x": 0, "y": 0}
    if parent is not None:
        p["parent"] = parent
    r = cmd("instance.create", p)
    if props:
        cmd("instance.setProperties", {"ids": [r], "properties": _resolve(props)})
    if fillw:
        setp(r, sizingH="fill")
    if nm:
        setp(r, name=nm)
    return r


def slot(i, slot_name, name, props=None, replace=True, fillw=False):
    comp_id = name if isinstance(name, dict) else cid(name)
    r = cmd("instance.slotInsert", {"id": i, "slot": slot_name, "component": comp_id, "replace": replace})
    if props:
        cmd("instance.setProperties", {"ids": [r], "properties": _resolve(props)})
    if fillw:
        setp(r, sizingH="fill")
    return r


def icon(parent, name):
    return inst("Icon/" + name, parent)


# ---------------------------------------------------------------- people
def assignee_props(label="claude · opus-5.5", density="Compact", detail=None, liveness="Working"):
    """Props for an Assignee instance. label: '<agent> · <model>', 'You' or 'Unassigned'."""
    agent = label.split(" ")[0]
    size = "Sm" if density == "Compact" else "Md"
    if agent in AGENTS:
        p = {"Kind": "Agent", "Density": density, "Avatar": ("Avatar", {"Kind": agent, "Size": size})}
        if density == "Full":
            p["Liveness"] = ("Liveness", {"State": liveness})
    else:
        p = {"Kind": "Human" if label == "You" else "Unassigned", "Density": density}
    if agent in AGENTS:
        label = agent_label(label)
    if density == "Compact":
        p["Label"] = label
    else:
        p["Name"] = label
        if detail:
            p["Detail"] = detail
    return p


def assignee(parent, label="claude · opus-5.5", density="Compact", detail=None, liveness="Working"):
    return inst("Assignee", parent, assignee_props(label, density, detail, liveness))


def post_avatar(agent):
    return ("Avatar", {"Kind": agent, "Size": "Md"})


# ---------------------------------------------------------------- app shell
def top_bar(parent, active="Board", state="Connected", needs=NEEDS):
    """Desktop top bar. active: Board, Needs you, Project, System; state: Connected, Reconnecting, Offline, No session."""
    if state == "No session":
        return inst("Top bar", parent, {"Active": "None", "State": "No session"}, fillw=True)
    p = {"Active": active, "State": state, "Show count": needs != "0"}
    if needs != "0":
        p["Needs you"] = needs
    return inst("Top bar", parent, p, fillw=True)


def mobile_top(parent, kind="Root", state="Connected", title=None):
    """Status bar plus mobile header. kind: Root, Detail (item id), Form (create, edit)."""
    inst("Status bar", parent, fillw=True)
    p = {"Kind": kind, "State": state if kind == "Root" else "Connected"}
    if title:
        p["Title"] = title
    return inst("Mobile header", parent, p, fillw=True)


def tab_bar(parent, active="Board", needs=NEEDS):
    p = {"Active": active, "Show count": needs != "0"}
    if needs != "0":
        p["Needs you"] = needs
    return inst("Mobile tab bar", parent, p, fillw=True)


# ---------------------------------------------------------------- pages and slot content
CUR = [None]     # the page frames are being built on
PARTS = [None]   # "_Slot content": local components that fill system slots with page-specific layouts
PART_X = [0]


def page(name):
    p = cmd("page.add", {"name": name})
    goto(p)
    return p


def goto(p):
    CUR[0] = p
    cmd("page.select", {"id": p})


def content(name, w, fn, d="v", gap=12, pad=None):
    """A local component holding a layout (frames bound to tokens, system instances) for a system slot.
    Slots take components only, so page-specific layouts inside a Panel, Dialog or Bottom sheet live here."""
    if PARTS[0] is None:
        PARTS[0] = cmd("page.add", {"name": "_Slot content"})
    cmd("page.select", {"id": PARTS[0]})
    f = F(None, name, d=d, gap=gap, w=w, pad=pad, x=PART_X[0], y=0)
    PART_X[0] += w + 80
    fn(f)
    c = core.comp(f)
    cmd("page.select", {"id": CUR[0]})
    return c


def fill(i, slot_name, name, w, fn, d="v", gap=12, replace=True, pad=None):
    """Fill a slot of instance i with a layout built by fn; the content fills the slot's width."""
    return slot(i, slot_name, content(name, w, fn, d, gap, pad), replace=replace, fillw=True)
