"""Pages: cover, foundations, icons, buttons, fields, selects and menus, choice controls."""
from core import *  # noqa: F403

SHEET_W = 1440
SHEETS = []      # (page ref, light sheet ref, name)
ICON = {}        # name -> component ref
LIB = {}         # component name -> {variant key: component ref}
PAPER, PAPER_LINE, PAPER_INK, PAPER_INK2 = "#FFF8E1", "#EADFB8", "#2B2614", "#6B6143"


def page(name):
    return cmd("page.add", {"name": name})


def sheet(pg, num, title, desc, w=SHEET_W, dark=True):
    s = F(None, f"{num} {title} — Light", d="v", gap=40, pad=48, fill="canvas", w=w, x=600, y=0)
    hdr = F(s, "Header", d="v", gap=6, sh="fill")
    T(hdr, f"Pernix design system · {num}", "eyebrow-10", "ink-2")
    T(hdr, title, "title-20")
    T(hdr, desc, "body-14", "ink-2", fill=True)
    if dark:
        SHEETS.append((pg, s, f"{num} {title} — Dark"))
    return s


def section(parent, label, d="h", gap=16, wrap=False, cross="min", note=None):
    sec = F(parent, label, d="v", gap=12, sh="fill")
    T(sec, label, "label-13-strong", "ink")
    if note:
        T(sec, note, "caption-12", "ink-2", fill=True)
    body = F(sec, "Body", d=d, gap=gap, sh="fill", wrap=wrap, cgap=gap if wrap else None, cross=cross)
    return body


def notes(title, groups, x=0):
    """Product and usage notes: a paper frame outside the design frames, never inside them."""
    n = F(None, f"Notes — {title}", d="v", gap=20, pad=32, fill=PAPER, stroke=PAPER_LINE, r=12, w=520, x=x, y=0)
    T(n, "Notes", "eyebrow-10", PAPER_INK2)
    T(n, title, "heading-16", PAPER_INK, fill=True)
    for head, bullets in groups:
        g = F(n, head, d="v", gap=6, sh="fill")
        T(g, head, "label-13-strong", PAPER_INK, fill=True)
        for b in bullets:
            T(g, "•  " + b, "label-13", PAPER_INK2, fill=True)
    return n


def dark_copies():
    for pg, ref, name in SHEETS:
        cmd("page.select", {"id": pg})
        cmd("edit.duplicate", {"ids": [ref]})
        cmd("node.set", {"name": name})
        cmd("variable.setMode", {"collection": "Pernix", "mode": "dark"})


def label_pair(parent, caption, d="v", gap=8):
    f = F(parent, caption, d=d, gap=gap)
    T(f, caption, "caption-12", "ink-2")
    return f


# ---------------------------------------------------------------- icons
ICONS = {
    "chevron-down": ("M4 6 L8 10 L12 6", False),
    "chevron-up": ("M4 10 L8 6 L12 10", False),
    "chevron-right": ("M6 4 L10 8 L6 12", False),
    "chevron-left": ("M10 4 L6 8 L10 12", False),
    "check": ("M3.5 8.5 L6.5 11.5 L12.5 4.5", False),
    "close": ("M4.5 4.5 L11.5 11.5 M11.5 4.5 L4.5 11.5", False),
    "plus": ("M8 3 L8 13 M3 8 L13 8", False),
    "search": ("M11.5 7 A4.5 4.5 0 1 1 2.5 7 A4.5 4.5 0 1 1 11.5 7 Z M10.3 10.3 L13.5 13.5", False),
    "filter": ("M2.5 4 L13.5 4 M4.5 8 L11.5 8 M6.5 12 L9.5 12", False),
    "lock": ("M4 7.5 L12 7.5 L12 13.5 L4 13.5 Z M5.5 7.5 L5.5 5.5 A2.5 2.5 0 0 1 10.5 5.5 L10.5 7.5", False),
    "more": ("M2.5 8 A1.25 1.25 0 1 1 5 8 A1.25 1.25 0 1 1 2.5 8 Z M6.75 8 A1.25 1.25 0 1 1 9.25 8 A1.25 1.25 0 1 1 6.75 8 Z "
             "M11 8 A1.25 1.25 0 1 1 13.5 8 A1.25 1.25 0 1 1 11 8 Z", True),
    "drag": ("M5 3.5 A1 1 0 1 1 7 3.5 A1 1 0 1 1 5 3.5 Z M9 3.5 A1 1 0 1 1 11 3.5 A1 1 0 1 1 9 3.5 Z "
             "M5 8 A1 1 0 1 1 7 8 A1 1 0 1 1 5 8 Z M9 8 A1 1 0 1 1 11 8 A1 1 0 1 1 9 8 Z "
             "M5 12.5 A1 1 0 1 1 7 12.5 A1 1 0 1 1 5 12.5 Z M9 12.5 A1 1 0 1 1 11 12.5 A1 1 0 1 1 9 12.5 Z", True),
    "link": ("M6.5 9.5 L9.5 6.5 M7.2 4.3 L8.6 2.9 A2.6 2.6 0 0 1 13.1 7.4 L11.7 8.8 M8.8 11.7 L7.4 13.1 A2.6 2.6 0 0 1 2.9 8.6 L4.3 7.2", False),
    "attach": ("M12.5 7.5 L7.8 12.2 A3 3 0 0 1 3.6 8 L8.6 3 A2 2 0 0 1 11.4 5.8 L6.6 10.6 A1 1 0 0 1 5.2 9.2 L9.5 4.9", False),
    "refresh": ("M13 8 A5 5 0 1 1 11.6 4.5 M12.5 2 L12.5 5 L9.5 5", False),
    "alert": ("M8 2.5 L14 13 L2 13 Z M8 6.5 L8 9.3 M8 11.3 L8 11.4", False),
    "info": ("M14 8 A6 6 0 1 1 2 8 A6 6 0 1 1 14 8 Z M8 7.5 L8 11 M8 5.2 L8 5.3", False),
    "reply": ("M6.5 4 L2.5 8 L6.5 12 M2.5 8 L9 8 A4.5 4.5 0 0 1 13.5 12.5", False),
    "external": ("M9 3 L13 3 L13 7 M13 3 L7.5 8.5 M11.5 9.5 L11.5 13 L3 13 L3 4.5 L6.5 4.5", False),
    "copy": ("M5.5 5.5 L13 5.5 L13 13 L5.5 13 Z M3 10.5 L3 3 L10.5 3", False),
    "board": ("M2.5 3 L6 3 L6 13 L2.5 13 Z M10 3 L13.5 3 L13.5 9.5 L10 9.5 Z", False),
    "inbox": ("M2.5 9 L5.5 9 L6.5 11 L9.5 11 L10.5 9 L13.5 9 M2.5 9 L4 3.5 L12 3.5 L13.5 9 L13.5 13 L2.5 13 Z", False),
    "folder": ("M2.5 4 L6.5 4 L8 5.5 L13.5 5.5 L13.5 12.5 L2.5 12.5 Z", False),
    "pulse": ("M1.5 8 L4.5 8 L6.5 3.5 L9.5 12.5 L11.5 8 L14.5 8", False),
    "sliders": ("M2.5 4 L13.5 4 M2.5 8 L13.5 8 M2.5 12 L13.5 12 M5 2.5 L5 5.5 M10.5 6.5 L10.5 9.5 M7 10.5 L7 13.5", False),
    "menu": ("M2.5 4 L13.5 4 M2.5 8 L13.5 8 M2.5 12 L13.5 12", False),
    "thread": ("M2.5 3.5 L13.5 3.5 L13.5 10.5 L7 10.5 L4 13 L4 10.5 L2.5 10.5 Z", False),
    "history": ("M2.5 8 A5.5 5.5 0 1 0 4.1 4.1 M2.5 2.5 L2.5 5 L5 5 M8 5 L8 8 L10 9.5", False),
    "seal": ("M8 1.8 L13 4 L13 8 C13 11 10.8 13.2 8 14.2 C5.2 13.2 3 11 3 8 L3 4 Z M5.8 8 L7.4 9.6 L10.4 6.4", False),
    "arrow-right": ("M3 8 L13 8 M9 4 L13 8 L9 12", False),
    "arrow-down": ("M8 3 L8 13 M4 9 L8 13 L12 9", False),
    "arrow-up": ("M8 13 L8 3 M4 7 L8 3 L12 7", False),
    "play": ("M5 3.5 L12 8 L5 12.5 Z", False),
    "pause": ("M5.5 3.5 L5.5 12.5 M10.5 3.5 L10.5 12.5", False),
    "heading": ("M3 3.5 L3 12.5 M9 3.5 L9 12.5 M3 8 L9 8 M11.5 8.5 L13 7.5 L13 12.5", False),
    "bold": ("M4.5 3 L8.8 3 A2.5 2.5 0 0 1 8.8 8 L4.5 8 Z M4.5 8 L9.6 8 A2.5 2.5 0 0 1 9.6 13 L4.5 13 Z", False),
    "italic": ("M7 3 L12 3 M4 13 L9 13 M9.5 3 L6.5 13", False),
    "code": ("M5.5 4.5 L2 8 L5.5 11.5 M10.5 4.5 L14 8 L10.5 11.5", False),
    "list": ("M6 4 L13.5 4 M6 8 L13.5 8 M6 12 L13.5 12 M2.5 4 L3 4 M2.5 8 L3 8 M2.5 12 L3 12", False),
    "task": ("M2.5 3 L6.5 3 L6.5 7 L2.5 7 Z M3.5 5 L4.3 5.8 L5.7 4.2 M9 5 L13.5 5 M2.5 9.5 L6.5 9.5 L6.5 13.5 "
             "L2.5 13.5 Z M9 11.5 L13.5 11.5", False),
    "quote": ("M3 3.5 L3 12.5 M6 5 L13 5 M6 8 L13 8 M6 11 L11 11", False),
    "image": ("M2.5 3.5 L13.5 3.5 L13.5 12.5 L2.5 12.5 Z M2.5 10.5 L6 7.5 L9 10 L11 8.5 L13.5 10.5 "
              "M10.3 6 L10.31 6", False),
    "note": ("M3 2.5 L10 2.5 L13 5.5 L13 13.5 L3 13.5 Z M10 2.5 L10 5.5 L13 5.5 M5.5 8 L10.5 8 M5.5 10.5 L9 10.5", False),
    "edit": ("M10.5 2.5 L13.5 5.5 L6 13 L3 13 L3 10 Z M9 4 L12 7", False),
    "trash": ("M3 4.5 L13 4.5 M6.5 4.5 L6.5 2.5 L9.5 2.5 L9.5 4.5 M4.5 4.5 L5 13.5 L11 13.5 L11.5 4.5", False),
    "send": ("M14 2 L7 9 M14 2 L9.5 14 L7 9 L2 6.5 Z", False),
    "upload": ("M8 11 L8 2.5 M4.5 6 L8 2.5 L11.5 6 M2.5 11 L2.5 13.5 L13.5 13.5 L13.5 11", False),
}


def icon_sheet():
    pg = page("01.4 Icons")
    s = sheet(pg, "01.4", "Icons", "16 px line icons on a 16 grid, 1.5 px stroke, round caps. Each is a component "
              "named Icon/<name>. Colour comes from the ink ladder: ink-2 by default, ink when active, "
              "ink-disabled when disabled, on-solid on solid fills.")
    body = section(s, "Icon set · 16 px", d="h", gap=16, wrap=True)
    for name, (path, filled) in ICONS.items():
        cell = F(body, name, d="v", gap=8, pad=12, w=120, fill="surface", stroke="border", r=8, cross="center")
        box = F(cell, f"Icon/{name}", w=16, h=16)
        V(box, path, "ink-2", filled=filled, name="Glyph")
        ICON[name] = comp(box)
        T(cell, name, "mono-12", "ink-2")
    notes("Icons", [
        ("Usage", ["Use only icons from this set. Need a new one? Add it here with the same grid and stroke.",
                   "Every icon-only button carries a text tooltip and an accessible name.",
                   "Icons never carry meaning alone: a status is a square-cornered chip with its word, a flag a pill with a dot and its word."]),
    ])


# ---------------------------------------------------------------- foundations
def foundations():
    pg = page("01.1 Colour")
    s = sheet(pg, "01.1", "Colour", "One variable collection, Pernix, with modes light and dark. Every fill, stroke, "
              "text and shadow colour binds to a color/* variable. Never type a hex value into a layer. "
              "Graphite neutrals from Orca, the ink ladder and status washes from Forvox, an iris accent of its own.",
              dark=False)
    groups = [
        ("Surfaces and lines", ["canvas", "surface", "surface-inset", "sunken", "border", "hairline", "control",
                                "fill-hover", "fill-active", "scrim"]),
        ("Ink", ["ink", "ink-2", "ink-3", "ink-disabled", "on-solid"]),
        ("Accent", ["accent-25", "accent-50", "accent-solid", "accent-solid-hover", "accent-ink", "accent-ring"]),
        ("Feedback", ["positive-50", "positive-600", "caution-50", "caution-600", "negative-50", "negative-600",
                      "negative-solid", "negative-solid-hover", "info-50", "info-600"]),
        ("Status (item lifecycle)", [k for k in COLOR if k.startswith("status/")]),
        ("Flags", ["flag/waiting-wash", "flag/waiting-ink"]),
        ("Effects and controls", ["shadow-1", "shadow-2", "shadow-3", "toggle-thumb"]),
    ]
    for gname, toks in groups:
        body = section(s, gname, d="v", gap=0)
        tbl = F(body, "Table", d="v", sh="fill", fill="surface", stroke="border", r=8, clip=True)
        head = F(tbl, "Head", d="h", gap=16, pad=[8, 16, 8, 16], sh="fill", fill="surface-inset",
                 stroke="hairline", sides=[0, 0, 1, 0], cross="center")
        for t, wdt in (("Light", 56), ("Dark", 56), ("Variable", 260), ("Light value", 110), ("Dark value", 110), ("Use", None)):
            T(head, t, "eyebrow-10", "ink-2", w=wdt) if wdt else T(head, t, "eyebrow-10", "ink-2", fill=True)
        for t in toks:
            row = F(tbl, t, d="h", gap=16, pad=[8, 16, 8, 16], sh="fill", stroke="hairline", sides=[0, 0, 1, 0],
                    cross="center")
            R(row, 56, 24, fill=t, r=4, stroke="border", name="Light swatch")
            dk = F(row, "Dark swatch", d="h", w=56, h=24, fill="canvas", r=4)
            cmd("variable.setMode", {"ids": [dk], "collection": "Pernix", "mode": "dark"})
            R(dk, 56, 24, fill=t, r=4, stroke="border", name="Swatch")
            T(row, "color/" + t, "mono-12", "ink", w=260)
            T(row, COLOR[t][0], "mono-12", "ink-2", w=110)
            T(row, COLOR[t][1], "mono-12", "ink-2", w=110)
            T(row, COLOR[t][2], "caption-12", "ink-2", fill=True)
    body = section(s, "Agent identity tiles", d="h", gap=12,
                   note="Each Orca agent gets a tile colour, used only on its letter avatar. claude, opencode and antigravity "
                        "show their logo instead (sheet 03.2), so their colour is a fallback only. Fixed in both modes.")
    for a, hx in AGENT.items():
        f = F(body, a, d="h", gap=8, pad=[6, 10, 6, 6], fill="surface", stroke="border", r=8, cross="center")
        tile = F(f, "Tile", d="h", w=20, h=20, r=5, fill=hx, main="center", cross="center")
        T(tile, a[0].upper(), "micro-11", "#FFFFFF")
        T(f, f"{a}  {hx}", "mono-12", "ink-2")
    notes("Colour", [
        ("Rules", ["Bind every colour to a color/* variable; set a frame's mode to dark to preview dark.",
                   "accent-solid is the only fill for primary actions; accent-ink is the only accent text colour.",
                   "One primary button per view. Accent is for interaction, never for status.",
                   "A wash (*-50, status/*-wash) carries its own *-600 or status/*-ink text. Never put ink on a wash.",
                   "Status and flags never rely on colour alone. A status is a square-cornered chip (or square mark) with its word and no dot. A flag is a pill with a dot, its word and its age.",
                   "ink-3 is for placeholders and chip ages only. Readable meta uses ink-2."]),
        ("Status palette", ["Nine statuses, nine hues, in lifecycle order: Draft grey, Planned slate, Specifying "
                            "orchid, In Progress blue, Code Review amber, QA olive, PR cyan, Done green, Abandoned rose.",
                            "Statuses use filled washes. Flags use outlined chips so the two never read as one."]),
        ("Dark mode", ["Every token has a dark value. Accent text lightens in dark to keep 4.5:1 on surface.",
                       "Shadows deepen in dark; cards stay flat with a border in both modes."]),
    ])

    pg = page("01.2 Type")
    s = sheet(pg, "01.2", "Type", "Inter for UI and Liberation Mono for machine text, both built into FigCraft so "
              "renders match on every machine (the app ships Inter and a system mono). Text styles are named "
              "Pernix/<role>.")
    body = section(s, "Text styles", d="v", gap=0)
    tbl = F(body, "Table", d="v", sh="fill", fill="surface", stroke="border", r=8, clip=True)
    samples = {"mono-12": "it_3f9a01c2d4 · term_8ca9cf · 4e1b9c0", "mono-13": "pernix item move it_3f9a01c2d4 --to qa",
               "eyebrow-10": "In Progress · 5", "micro-11": "Waiting on you · 3h"}
    for st, (fam, sty, size, lh, ls, use) in TYPE.items():
        row = F(tbl, st, d="h", gap=24, pad=[14, 16, 14, 16], sh="fill", stroke="hairline", sides=[0, 0, 1, 0],
                cross="center")
        T(row, "Pernix/" + st, "mono-12", "ink-2", w=170)
        T(row, f"{fam} {sty} {size}/{lh}" + (f" +{ls}" if ls else ""), "caption-12", "ink-2", w=200)
        T(row, samples.get(st, "Board columns move work forward"), st, "ink", w=470)
        T(row, use, "caption-12", "ink-2", fill=True)
    notes("Type", [
        ("Rules", ["Use a Pernix/* text style on every text layer. No local font settings.",
                   "Ids, handles, SHAs, ages, paths and CLI commands are always mono-12.",
                   "Eyebrows are upper case and only label groups: column headers, section heads, table heads.",
                   "Desktop UI text is label-13. Mobile body and list titles step up: touch-16 for input values, "
                   "touch-15-strong for buttons and list titles.",
                   "Titles truncate to two lines on cards and wrap fully on item pages."]),
    ])

    pg = page("01.3 Spacing, radius, elevation")
    s = sheet(pg, "01.3", "Spacing, radius, elevation", "A 4 px grid. Number variables space/* and radius/* in the "
              "Pernix collection. Surfaces are flat with a border; shadows appear only on things that float.")
    body = section(s, "Spacing · space/*", d="h", gap=24, cross="max")
    for n, v in SPACE:
        c = F(body, n, d="v", gap=8, cross="center")
        R(c, 24, v, fill="accent-solid", name="Bar")
        T(c, f"{n}\n{v}", "mono-12", "ink-2", align="center")
    body = section(s, "Radius · radius/*", d="h", gap=24)
    for n, v, use in RADIUS:
        c = F(body, n, d="v", gap=8, w=200)
        R(c, 72, 48, fill="surface", stroke="control", r=min(v, 24), name="Shape")
        T(c, f"{n} · {v if v < 999 else 'full'}", "mono-12", "ink")
        T(c, use, "caption-12", "ink-2", fill=True)
    body = section(s, "Elevation", d="h", gap=40, note="Offsets and blur in px. Colours are the shadow-* variables.")
    for n, use in (("flat", "Cards, columns, tables, inputs: border only."),
                   ("shadow-1", "Card hover, sticky headers. 0 1 3."),
                   ("shadow-2", "Popovers, menus, toasts. 0 4 16."),
                   ("shadow-3", "Dialogs, sheets, a dragged card. 0 12 40.")):
        c = F(body, n, d="v", gap=10, w=220)
        b = F(c, "Surface", w=200, h=96, fill="surface", r=8, stroke="border" if n == "flat" else None,
              shadow=None if n == "flat" else n)
        T(c, n, "mono-12", "ink")
        T(c, use, "caption-12", "ink-2", fill=True)
    body = section(s, "Layout grid", d="h", gap=24)
    for name, spec in (("Desktop ≥ 1024", "Top bar 52. Content padding 24. Board columns 272 min, gap 12, "
                        "scroll horizontally. Item page: main 720 max, side panel 320."),
                       ("Tablet 640–1023", "Top bar 52. Padding 20. Board columns 260, horizontal scroll. "
                        "Item side panel moves under the main column."),
                       ("Mobile < 640", "Header 52, bottom tab bar 56 plus safe area. Padding 16. One column; "
                        "a status switcher replaces side-by-side columns. Touch targets 44.")):
        c = F(body, name, d="v", gap=6, pad=16, w=420, fill="surface", stroke="border", r=8)
        T(c, name, "heading-14")
        T(c, spec, "caption-12", "ink-2", fill=True)
    notes("Spacing, radius, elevation", [
        ("Rules", ["Gaps and padding use space/* only. Inside a control: 8. Between controls: 12. Between sections: 24 "
                   "on desktop, 20 on mobile.",
                   "Cards and columns are flat with a border. Never shadow a resting card.",
                   "Focus is a 1 px accent-solid stroke plus a 3 px accent-ring halo on every focusable control.",
                   "Mobile touch targets are 44 px high even when the visual is smaller."]),
        ("Remote phone access later", ["Layouts stay single-origin and responsive; nothing assumes the Mac's "
                                       "screen size, so a phone over LAN can open the same app later."]),
    ])


# ---------------------------------------------------------------- buttons
BTN_SIZES = {"Sm": (28, 10, "label-13-strong"), "Md": (32, 12, "label-13-strong"), "Touch": (44, 16, "touch-15-strong")}


def button_variant(variant, state, size, label="Save changes"):
    h, px, st = BTN_SIZES[size]
    fill = stroke = None
    ink = "ink"
    if variant == "Primary":
        fill, ink = ("accent-solid-hover" if state == "Hover" else "accent-solid"), "on-solid"
    elif variant == "Secondary":
        fill, stroke = ("fill-hover" if state == "Hover" else "surface"), "control"
    elif variant == "Ghost":
        fill = "fill-hover" if state == "Hover" else None
    elif variant == "Danger":
        fill, ink = ("negative-solid-hover" if state == "Hover" else "negative-solid"), "on-solid"
    if state == "Focus":
        stroke = "accent-solid" if variant in ("Secondary", "Ghost") else stroke
    if state == "Disabled":
        fill, stroke, ink = ("sunken" if variant != "Ghost" else None), None, "ink-disabled"
    b = F(None, f"Variant={variant}, State={state}, Size={size}", d="h", gap=6, pad=[0, px, 0, px], h=h,
          sv="fixed", fill=fill, stroke=stroke, r=6, cross="center", main="center", ring=state == "Focus")
    if state == "Loading":
        sp = F(b, "Spinner", w=14, h=14)
        V(sp, "M12.5 7 A5.5 5.5 0 1 1 7 1.5", ink, sw=1.75, name="Arc")
    t = T(b, label, st, ink)
    c = comp(b)
    tprop(c, "Label", t)
    return c


def buttons():
    pg = page("02.1 Buttons")
    s = sheet(pg, "02.1", "Buttons", "Button · Variant × State × Size. Md 32 is the desktop default, Sm 28 sits in "
              "dense rows and toolbars, Touch 44 is the mobile size. Plus the icon button.")
    body = section(s, "Button · Variant × State × Size", d="v", note="Columns: Default, Hover, Focus, Disabled, "
                   "Loading. Rows: Primary, Secondary, Ghost, Danger, repeated for Md, Sm and Touch.")
    comps = {}
    for size in ("Md", "Sm", "Touch"):
        for variant in ("Primary", "Secondary", "Ghost", "Danger"):
            for state in ("Default", "Hover", "Focus", "Disabled", "Loading"):
                lbl = "Abandon item" if variant == "Danger" else "Save changes"
                comps[(variant, state, size)] = button_variant(variant, state, size, lbl)
    LIB["Button"] = comps
    combine(list(comps.values()), "Button", body, cols=5, gap=20)
    body = section(s, "Icon button · Variant × State × Size", d="v", note="Per row: Ghost then Secondary, each "
                   "Default, Hover, Focus, Disabled. Rows: Md 32, Sm 28, Touch 44. Instance swap Icon takes any "
                   "Icon/* component (more by default).")
    ic = {}
    for size, dim in (("Md", 32), ("Sm", 28), ("Touch", 44)):
        for variant in ("Ghost", "Secondary"):
            for state in ("Default", "Hover", "Focus", "Disabled"):
                fill = "fill-hover" if state == "Hover" else ("surface" if variant == "Secondary" else None)
                stroke = "control" if variant == "Secondary" else None
                if state == "Focus":
                    stroke = "accent-solid"
                if state == "Disabled":
                    fill, stroke = ("sunken" if variant == "Secondary" else None), None
                b = F(None, f"Variant={variant}, State={state}, Size={size}", d="h", w=dim, h=dim, fill=fill,
                      stroke=stroke, r=6, main="center", cross="center", ring=state == "Focus")
                g = I(ICON["more"], b, name="Icon")
                if state == "Disabled":
                    setp(g, opacity=0.45)
                c = comp(b)
                swap(c, "Icon", g)
                ic[(variant, state, size)] = c
    LIB["Icon button"] = ic
    combine(list(ic.values()), "Icon button", body, cols=8, gap=16)
    notes("Buttons", [
        ("Rules", ["One Primary per view: the next forward action for the item or dialog.",
                   "Danger is only for Abandon, Override and Restore sealed version, and always opens a dialog "
                   "with a reason before it acts.",
                   "Labels are verbs in sentence case: Approve design, Start, Request changes.",
                   "Disabled buttons that block a transition carry a tooltip naming the rule (Disabled with reason).",
                   "Loading keeps the label and width; the spinner replaces nothing.",
                   "Mobile uses Touch 44. A dialog footer on mobile stacks full-width buttons, primary on top."]),
        ("Behaviour", ["A UI action is a request to the daemon; the button shows Loading until the daemon answers, "
                       "then the item re-renders from the event stream."]),
    ])


# ---------------------------------------------------------------- fields
def field_shell(size, state, w=280):
    h = 32 if size == "Md" else 44
    fill, stroke = "surface", "control"
    if state == "Hover":
        stroke = "ink-3"
    if state in ("Focus", "Open"):
        stroke = "accent-solid"
    if state == "Error":
        stroke = "negative-600"
    if state == "Disabled":
        fill, stroke = "sunken", None
    if state == "Read-only":
        fill, stroke = "surface-inset", "border"
    return h, fill, stroke


def text_field(state, size, kind="Input"):
    touch = size.startswith("Touch")
    w = 343 if touch else 280
    root = F(None, f"State={state}, Size={size}", d="v", gap=6, w=w)
    lab_ink = "ink-disabled" if state == "Disabled" else "ink"
    lab = T(root, "Title" if kind == "Input" else "Description", "label-13-strong", lab_ink)
    h, fill, stroke = field_shell("Touch" if touch else "Md", state)
    if kind == "Textarea":
        h = {"Md": 96, "Touch": 120, "Tall": 320, "Touch tall": 360}[size]
    fld = F(root, "Field", d="h", gap=8, pad=[0, 10, 0, 10] if kind != "Textarea" else [8, 10, 8, 10], h=h,
            sv="fixed", sh="fill", fill=fill, stroke=stroke, r=6, cross="center" if kind != "Textarea" else "min",
            ring=state == "Focus")
    vst = "touch-16" if touch else "label-13"
    placeholder = state in ("Default", "Hover", "Focus")
    vtxt = {"Input": ("e.g. Watch command with cursor replay", "Watch command with cursor replay"),
            "Textarea": ("Describe the outcome, constraints and how to verify it.",
                         "Agents watch items with `pernix watch`. A restart replays exactly what they missed.")}[kind]
    val = T(fld, vtxt[0] if placeholder else vtxt[1], vst,
            "ink-3" if placeholder else ("ink-disabled" if state == "Disabled" else "ink"), fill=True,
            maxl=1 if kind == "Input" else None)
    if state == "Read-only":
        box = I(ICON["lock"], fld)
    helper = {"Error": ("Title is required.", "negative-600"), "Read-only": ("Locked after Planned.", "ink-2"),
              "Disabled": ("Done items are read-only.", "ink-disabled")}.get(state, ("Up to 120 characters.", "ink-2"))
    if kind == "Textarea" and state not in ("Read-only", "Disabled"):
        helper = ("Add what done looks like.", "negative-600") if state == "Error" else ("Markdown. Preview before saving.", "ink-2")
    hp = T(root, helper[0], "caption-12", helper[1], fill=True)
    c = comp(root)
    tprop(c, "Label", lab)
    tprop(c, "Value", val)
    tprop(c, "Helper", hp)
    return c


def search_field(state, size):
    h = 32 if size == "Md" else 44
    stroke = "accent-solid" if state == "Focus" else "control"
    f = F(None, f"State={state}, Size={size}", d="h", gap=8, pad=[0, 10, 0, 10], w=240 if size == "Md" else 300,
          h=h, fill="surface", stroke=stroke, r=6, cross="center", ring=state == "Focus")
    I(ICON["search"], f)
    v = T(f, "watch" if state == "Filled" else "Search items", "label-13" if size == "Md" else "touch-16",
          "ink" if state == "Filled" else "ink-3", fill=True, maxl=1)
    if state == "Filled":
        I(ICON["close"], f)
    else:
        k = F(f, "Shortcut", d="h", pad=[1, 5, 1, 5], r=3, stroke="border", fill="surface-inset")
        T(k, "/", "mono-12", "ink-2")
        if size == "Touch":
            setp(k, visible=False)
    c = comp(f)
    tprop(c, "Value", v)
    return c


def fields():
    pg = page("02.2 Text fields")
    s = sheet(pg, "02.2", "Text fields", "Input, Textarea and Search · State × Size. Labels sit above fields; a helper "
              "or error line sits below and keeps its height so forms do not jump.")
    states = ("Default", "Hover", "Focus", "Filled", "Error", "Disabled", "Read-only")
    for kind, cols in (("Input", 7), ("Textarea", 7)):
        body = section(s, f"{kind} · State × Size", d="v")
        sizes = ("Md", "Touch") if kind == "Input" else ("Md", "Touch", "Tall", "Touch tall")
        comps = {(st, sz): text_field(st, sz, kind) for sz in sizes for st in states}
        LIB[kind] = comps
        combine(list(comps.values()), kind, body, cols=4 if kind == "Textarea" else 3, gap=24)
    body = section(s, "Search · State × Size", d="v")
    comps = {(st, sz): search_field(st, sz) for sz in ("Md", "Touch") for st in ("Default", "Focus", "Filled")}
    LIB["Search"] = comps
    combine(list(comps.values()), "Search", body, cols=3, gap=24)
    notes("Text fields", [
        ("Rules", ["Every field has a visible label. Placeholder shows an example, never the label.",
                   "Errors appear after blur or submit, in the helper line, in plain words that say how to fix it.",
                   "Read-only means the field is locked by the item's status: lock icon plus a helper naming the "
                   "rule (Locked after Planned). Disabled means the whole form is unavailable.",
                   "Mobile fields are 44 high with 16 px values."]),
        ("Markdown fields", ["Description and thread replies are markdown. The Textarea grows to 12 lines, then "
                             "scrolls. Preview renders with the Markdown styles (sheet 06.3).",
                             "Long documents (charter, Spec docs) use Size Tall on desktop and Touch tall on mobile: "
                             "the editor shows about 14 lines and scrolls inside."]),
        ("Search", ["/ focuses the board search on desktop. Search matches id, title and description."]),
    ])


# ---------------------------------------------------------------- selects, menus
def select_field(state, size, multi=False):
    w = 280 if size == "Md" else 343
    root = F(None, f"State={state}, Size={size}", d="v", gap=6, w=w)
    lab = T(root, "Projects" if multi else "Agent", "label-13-strong", "ink-disabled" if state == "Disabled" else "ink")
    h, fill, stroke = field_shell(size, state)
    fld = F(root, "Field", d="h", gap=6, pad=[0, 8, 0, 10], h=h, sv="fixed", sh="fill", fill=fill, stroke=stroke,
            r=6, cross="center", ring=state == "Open")
    vst = "label-13" if size == "Md" else "touch-16"
    empty = state in ("Default", "Hover") or (state == "Disabled")
    toks = None
    if multi and not empty:
        toks = F(fld, "Tokens", d="h", gap=4, sh="fill", cross="center")
        tz = "Touch" if size == "Touch" else "Md"
        rem = "No" if state == "Read-only" else "Yes"
        I(LIB["Token"][(rem, tz)], toks, {"Token": "pernix-marketplace"})
        I(LIB["Token"][("No", tz)], toks, {"Token": "+2"})
        val = None
    else:
        av = None
        if not multi:
            av = I(LIB["Avatar"][("claude", "Sm")], fld, name="Avatar")
            if empty:
                setp(av, visible=False)
        txt = ("All projects" if multi else "Choose an agent") if empty else "claude"
        val = T(fld, txt, vst, "ink-3" if empty and state != "Disabled" else
                ("ink-disabled" if state == "Disabled" else "ink"), fill=True, maxl=1)
    I(ICON["lock"] if state == "Read-only" else (ICON["chevron-up"] if state == "Open" else ICON["chevron-down"]), fld)
    helper = {"Error": ("opencode has no model sonnet-5.5.", "negative-600"),
              "Read-only": ("Locked while assigned.", "ink-2")}.get(state, ("From the Pernix agent matrix.", "ink-2"))
    if multi and state == "Read-only":
        helper = ("Locked: the item is Done.", "ink-2")
    hp = T(root, helper[0], "caption-12", helper[1], fill=True)
    c = comp(root)
    tprop(c, "Label", lab)
    if val:
        tprop(c, "Value", val)
    tprop(c, "Helper", hp)
    bprop(c, "Show helper", hp, True)
    if toks:
        slot(toks, "Tokens")
    if not multi:
        bprop(c, "Show avatar", av, not empty)
        swap(c, "Avatar", av)
    return c


def token(removable, size):
    f = F(None, f"Removable={removable}, Size={size}", d="h", gap=4,
          pad=[2, 4 if removable == "Yes" else 6, 2, 6] if size == "Md" else [4, 6 if removable == "Yes" else 8, 4, 8],
          r=3, fill="sunken", cross="center")
    t = T(f, "Requirements", "caption-12" if size == "Md" else "label-13", "ink" if removable == "Yes" else "ink-2")
    if removable == "Yes":
        I(ICON["close"], f)
    c = comp(f)
    tprop(c, "Token", t)
    return c


def menu_item(kind, state, size="Md"):
    h = 32 if size == "Md" else 44
    fill = {"Hover": "fill-hover", "Selected": "accent-25"}.get(state)
    f = F(None, f"Kind={kind}, State={state}, Size={size}", d="h", gap=8, pad=[0, 8, 0, 8], w=240 if size == "Md" else 300,
          h=h, fill=fill, r=6, cross="center")
    ink = "ink-disabled" if state == "Disabled" else "ink"
    if kind == "Agent":
        av = I(LIB["Avatar"][("claude", "Sm" if size == "Md" else "Md")], f, name="Avatar")
        if state == "Disabled":
            setp(av, opacity=0.45)
    if kind == "Multi":
        box = F(f, "Checkbox", d="h", w=16, h=16, r=3, main="center", cross="center",
                fill="accent-solid" if state == "Selected" else ("sunken" if state == "Disabled" else "surface"),
                stroke=None if state == "Selected" else "control")
        if state == "Selected":
            V(box, ICONS["check"][0], "on-solid", sw=1.75)
    lab = T(f, "claude" if kind == "Agent" else "pernix-marketplace", "label-13" if size == "Md" else "touch-16", ink,
            fill=True, maxl=1)
    meta = T(f, "4 models" if kind == "Agent" else "12", "mono-12", "ink-disabled" if state == "Disabled" else "ink-2")
    if kind in ("Single", "Agent"):
        chk = I(ICON["check"], f)
        if state != "Selected":
            setp(chk, visible=False)
    c = comp(f)
    tprop(c, "Label", lab)
    tprop(c, "Meta", meta)
    if kind == "Agent":
        swap(c, "Avatar", av)
    return c


def menu_component():
    m = F(None, "Menu", d="v", gap=2, pad=6, w=280, fill="surface", stroke="border", r=12, shadow="shadow-2")
    sf = F(m, "Search", d="h", gap=8, pad=[0, 8, 0, 8], h=32, sv="fixed", sh="fill", stroke="control", r=6,
           cross="center", fill="surface")
    I(ICON["search"], sf)
    st = T(sf, "Filter projects", "label-13", "ink-3", fill=True)
    items = F(m, "Items", d="v", gap=2, sh="fill")
    for lab, meta, state in (("pernix-marketplace", "12", "Selected"), ("claude-marketplace", "21", "Default"),
                             ("forvox-services", "5", "Default")):
        I(LIB["Menu item"][("Multi", state, "Md")], items, {"Label": lab, "Meta": meta}, fillw=True)
    ft = F(m, "Footer", d="h", gap=8, pad=[6, 2, 0, 2], sh="fill", stroke="hairline", sides=[1, 0, 0, 0],
           main="spaceBetween", cross="center")
    I(LIB["Button"][("Ghost", "Default", "Sm")], ft, {"Label": "Clear"})
    I(LIB["Button"][("Secondary", "Default", "Sm")], ft, {"Label": "Done"})
    c = comp(m)
    tprop(c, "Search", st)
    bprop(c, "Show search", sf, True)
    bprop(c, "Show footer", ft, True)
    slot(items, "Items")
    return c


def menu(parent, title=None, items=(), search=True, footer=True, w=264, kind="Multi"):
    m = F(parent, "Menu", d="v", gap=2, pad=6, w=w, fill="surface", stroke="border", r=12, shadow="shadow-2")
    if search:
        sf = F(m, "Search", d="h", gap=8, pad=[0, 8, 0, 8], h=32, sv="fixed", sh="fill", stroke="control", r=6,
               cross="center", fill="surface")
        I(ICON["search"], sf)
        T(sf, f"Filter {title}" if title else "Filter", "label-13", "ink-3", fill=True)
    for lab, meta, st in items:
        p = {"Label": lab, "Meta": meta}
        if kind == "Agent":
            p["Avatar"] = LIB["Avatar"][(lab, "Sm")]
        I(LIB["Menu item"][(kind, st, "Md")], m, p, fillw=True)
    if footer:
        ft = F(m, "Footer", d="h", gap=8, pad=[6, 2, 0, 2], sh="fill", stroke="hairline", sides=[1, 0, 0, 0],
               main="spaceBetween", cross="center")
        I(LIB["Button"][("Ghost", "Default", "Sm")], ft, {"Label": "Clear"})
        I(LIB["Button"][("Secondary", "Default", "Sm")], ft, {"Label": "Done"})
    return m


def selects():
    pg = page("02.3 Selects and menus")
    s = sheet(pg, "02.3", "Selects and menus", "Select and Multi-select · State × Size, the Menu item they open, and "
              "the assembled menu popover. Multi-select shows chosen values as tokens and collapses the rest into +n.")
    states = ("Default", "Hover", "Open", "Filled", "Error", "Disabled", "Read-only")
    # avatars come before the pickers that show them; sheet 03.2 combines them into its Avatar set later
    from sheets_b import avatar
    LIB["Avatar"] = {(k, z): avatar(k, z) for z in ("Sm", "Md")
                     for k in ("claude", "opencode", "antigravity", "Other", "Human", "Unassigned")}
    body = section(s, "Select · State × Size", d="v", note="Show avatar puts the agent's Avatar (instance swap "
                    "Avatar) before the value: used by the Agent and Assignee pickers.")
    comps = {(st, sz): select_field(st, sz) for sz in ("Md", "Touch") for st in states}
    LIB["Select"] = comps
    combine(list(comps.values()), "Select", body, cols=3, gap=24)
    body = section(s, "Token · Removable × Size", d="v", note="One chosen value inside a Multi-select (text "
                    "property Token). Removable No is the read-only token and the +n overflow token.")
    LIB["Token"] = {(rm, sz): token(rm, sz) for sz in ("Md", "Touch") for rm in ("Yes", "No")}
    combine(list(LIB["Token"].values()), "Token", body, cols=4, gap=16)
    body = section(s, "Multi-select · State × Size", d="v", note="Filled, Open and Read-only take Token instances "
                    "in the Tokens slot. Read-only shows the set without remove buttons, behind a lock.")
    comps = {(st, sz): select_field(st, sz, True) for sz in ("Md", "Touch")
             for st in ("Default", "Open", "Filled", "Disabled", "Read-only")}
    LIB["Multi-select"] = comps
    combine(list(comps.values()), "Multi-select", body, cols=3, gap=24)
    body = section(s, "Menu item · Kind × State × Size", d="v", note="Kind Agent leads with the agent's Avatar "
                    "(instance swap Avatar) and names the agent; Meta counts its models.")
    comps = {(k, st, sz): menu_item(k, st, sz) for sz in ("Md", "Touch") for k in ("Single", "Multi", "Agent")
             for st in ("Default", "Hover", "Selected", "Disabled")}
    LIB["Menu item"] = comps
    combine(list(comps.values()), "Menu item", body, cols=4, gap=12)
    body = section(s, "Menu", d="h", gap=48, note="The popover every select, filter and More button opens on "
                    "desktop. Text property Search; slot Items takes Menu items; booleans Show search (lists over 7 "
                    "options) and Show footer (multi menus, which apply on Done).")
    LIB["Menu"] = menu_component()
    cmd("node.reparent", {"ids": [LIB["Menu"]], "parent": body})
    body = section(s, "Assembled · select open, multi-select open", d="h", gap=48)
    a = F(body, "Select open", d="v", gap=4)
    I(LIB["Select"][("Open", "Md")], a, {"Value": "claude", "Helper": "From the Pernix agent matrix."})
    menu(a, None, [("claude", "4 models", "Selected"), ("opencode", "3 models", "Default"),
                   ("antigravity", "2 models", "Hover")], search=False, footer=False,
         w=280, kind="Agent")
    b = F(body, "Multi-select open", d="v", gap=4)
    I(LIB["Multi-select"][("Open", "Md")], b)
    menu(b, "projects", [("pernix-marketplace", "12", "Selected"), ("claude-marketplace", "21", "Selected"),
                         ("forvox-services", "5", "Selected"), ("orca-dashboard", "0", "Disabled")], w=280)
    notes("Selects and menus", [
        ("Rules", ["Select for one value from a closed list (agent, model, effort, gate point).",
                   "Multi-select for filters and the Auto Approve set. Tokens show in order chosen; overflow is +n.",
                   "Menus with more than 7 options get a filter field at the top.",
                   "Multi menus apply on Done; Clear empties the set. Single menus apply on click and close.",
                   "Options that exist but cannot be chosen show Disabled with a reason in the Meta slot or a tooltip.",
                   "Agent and Assignee pickers show the agent's Avatar: its logo for claude, opencode and antigravity, "
                   "its initial otherwise. The Agent picker keeps the agent's name, because the name is the value; "
                   "the model is its own field.",
                   "Model options depend on the chosen agent; changing the agent clears an incompatible model and "
                   "shows the error helper until a model is chosen.",
                   "Mobile opens every select and menu as a bottom sheet (sheet 07.2), never a floating popover."]),
    ])


# ---------------------------------------------------------------- checkbox, radio, toggle
def choice_controls():
    pg = page("02.4 Choice controls")
    s = sheet(pg, "02.4", "Choice controls", "Checkbox, Radio and Toggle · Value × State, plus the toggle row used for "
              "item settings such as Auto Merge.")
    body = section(s, "Checkbox · Value × State", d="v")
    comps = {}
    for state in ("Default", "Focus", "Disabled"):
        for val in ("Off", "On", "Mixed"):
            f = F(None, f"Value={val}, State={state}", d="h", gap=8, cross="center")
            on = val != "Off"
            box = F(f, "Box", d="h", w=16, h=16, r=3, main="center", cross="center",
                    fill=("ink-disabled" if state == "Disabled" else "accent-solid") if on else
                    ("sunken" if state == "Disabled" else "surface"),
                    stroke=None if on else ("border" if state == "Disabled" else "control"), ring=state == "Focus")
            if val == "On":
                V(box, ICONS["check"][0], "on-solid", sw=1.75)
            if val == "Mixed":
                V(box, "M4.5 8 L11.5 8", "on-solid", sw=1.75)
            t = T(f, "Code Review", "label-13", "ink-disabled" if state == "Disabled" else "ink")
            c = comp(f)
            tprop(c, "Label", t)
            comps[(val, state)] = c
    LIB["Checkbox"] = comps
    combine(list(comps.values()), "Checkbox", body, cols=3, gap=24)
    body = section(s, "Radio · Value × State", d="v")
    comps = {}
    for state in ("Default", "Focus", "Disabled"):
        for val in ("Off", "On"):
            f = F(None, f"Value={val}, State={state}", d="h", gap=8, cross="center")
            on = val == "On"
            box = F(f, "Circle", d="h", w=16, h=16, r=999, main="center", cross="center",
                    fill=("ink-disabled" if state == "Disabled" else "accent-solid") if on else
                    ("sunken" if state == "Disabled" else "surface"),
                    stroke=None if on else "control", ring=state == "Focus")
            if on:
                dot(box, "on-solid", 6)
            t = T(f, "Planned", "label-13", "ink-disabled" if state == "Disabled" else "ink")
            c = comp(f)
            tprop(c, "Label", t)
            comps[(val, state)] = c
    LIB["Radio"] = comps
    combine(list(comps.values()), "Radio", body, cols=2, gap=24)
    body = section(s, "Toggle · Value × State × Size", d="v")
    comps = {}
    for size, (tw, th, k) in (("Md", (28, 16, 12)), ("Touch", (44, 26, 22))):
        for state in ("Default", "Focus", "Disabled"):
            for val in ("Off", "On"):
                on = val == "On"
                trk = F(None, f"Value={val}, State={state}, Size={size}", d="h", w=tw, h=th, r=999, pad=2,
                        main="max" if on else "min", cross="center",
                        fill=("accent-solid" if on else "control") if state != "Disabled" else
                        ("ink-disabled" if on else "sunken"), ring=state == "Focus")
                kn = cmd("node.create", {"type": "ellipse", "x": 0, "y": 0, "width": k, "height": k, "parent": trk,
                                         "name": "Thumb", "props": {"fill": col("toggle-thumb")}})
                bind(kn, "fill", "toggle-thumb")
                comps[(val, state, size)] = comp(trk)
    LIB["Toggle"] = comps
    combine(list(comps.values()), "Toggle", body, cols=6, gap=24)
    body = section(s, "Toggle row · State", d="v", note="Item settings: label, one line of behaviour, the toggle. "
                    "The label states the behaviour, never an internal flag name.")
    comps = {}
    for state, val, desc in (("Default", "Off", "The foreman asks you before it merges this item's PR."),
                             ("Default", "On", "The foreman merges once CI is green and QA passed."),
                             ("Locked", "On", "Only you can change this. Shown to agents as read-only.")):
        f = F(None, f"State={state}, Value={val}", d="h", gap=16, pad=[12, 0, 12, 0], w=420, cross="center")
        tx = F(f, "Text", d="v", gap=2, sh="fill")
        lab = T(tx, "Auto Merge", "label-13-strong", "ink")
        ds = T(tx, desc, "caption-12", "ink-2", fill=True)
        I(LIB["Toggle"][(val, "Disabled" if state == "Locked" else "Default", "Md")], f)
        c = comp(f)
        tprop(c, "Label", lab)
        tprop(c, "Description", ds)
        comps[(state, val)] = c
    LIB["Toggle row"] = comps
    combine(list(comps.values()), "Toggle row", body, cols=3, gap=24)
    body = section(s, "Field group · Direction", d="v", note="A label over a set of controls (radios, checkboxes, "
                    "filter chips, two selects side by side), with an optional helper line. Slot Options; text "
                    "properties Group and Note (named apart from the Label of the controls inside); booleans Show label and Show helper. Row wraps.")
    fg = {}
    for dr in ("Row", "Column"):
        f = F(None, f"Direction={dr}", d="v", gap=8, w=420)
        lab = T(f, "Type", "label-13-strong", "ink")
        opts = F(f, "Options", d="h" if dr == "Row" else "v", gap=20 if dr == "Row" else 8, sh="fill",
                 wrap=dr == "Row", cgap=8 if dr == "Row" else None)
        for v, t in (("On", "One-Off"), ("Off", "Spec")):
            I(LIB["Radio"][(v, "Default")], opts, {"Label": t})
        hp = T(f, "Spec items get Requirements, Design and Tasks to approve.", "caption-12", "ink-2", fill=True)
        c = comp(f)
        tprop(c, "Group", lab)
        tprop(c, "Note", hp)
        bprop(c, "Show label", lab, True)
        bprop(c, "Show helper", hp, True)
        slot(opts, "Options")
        fg[dr] = c
    LIB["Field group"] = fg
    combine(list(fg.values()), "Field group", body, cols=2, gap=24)
    notes("Choice controls", [
        ("Rules", ["Checkbox for independent options (skips: Code Review, QA, PR). Mixed only for a parent of a set.",
                   "Radio for 2–4 exclusive options shown at once (initial status Draft or Planned).",
                   "Toggle for an item setting that takes effect immediately (Auto Merge). It never needs a Save.",
                   "A setting only the human may change renders Locked for agents' views and in sealed items."]),
        ("Spec items", ["Auto Approve is a multi-select chip group (Requirements, Design, Tasks) beside the Auto "
                        "Merge toggle row. Both are human-only. Both are read-only once the item is Done."]),
    ])


def build():
    foundations()
    icon_sheet()
    buttons()
    fields()
    selects()
    choice_controls()
