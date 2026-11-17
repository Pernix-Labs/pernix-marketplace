"""Script builder for `figcraft-cli run`: every node binds its colours to the Pernix variables."""
import json
from collections import defaultdict

VERSION = "2.1"  # bump when a component, property or token changes; screens files embed this version
CMDS = []
BIND = defaultdict(list)   # (field, variable) -> [node refs]
STY = defaultdict(list)    # text style -> [node refs]


def cmd(command, params):
    CMDS.append({"command": command, "params": params})
    return {"$step": len(CMDS) - 1}


# ---------------------------------------------------------------- tokens
# name: (light, dark, use)
COLOR = {
    "canvas": ("#F5F6F8", "#0C0D0F", "Page background behind every surface."),
    "surface": ("#FFFFFF", "#16171A", "Cards, columns, popovers, dialogs, sheets."),
    "surface-inset": ("#FAFAFB", "#111214", "Table header, dialog footer, read-only field, code block."),
    "sunken": ("#EEF0F3", "#1C1D21", "Board column well, skeleton blocks, track of a switch when off."),
    "ink": ("#15171B", "#ECEDEF", "Primary text and icons."),
    "ink-2": ("#4F5560", "#A4A8B1", "Secondary text: meta, helper, captions, eyebrows, default icons."),
    "ink-3": ("#7B818C", "#787D87", "Placeholder and the age suffix on chips only."),
    "ink-disabled": ("#B3B7BE", "#4C5058", "Disabled text and icons."),
    "border": ("#E2E4E8", "#2A2C31", "Card, popover, table and column strokes."),
    "hairline": ("#ECEDF0", "#212327", "Row dividers inside a surface."),
    "control": ("#CDD1D7", "#3A3D44", "Input, select, checkbox and secondary button strokes."),
    "fill-hover": ("#F0F1F4", "#202226", "Hover fill of rows, ghost buttons, menu items."),
    "fill-active": ("#E5E7EB", "#2A2C31", "Pressed fill, selected menu item."),
    "on-solid": ("#FFFFFF", "#FFFFFF", "Text on a solid accent or negative fill."),
    "accent-25": ("#F7F6FF", "#18162B", "Selected row and selected card wash."),
    "accent-50": ("#EEECFF", "#24204A", "Active nav item, applied filter chip, drop-allowed column."),
    "accent-solid": ("#5341D6", "#6656E8", "Primary button fill, checked controls, focus stroke."),
    "accent-solid-hover": ("#4434BD", "#7869F0", "Primary button hover."),
    "accent-ink": ("#5341D6", "#A99FFC", "Links, active tab, accent text on surface."),
    "accent-ring": ("#5341D62E", "#A99FFC40", "3 px focus halo outside the focus stroke."),
    "positive-50": ("#E7F5EE", "#12271C", "Success wash."),
    "positive-600": ("#1E7A4C", "#4CC38A", "Success text, dot and solid."),
    "caution-50": ("#FBF1DB", "#2A2210", "Warning wash."),
    "caution-600": ("#8F5E05", "#E2AA48", "Warning text and dot."),
    "negative-50": ("#FCEBEC", "#2D1517", "Error wash."),
    "negative-600": ("#B4232F", "#F0727B", "Error text, dot, error stroke."),
    "negative-solid": ("#C42836", "#C93441", "Danger button fill, attention flag fill."),
    "negative-solid-hover": ("#A51E2B", "#D84250", "Danger button hover."),
    "info-50": ("#E9F1FD", "#132039", "Info wash."),
    "info-600": ("#1F57C3", "#6EA2F7", "Info text and dot."),
    "scrim": ("#0C0D0F59", "#000000A6", "Behind dialogs and sheets."),
    "shadow-1": ("#15171B0F", "#00000040", "Card hover lift (0 1 3)."),
    "shadow-2": ("#15171B1F", "#0000007A", "Popover, menu, toast (0 4 16)."),
    "shadow-3": ("#15171B2E", "#0000008F", "Dialog, sheet, dragged card (0 12 40)."),
    "toggle-thumb": ("#FFFFFF", "#F2F3F5", "Switch thumb."),
    "highlight": ("#FFF1BF", "#3B3214", "A passage that carries an annotation note."),
    "highlight-active": ("#FFDF7A", "#5E4C14", "The annotated passage whose note is open."),
    "selection": ("#DCD7FF", "#3A3370", "Text the human is selecting, before it becomes a note."),
}

# status: (wash light, ink light, wash dark, ink dark)
STATUS = {
    "Draft": ("#EEF0F3", "#4F5560", "#222428", "#A4A8B1"),
    "Planned": ("#E8EDF7", "#34508C", "#18202F", "#93ABE2"),
    "Specifying": ("#F6EAF8", "#8A2D94", "#29162D", "#E08DE9"),
    "In Progress": ("#E6F0FE", "#1C59C2", "#13213A", "#72A6F8"),
    "Code Review": ("#FBF0DA", "#875705", "#2A2111", "#E3AE4F"),
    "QA": ("#EDF4DC", "#526B17", "#1E250F", "#A9C964"),
    "PR": ("#E2F2F8", "#0B627C", "#0F242C", "#5CC0DE"),
    "Done": ("#E6F4EC", "#1E7A4C", "#12271C", "#4CC38A"),
    "Abandoned": ("#F5ECEC", "#8A4848", "#291B1B", "#D49696"),
}
# flag: (label, dot or fill token, style)
FLAGS = {
    "Blocked": ("Blocked", "negative-600", "outline"),
    "Waiting on you": ("Waiting on you", "waiting", "wash"),
    "Waiting on foreman": ("Waiting on foreman", "info-600", "outline"),
    "Attention": ("Needs attention", "negative-solid", "solid"),
    "Paused": ("Paused", "ink-2", "outline"),
    "Tampered": ("Tampered", "negative-600", "dashed"),
}
for s, (wl, il, wd, idk) in STATUS.items():
    k = s.lower().replace(" ", "-")
    COLOR[f"status/{k}-wash"] = (wl, wd, f"{s} chip fill.")
    COLOR[f"status/{k}-ink"] = (il, idk, f"{s} chip text and dot, column dot.")
COLOR["flag/waiting-wash"] = ("#FDEDE1", "#2E1C10", "Waiting on you chip fill.")
COLOR["flag/waiting-ink"] = ("#AE470C", "#F29A5C", "Waiting on you chip text and dot.")

AGENT = {"claude": "#C96442", "opencode": "#3D4451", "antigravity": "#2F6FE4", "codex": "#10A37F"}

# family, style, size, line height, letter spacing, use
TYPE = {
    "title-20": ("Inter", "SemiBold", 20, 28, None, "Page and item titles."),
    "heading-16": ("Inter", "SemiBold", 16, 22, None, "Dialog, sheet, empty-state and section titles."),
    "heading-14": ("Inter", "SemiBold", 14, 20, None, "Card group and panel titles."),
    "body-14": ("Inter", "Regular", 14, 22, None, "Descriptions, dialog copy, thread posts."),
    "label-13": ("Inter", "Regular", 13, 18, None, "Default UI text, table cells, card titles."),
    "label-13-strong": ("Inter", "SemiBold", 13, 18, None, "Buttons, field labels, active nav, names."),
    "caption-12": ("Inter", "Regular", 12, 16, None, "Meta, helper and error text, timestamps."),
    "micro-11": ("Inter", "SemiBold", 11, 14, None, "Chips, badges, pips."),
    "eyebrow-10": ("Inter", "SemiBold", 10.5, 14, "6%", "Column headers, section eyebrows (upper case)."),
    "mono-12": ("Liberation Mono", "Regular", 12, 16, None, "Ids, handles, SHAs, ages, paths."),
    "mono-13": ("Liberation Mono", "Regular", 13, 20, None, "Code blocks in markdown."),
    "touch-16": ("Inter", "Regular", 16, 22, None, "Mobile input values (16 px stops iOS zoom)."),
    "touch-15-strong": ("Inter", "SemiBold", 15, 20, None, "Mobile buttons, mobile list titles."),
    "md-h1": ("Inter", "SemiBold", 22, 30, None, "Markdown # heading."),
    "md-h2": ("Inter", "SemiBold", 18, 26, None, "Markdown ## heading."),
    "md-h3": ("Inter", "SemiBold", 15, 22, None, "Markdown ### heading."),
}

SPACE = [("space-0.5", 2), ("space-1", 4), ("space-2", 8), ("space-3", 12), ("space-4", 16),
         ("space-5", 20), ("space-6", 24), ("space-8", 32), ("space-12", 48)]
RADIUS = [("r-xs", 3, "Pips, tags, checkbox, code"), ("r-sm", 6, "Buttons, inputs, selects, menu items, nav items"),
          ("r-md", 8, "Cards, banners, columns, toasts"), ("r-lg", 12, "Dialogs, popovers, sheet top corners"),
          ("r-full", 999, "Chips, badges, avatars of humans, switches")]
SHADOW = {"shadow-1": (1, 3), "shadow-2": (4, 16), "shadow-3": (12, 40)}


def hexa(h):
    h = h.lstrip("#")
    a = int(h[6:8], 16) / 255 if len(h) == 8 else 1.0
    return {"r": int(h[0:2], 16) / 255, "g": int(h[2:4], 16) / 255, "b": int(h[4:6], 16) / 255, "a": round(a, 3)}


def col(tok):
    return tok if tok.startswith("#") else COLOR[tok][0]


def bind(ref, field, tok):
    if not tok.startswith("#"):  # raw hex is for notes paper only, never for the system
        BIND[(field, "color/" + tok)].append(ref)


# ---------------------------------------------------------------- nodes
def F(parent=None, name="Frame", d=None, gap=None, pad=None, fill=None, stroke=None, sw=1, r=None,
      w=None, h=None, sh=None, sv=None, x=0, y=0, main=None, cross=None, wrap=False, cgap=None,
      clip=False, dash=None, shadow=None, opacity=None, sides=None, cols=None, rotation=None, ring=False):
    p = {}
    if d:
        p["layout"] = {"v": "vertical", "h": "horizontal", "g": "grid"}[d]
        p["gap"] = gap or 0
        p["padding"] = pad if pad is not None else 0
        if cols:
            p["gridColumns"] = cols
    if cgap is not None:
        p["crossGap"] = cgap
    if main:
        p["mainAlign"] = main
    if cross:
        p["crossAlign"] = cross
    if wrap:
        p["wrap"] = True
    if ring and not fill:  # a halo needs a fill, or it traces the children
        fill = "surface"
    p["fill"] = col(fill) if fill else None
    if stroke:
        p["stroke"] = col(stroke)
        p["strokeWeight"] = sw
        p["strokeAlign"] = "inside"
        if sides:
            p["strokeSides"] = sides
    if dash:
        p["dashes"] = dash
    if r is not None:
        p["cornerRadius"] = r
    if sh:
        p["sizingH"] = sh
    elif d and w is None:
        p["sizingH"] = "hug"
    if sv:
        p["sizingV"] = sv
    elif d and h is None:
        p["sizingV"] = "hug"
    p["clip"] = clip
    if opacity is not None:
        p["opacity"] = opacity
    if rotation is not None:
        p["rotation"] = rotation
    if shadow:
        oy, rad = SHADOW[shadow]
        p["effects"] = [{"type": "dropShadow", "color": hexa(col(shadow)), "offset": [0, oy], "radius": rad, "spread": 0}]
    if ring:  # focus halo: a 3 px spread shadow in accent-ring
        p["effects"] = [{"type": "dropShadow", "color": hexa(col("accent-ring")), "offset": [0, 0], "radius": 0, "spread": 3}]
    q = {"name": name, "x": x, "y": y, "props": p}
    if w is not None:
        q["width"] = w
    if h is not None:
        q["height"] = h
    if parent is not None:
        q["parent"] = parent
    ref = cmd("frame.create", q)
    if fill:
        bind(ref, "fill", fill)
    if stroke:
        bind(ref, "stroke", stroke)
    if shadow:
        bind(ref, "effects/0/color", shadow)
    if ring:
        bind(ref, "effects/0/color", "accent-ring")
    return ref


def T(parent, s, st="label-13", c="ink", fill=False, w=None, name=None, align=None, upper=False,
      deco=None, maxl=None):
    fam, sty, size, lh, ls, _ = TYPE[st]
    p = {"fontFamily": fam, "fontStyle": sty, "fontSize": size, "lineHeight": lh, "fill": col(c)}
    if ls:
        p["letterSpacing"] = ls
    if upper or st == "eyebrow-10":
        p["textCase"] = "upper"
    if fill:
        p["sizingH"] = "fill"
        p["textAutoResize"] = "height"
    if align:
        p["textAlign"] = align
    if deco:
        p["textDecoration"] = deco
    if maxl:
        p["maxLines"] = maxl
        p["textAutoResize"] = "truncate" if maxl == 1 else "height"
    q = {"text": s, "x": 0, "y": 0, "parent": parent, "props": p}
    if w:
        q["width"] = w
        p["textAutoResize"] = "height"
    if name:
        q["name"] = name
    ref = cmd("text.create", q)
    if maxl == 1:
        # a truncating text gets a 15 px box whatever its line height, so the line overflows downward and sits
        # low in a centred row; pinning the box to the line height centres it and keeps the ellipsis
        cmd("node.set", {"ids": [ref], "height": lh, "textAutoResize": "truncate"})
    bind(ref, "fill", c)
    STY[st].append(ref)
    return ref


def R(parent, w, h, fill=None, r=None, stroke=None, name="Rect", dash=None, sh=None):
    p = {"fill": col(fill) if fill else None}
    if r is not None:
        p["cornerRadius"] = r
    if stroke:
        p["stroke"] = col(stroke)
        p["strokeAlign"] = "inside"
    if dash:
        p["dashes"] = dash
    if sh:
        p["sizingH"] = sh
    ref = cmd("node.create", {"type": "rectangle", "x": 0, "y": 0, "width": w, "height": h,
                              "parent": parent, "name": name, "props": p})
    if fill:
        bind(ref, "fill", fill)
    if stroke:
        bind(ref, "stroke", stroke)
    return ref


def dot(parent, tok, size=6, name="Dot"):
    ref = cmd("node.create", {"type": "ellipse", "x": 0, "y": 0, "width": size, "height": size,
                              "parent": parent, "name": name, "props": {"fill": col(tok)}})
    bind(ref, "fill", tok)
    return ref


def swatch(parent, tok, size=8, name="Status mark"):
    """The square status mark. Statuses are square (chip and mark), flags are round (pill and dot)."""
    return R(parent, size, size, fill=tok, r=2, name=name)


def V(parent, path, tok="ink-2", filled=False, sw=1.5, name="Vector"):
    p = {"fill": col(tok), "stroke": None} if filled else \
        {"fill": None, "stroke": col(tok), "strokeWeight": sw, "strokeCap": "round", "strokeJoin": "round"}
    ref = cmd("vector.create", {"path": path, "x": 0, "y": 0, "parent": parent, "props": p, "name": name})
    bind(ref, "fill" if filled else "stroke", tok)
    return ref


def setp(ref, **kw):
    cmd("node.set", {"ids": [ref], **kw})


def comp(ref):
    return cmd("component.create", {"ids": [ref]})


def tprop(c, name, layer):
    cmd("component.addProperty", {"id": c, "name": name, "type": "text", "layer": layer})


def bprop(c, name, layer, default=True):
    cmd("component.addProperty", {"id": c, "name": name, "type": "boolean", "layer": layer, "default": default})


def swap(c, name, layer):
    """Instance-swap property: the bound nested instance can be switched to any other component."""
    cmd("component.addProperty", {"id": c, "name": name, "type": "instanceSwap", "layer": layer})


def slot(frame, name):
    cmd("component.makeSlot", {"id": frame, "name": name})


def combine(comps, name, parent, cols, gap=16, desc=None):
    s = cmd("component.combineVariants", {"ids": comps})
    setp(s, name=name, layout="grid", gridColumns=cols, gap=gap, crossGap=gap, padding=20,
         sizingH="hug", sizingV="hug", crossAlign="min")
    cmd("node.reparent", {"ids": [s], "parent": parent})
    if desc:
        setp(s, description=desc)
    return s


def I(component, parent, props=None, fillw=False, name=None):
    ref = cmd("instance.create", {"component": component, "parent": parent, "x": 0, "y": 0})
    if props:
        cmd("instance.setProperties", {"ids": [ref], "properties": props})
    if fillw:
        setp(ref, sizingH="fill")
    if name:
        setp(ref, name=name)
    return ref


def slot_insert(inst, slot_name, component, props=None, replace=False):
    ref = cmd("instance.slotInsert", {"id": inst, "slot": slot_name, "component": component, "replace": replace})
    if props:
        cmd("instance.setProperties", {"ids": [ref], "properties": props})
    return ref


def finish_bindings():
    """Text styles and variable bindings, emitted once all light nodes exist."""
    for st, refs in STY.items():
        fam, sty, size, lh, ls, use = TYPE[st]
        cmd("style.create", {"type": "text", "name": f"Pernix/{st}", "from": refs[0], "description": use})
        cmd("style.apply", {"ids": refs, "style": f"Pernix/{st}"})
    for (field, var), refs in BIND.items():
        cmd("variable.bind", {"ids": refs, "field": field, "variable": var})


def dump(path):
    with open(path, "w") as f:
        json.dump(CMDS, f)
