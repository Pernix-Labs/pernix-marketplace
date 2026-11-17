"""Pages: 06.4 Markdown editor (editor, toolbar, image uploads, posted images) and 06.5 Annotation (annotated doc
lines, note cards, the request-changes bar). Built by sheets_c: the editor before the Thread page, whose composer
uses it, and annotation after the Markdown page."""
import os

from core import *  # noqa: F403
from sheets_a import ICON, LIB, page, sheet, section, notes

ASSETS = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets")
SAMPLE = os.path.join(ASSETS, "samples", "screenshot.png")

SRC = ("Keep the cursor **per handle**, not per terminal.\n\n- Terminals churn after an Orca restart.\n"
       "- `pernix watch` re-resolves the handle.")
SRC_TALL = ("pernix watch prints **one line per change** made by someone else.\n\n## Acceptance\n\n"
            "- A daemon restart replays exactly what each watcher missed.\n- Changes made by the watcher's own handle "
            "are not printed.\n- [ ] Heartbeats never wake anyone.\n\nSee `docs/watch.md` and it_92fd3a6b18.")
UPLOADING = "\n\n![screenshot.png](uploading…)"
TOOLS_MD = ("heading", "bold", "italic", "link", "code", "list", "task", "quote")
TOOLS_SM = ("bold", "link", "code", "list")
TOOLS_TOUCH = ("bold", "list", "link")


def image(parent, w, h, r=0, name="Image"):
    """A sample screenshot (design/assets/samples) cropped into a w x h box."""
    f = F(parent, name, w=w, h=h, r=r, clip=True, stroke="border")
    cmd("image.place", {"path": SAMPLE, "x": 0, "y": 0, "width": w, "height": h, "parent": f, "mode": "fill"})
    return f


# ---------------------------------------------------------------- 06.4 editor parts
def toolbar(mode, size):
    touch = size == "Touch"
    f = F(None, f"Mode={mode}, Size={size}", d="h", gap=2, pad=[4, 6, 4, 6] if not touch else [2, 4, 2, 6],
          w={"Md": 560, "Sm": 312, "Touch": 343}[size], fill="surface-inset", stroke="hairline", sides=[0, 0, 1, 0], cross="center")
    I(LIB["Segmented"][(("Write", "Preview"), mode)], f)
    if not touch:
        F(f, "Divider", w=1, h=20, fill="hairline")
    ist = "Disabled" if mode == "Preview" else "Default"
    z = "Touch" if touch else "Sm"
    tools = F(f, "Format", d="h", gap=0, cross="center")
    for t in {"Md": TOOLS_MD, "Sm": TOOLS_SM, "Touch": TOOLS_TOUCH}[size]:
        I(LIB["Icon button"][("Ghost", ist, z)], tools, {"Icon": ICON[t]}, name=t)
    F(f, "Spacer", d="h", sh="fill", h=1)
    I(LIB["Icon button"][("Ghost", ist, z)], f, {"Icon": ICON["image"]}, name="Attach image")
    return comp(f)


def upload(state, size):
    touch = size == "Touch"
    f = F(None, f"State={state}, Size={size}", d="h", gap=8, pad=[6, 6, 6, 6], w=280 if not touch else 311,
          fill="surface" if state != "Failed" else "negative-50", stroke="border" if state != "Failed" else
          "negative-600", r=6, cross="center")
    if state == "Failed":
        th = F(f, "Thumb", d="h", w=32, h=32, r=4, fill="surface", main="center", cross="center")
        I(ICON["alert"], th)
    else:
        th = image(f, 32, 32, 4, "Thumb")
        if state == "Uploading":
            setp(th, opacity=0.5)
    tx = F(f, "Text", d="v", gap=4, sh="fill")
    nm = T(tx, "screenshot.png", "mono-12", "ink", fill=True, maxl=1)
    meta = None
    if state == "Uploading":
        bar = F(tx, "Progress", d="h", h=4, sh="fill", fill="sunken", r=999, clip=True)
        R(bar, 100, 4, fill="accent-solid", r=999, name="Done")
        meta = T(tx, "Uploading · 64% of 184 KB", "caption-12", "ink-2", fill=True, maxl=1)
    elif state == "Uploaded":
        meta = T(tx, "184 KB · attached", "caption-12", "ink-2", fill=True, maxl=1)
    else:
        meta = T(tx, "12.4 MB · limit is 10 MB", "caption-12", "negative-600", fill=True, maxl=1)
    z = "Touch" if touch else "Sm"
    if state == "Failed":
        I(LIB["Icon button"][("Ghost", "Default", z)], f, {"Icon": ICON["refresh"]}, name="Retry")
    I(LIB["Icon button"][("Ghost", "Default", z)], f, {"Icon": ICON["close"]},
      name="Cancel" if state == "Uploading" else "Remove")
    c = comp(f)
    tprop(c, "Name", nm)
    tprop(c, "Meta", meta)
    return c


def thumb(size):
    """An image posted with a message: under the post, and in the item's Attachments."""
    if size == "Row":
        f = F(None, "Size=Row", w=32, h=32)
        image(f, 32, 32, 4)
        return comp(f)
    f = F(None, f"Size={size}", d="v", gap=4, w=240 if size == "Post" else 160)
    image(f, 240 if size == "Post" else 160, 140 if size == "Post" else 96, 6)
    cap = T(f, "screenshot.png · 184 KB", "caption-12", "ink-2", fill=True, maxl=1)
    c = comp(f)
    tprop(c, "Caption", cap)
    return c


def rendered(parent, touch, value=None):
    """Preview: the draft rendered with the Markdown styles (sheet 06.3)."""
    p = T(parent, value or "Keep the cursor per handle, not per terminal.", "body-14", "ink", fill=True)
    lst = F(parent, "List", d="v", gap=4, pad=[0, 0, 0, 4], sh="fill")
    T(lst, "•  Terminals churn after an Orca restart.", "body-14", "ink", fill=True)
    li = F(lst, "Item", d="h", gap=4, sh="fill", wrap=True, cgap=4, cross="center")
    T(li, "•  ", "body-14", "ink")
    ic = F(li, "Inline code", d="h", pad=[1, 5, 1, 5], r=3, fill="sunken")
    T(ic, "pernix watch", "mono-12", "ink")
    T(li, "re-resolves the handle.", "body-14", "ink")
    return p


def editor_box(parent, state, size, h, value=SRC, placeholder="Write in markdown…", narrow=False):
    """Toolbar, body and attachment strip of every markdown field. Returns (box, body text, attachments frame).
    narrow: a desktop field under 400 wide (an annotation note) takes the Sm toolbar."""
    touch = size in ("Touch", "Touch tall")
    stroke = {"Focus": "accent-solid", "Uploading": "accent-solid", "Error": "negative-600",
              "Disabled": None}.get(state, "control")
    box = F(parent, "Editor", d="v", sh="fill", fill="sunken" if state == "Disabled" else "surface", stroke=stroke,
            r=6, clip=True, ring=state in ("Focus", "Uploading"))
    tb = I(LIB["Markdown toolbar"][("Preview" if state == "Preview" else "Write",
                                    "Touch" if touch else ("Sm" if narrow else "Md"))], box,
           fillw=True, name="Toolbar")
    if state == "Disabled":
        setp(tb, opacity=0.5)
    body = F(box, "Body", d="v", gap=10, pad=[10, 12, 10, 12], h=h, sv="fixed", sh="fill", clip=True)  # scrolls
    if state == "Preview":
        t = rendered(body, touch, value.split("\n")[0].replace("**", "") if value else None)
    else:
        empty = state in ("Default", "Error")
        txt = placeholder if empty else value + (UPLOADING if state == "Uploading" else "")
        t = T(body, txt, "touch-16" if touch else "label-13",
              "ink-3" if empty else ("ink-disabled" if state == "Disabled" else "ink"), fill=True)
    att = F(box, "Attachments", d="h", gap=6, pad=[0, 10, 10, 10], sh="fill", wrap=True, cgap=6)
    st = {"Uploading": "Uploading", "Upload failed": "Failed"}.get(state, "Uploaded")
    I(LIB["Image upload"][(st, "Touch" if touch else "Md")], att)
    return box, t, att


EDITOR_H = {"Md": 120, "Touch": 176, "Tall": 300, "Touch tall": 360}
EDITOR_STATES = ("Default", "Focus", "Filled", "Preview", "Uploading", "Upload failed", "Error", "Disabled")


def markdown_editor(state, size):
    touch = size.startswith("Touch")
    tall = size.endswith("all")
    root = F(None, f"State={state}, Size={size}", d="v", gap=6, w=343 if touch else 560)
    lab = T(root, "Description", "label-13-strong", "ink-disabled" if state == "Disabled" else "ink")
    box, val, att = editor_box(root, state, size, EDITOR_H[size], SRC_TALL if tall else SRC,
                               "Describe the outcome, constraints and how to verify it." if tall else
                               "Write in markdown…")
    helper = {"Error": ("Add what done looks like.", "negative-600"),
              "Upload failed": ("screenshot.png was not attached. Images up to 10 MB.", "negative-600"),
              "Disabled": ("Done items are read-only.", "ink-disabled")}.get(
        state, ("Markdown. Paste, drop or attach images up to 10 MB.", "ink-2"))
    hp = T(root, helper[0], "caption-12", helper[1], fill=True)
    c = comp(root)
    tprop(c, "Label", lab)
    tprop(c, "Value", val)
    tprop(c, "Helper", hp)
    bprop(c, "Show label", lab, True)
    bprop(c, "Show attachments", att, state in ("Uploading", "Upload failed"))
    slot(att, "Attachments")
    return c


def editor():
    """06.4: built before 06.2 (the composer uses it); sheets_c moves the page after 06.3."""
    pg = page("06.4 Markdown editor")
    s = sheet(pg, "06.4", "Markdown editor", w=2560, desc="Every description, comment, thread reply and annotation note "
              "is written in markdown, in the UI and from the CLI. One editor pattern everywhere: a toolbar with "
              "Write | Preview and formatting, the markdown source while writing, the rendered result in Preview, "
              "and images attached by button, paste or drop.")
    body = section(s, "Markdown toolbar · Mode × Size", d="v", note="Write | Preview, then formatting (heading, bold, "
                    "italic, link, code, list, task, quote) and Attach image. Formatting wraps the selection in "
                    "markdown syntax; it is disabled in Preview. Sm (narrow desktop fields such as an annotation note) keeps bold, "
                    "link, code and list. Touch keeps bold, list, link and the image button; "
                    "every other format is typed as markdown.")
    LIB["Markdown toolbar"] = {(m, z): toolbar(m, z) for z in ("Md", "Sm", "Touch") for m in ("Write", "Preview")}
    combine(list(LIB["Markdown toolbar"].values()), "Markdown toolbar", body, cols=2, gap=24)
    body = section(s, "Image upload · State × Size", d="v", note="One image in the editor's attachment strip. Text "
                    "properties Name and Meta. Uploading shows progress and Cancel; Uploaded can be removed until "
                    "the message is sent; Failed says why and offers Retry.")
    LIB["Image upload"] = {(st, z): upload(st, z) for z in ("Md", "Touch") for st in ("Uploading", "Uploaded", "Failed")}
    combine(list(LIB["Image upload"].values()), "Image upload", body, cols=3, gap=16)
    body = section(s, "Image thumb · Size", d="v", note="A posted image. Post sits under the message that posted "
                    "it (text property Caption); Grid is the Attachments panel tile; Row leads an attachment row. "
                    "Clicking opens the image full size.")
    LIB["Image thumb"] = {z: thumb(z) for z in ("Post", "Grid", "Row")}
    combine(list(LIB["Image thumb"].values()), "Image thumb", body, cols=3, gap=24)
    body = section(s, "Markdown editor · State × Size", d="v", note="Replaces the Textarea for descriptions, "
                    "comments, replies and notes. Text properties Label, Value, Helper; booleans Show label and Show "
                    "attachments; slot Attachments takes Image upload instances. Rows: Md (comment, 120), Touch "
                    "(140), Tall (description, 300), Touch tall (340). Columns: Default, Focus, Filled, Preview, "
                    "Uploading, Upload failed, Error, Disabled.")
    LIB["Markdown editor"] = {(st, z): markdown_editor(st, z) for z in EDITOR_H for st in EDITOR_STATES}
    combine(list(LIB["Markdown editor"].values()), "Markdown editor", body, cols=4, gap=24)
    notes("Markdown editor", [
        ("One pattern", ["Descriptions, thread posts, replies and annotation notes all use this editor. The Textarea "
                         "stays only for plain reasons (abandon, override), which are never rendered.",
                         "Write shows the markdown source, so what you type is what the CLI stores. Preview renders it "
                         "with the Markdown styles (06.3), exactly as readers will see it.",
                         "The CLI takes the same markdown: pernix item edit --description-file, pernix thread reply "
                         "--body-file, and --attach <path> for images."]),
        ("Formatting", ["Toolbar buttons wrap the selection in markdown and keep the source visible. Shortcuts: "
                        "Cmd+B bold, Cmd+I italic, Cmd+K link, Cmd+E code, Cmd+Shift+P toggles Preview.",
                        "Item ids typed in the source become Item cites when rendered."]),
        ("Images", ["Attach image, paste (Cmd+V) or drop adds an image. Upload starts at once: the image shows in "
                    "the strip with progress, and the source gains ![name](uploading…) at the cursor, replaced by the "
                    "stored path when the upload ends.",
                    "Send and Save wait for running uploads. A failed upload keeps the text, removes the image line "
                    "and offers Retry. Limit 10 MB per image; PNG, JPG, GIF, WebP.",
                    "A posted image shows under its message (Image thumb Post) and in the item's Attachments, "
                    "which names the message it came from."]),
        ("Mobile", ["Touch sizes, 16 px source text. The toolbar keeps bold, list, link and Attach image; Attach "
                    "image opens the photo picker or camera."]),
    ])
    return pg


def composer_box(parent, state, size, h):
    """The reply composer's editor: same toolbar, body and strip as the Markdown editor."""
    return editor_box(parent, {"Default": "Default", "Focus": "Focus", "Preview": "Preview", "Uploading": "Uploading",
                               "Upload failed": "Upload failed"}[state], "Touch" if size == "Mobile" else "Md", h,
                      "Keep the cursor **per handle**.", "Reply in thread…")


# ---------------------------------------------------------------- 06.5 annotation
LINE_STYLE = {"Body": ("body-14", "ink"), "Heading": ("md-h2", "ink"), "Bullet": ("body-14", "ink"),
              "Code": ("mono-13", "ink")}
LINE_TEXT = {"Body": "Each watcher keeps a durable cursor in ~/.pernix/state.db. Events coalesce per item.",
             "Heading": "Cursor and replay", "Bullet": "•  Heartbeats never wake anyone.",
             "Code": "$ pernix watch --item it_c41d9e2b07"}


def doc_line(style, state, size):
    """One rendered block of a markdown file with its source line numbers in the gutter."""
    mob = size == "Mobile"
    fill = {"Highlighted": "highlight", "Active": "highlight-active", "Selecting": "selection"}.get(state)
    f = F(None, f"Style={style}, State={state}, Size={size}", d="h", gap=8 if not mob else 6, w=361 if mob else 760,
          cross="min")
    gut = F(f, "Gutter", d="h", gap=4, w=44 if not mob else 34, main="max", cross="center", pad=[3, 0, 0, 0])
    mk = F(gut, "Marker", d="h", w=16, h=16, r=999, fill="accent-solid" if state == "Active" else "ink-2",
           main="center", cross="center")
    m = T(mk, "1", "micro-11", "on-solid" if state == "Active" else "surface", align="center")
    ln = T(gut, "14", "mono-12", "ink-2" if fill else "ink-3", align="right")
    if state not in ("Highlighted", "Active"):
        setp(mk, visible=False)
    st, ink = LINE_STYLE[style]
    box = F(f, "Content", d="v", pad=[2, 6, 2, 6], sh="fill", r=4, fill=fill or ("surface-inset" if style == "Code" else None))
    if style == "Code" and fill:
        setp(box, padding=[2, 6, 2, 6])
    t = T(box, LINE_TEXT[style], st, ink, fill=True)
    c = comp(f)
    tprop(c, "Lines", ln)
    tprop(c, "Text", t)
    tprop(c, "Marker", m)
    return c


NOTE_STATES = ("Default", "Active", "New", "Editing", "Sent", "Read-only")


def note_card(state, size):
    mob = size == "Mobile"
    f = F(None, f"State={state}, Size={size}", d="v", gap=8, pad=12, w=361 if mob else 336,
          fill="accent-25" if state in ("Active", "Editing", "New") else "surface",
          stroke="accent-solid" if state in ("Active", "Editing", "New") else "border", r=8)
    hd = F(f, "Header", d="h", gap=8, sh="fill", cross="center")
    mk = F(hd, "Marker", d="h", w=18, h=18, r=999, fill="accent-solid" if state != "Read-only" else "ink-2",
           main="center", cross="center")
    m = T(mk, "1", "micro-11", "on-solid" if state != "Read-only" else "surface", align="center")
    ln = T(hd, "Lines 14–16", "mono-12", "ink-2")
    F(hd, "Spacer", d="h", sh="fill", h=1)
    z = "Touch" if mob else "Sm"
    if state in ("Default", "Active"):
        I(LIB["Icon button"][("Ghost", "Default", z)], hd, {"Icon": ICON["edit"]}, name="Edit")
        I(LIB["Icon button"][("Ghost", "Default", z)], hd, {"Icon": ICON["trash"]}, name="Delete")
    sent = None
    if state == "Sent":
        sent = T(hd, "Sent 14:20", "caption-12", "positive-600")
    q = F(f, "Excerpt", d="h", gap=8, sh="fill")
    R(q, 3, 32, fill="highlight-active", name="Bar")
    ex = T(q, "Each watcher keeps a durable cursor in ~/.pernix/state.db. Events coalesce per item.", "caption-12",
           "ink-2", fill=True, maxl=2)
    note = None
    if state in ("New", "Editing"):
        box, note, att = editor_box(f, "Focus" if state == "Editing" else "Default", "Touch" if mob else "Md",
                                    96 if not mob else 104, "Keep the cursor **per handle**, not per terminal.",
                                    "What should change here?", narrow=not mob)
        setp(att, visible=False)
        act = F(f, "Actions", d="h", gap=8, sh="fill", main="max")
        I(LIB["Button"][("Ghost", "Default", z)], act, {"Label": "Cancel"})
        I(LIB["Button"][("Primary", "Default" if state == "Editing" else "Disabled", z)], act,
          {"Label": "Save note" if state == "Editing" else "Add note"})
    else:
        note = T(f, "Keep the cursor per handle, not per terminal. Terminals churn after an Orca restart.",
                 "body-14", "ink", fill=True)
    meta = T(f, "You · 14:12", "caption-12", "ink-2")
    c = comp(f)
    tprop(c, "Marker", m)
    tprop(c, "Lines", ln)
    tprop(c, "Excerpt", ex)
    if state not in ("New", "Editing"):
        tprop(c, "Note", note)
    else:
        tprop(c, "Draft", note)
    tprop(c, "Meta", meta)
    if sent:
        tprop(c, "Sent", sent)
    return c


CMD = "pernix item notes it_c41d9e2b07 design.md"
SEND_STATES = ("Empty", "Ready", "Sending", "Sent", "Read-only")


def send_bar(state, size):
    """Request changes: sends every note in one request and notifies the agents watching the item."""
    mob = size == "Mobile"
    f = F(None, f"State={state}, Size={size}", d="v", gap=10, pad=[12, 16, 12, 16] if mob else 16,
          w=393 if mob else 336, fill="surface", stroke="border" if not mob else "hairline",
          sides=[1, 0, 0, 0] if mob else None, r=None if mob else 8)
    cnt = None
    if state == "Read-only":
        r = F(f, "Sealed", d="h", gap=8, sh="fill", cross="center")
        I(ICON["lock"], r)
        T(r, "This item is Done. Notes are read-only and stay as the record.", "caption-12", "ink-2", fill=True)
        return comp(f)
    if state == "Sent":
        r = F(f, "Sent", d="h", gap=8, sh="fill", cross="center")
        I(ICON["check"], r)
        cnt = T(r, "Changes requested with 3 notes · 14:20", "label-13-strong", "positive-600", fill=True)
    if not mob or state == "Sent":
        tx = F(f, "Explain", d="v", gap=6, sh="fill")
        T(tx, ("claude and the foreman were notified. They read the notes with:" if state == "Sent" else
               "Agents watching it_c41d9e2b07 are notified with the command that reads these notes:"),
          "caption-12", "ink-2", fill=True)
        cb = F(tx, "Command", d="h", pad=[4, 8, 4, 8], r=4, fill="sunken", sh="fill")
        cm = T(cb, CMD, "mono-12", "ink", fill=True)
        T(tx, "Its output lists each note with the line numbers you highlighted.", "caption-12", "ink-2", fill=True)
    if state == "Sent":
        c = comp(f)
        tprop(c, "Summary", cnt)
        tprop(c, "Command", cm)
        return c
    row = F(f, "Action", d="h" if mob else "v", gap=10, sh="fill", cross="center" if mob else "min")
    if mob:
        cnt = T(row, {"Empty": "No notes yet", "Ready": "3 notes", "Sending": "3 notes"}[state], "label-13-strong",
                "ink" if state != "Empty" else "ink-2", fill=True)
    bst = {"Empty": "Disabled", "Ready": "Default", "Sending": "Loading"}[state]
    b = I(LIB["Button"][("Primary", bst, "Touch" if mob else "Md")], row,
          {"Label": "Request changes · 3 notes" if state != "Empty" and not mob else "Request changes"},
          fillw=not mob)
    if not mob and state == "Empty":
        T(row, "Highlight a passage and add a note first.", "caption-12", "ink-2", fill=True)
    c = comp(f)
    if cnt:
        tprop(c, "Summary", cnt)
    if not mob:
        tprop(c, "Command", cm)
    return c


def selection_bar(size):
    mob = size == "Mobile"
    f = F(None, f"Size={size}", d="h", gap=10, pad=[6, 6, 6, 10] if not mob else [10, 16, 10, 16],
          w=393 if mob else None, fill="surface", stroke="border" if not mob else "hairline",
          sides=[1, 0, 0, 0] if mob else None, r=None if mob else 8, shadow="shadow-2" if not mob else None,
          cross="center")
    I(ICON["note"], f)
    ln = T(f, "Lines 14–16 selected", "label-13" if not mob else "label-13-strong", "ink", fill=mob)
    I(LIB["Button"][("Primary", "Default", "Touch" if mob else "Sm")], f, {"Label": "Add note"})
    c = comp(f)
    tprop(c, "Lines", ln)
    return c


def annotation():
    pg = page("06.5 Annotation")
    s = sheet(pg, "06.5", "Annotation", w=3400, desc="Clicking a markdown attachment (Requirements, Design, Tasks or any "
              ".md file) opens it rendered, for annotation. You highlight a passage, leave a note on it, and send "
              "every note with Request changes. Notes are anchored to the source lines the passage covers.")
    body = section(s, "Doc line · Style × State × Size", d="v", note="One rendered block with its source line "
                    "numbers in the gutter. Text properties Lines, Text, Marker. Highlighted carries a note "
                    "(marker number); Active is the note in focus; Selecting is the passage being selected before "
                    "Add note. A highlight always covers whole source lines.")
    LIB["Doc line"] = {(st_, s_, z): doc_line(st_, s_, z) for z in ("Desktop", "Mobile") for st_ in LINE_STYLE
                       for s_ in ("Default", "Highlighted", "Active", "Selecting")}
    combine(list(LIB["Doc line"].values()), "Doc line", body, cols=4, gap=16)
    body = section(s, "Selection bar · Size", d="h", gap=24, note="Appears when a selection ends: the lines it covers "
                    "and Add note. Desktop floats under the selection; Mobile docks at the bottom.")
    LIB["Selection bar"] = {z: selection_bar(z) for z in ("Desktop", "Mobile")}
    combine(list(LIB["Selection bar"].values()), "Selection bar", body, cols=2, gap=24)
    body = section(s, "Note card · State × Size", d="v", note="Text properties Marker, Lines, Excerpt, Note (or "
                    "Draft while writing), Meta. Default and Active offer Edit and Delete; New and Editing hold a "
                    "markdown editor; Sent and Read-only are the record.")
    LIB["Note card"] = {(st, z): note_card(st, z) for z in ("Desktop", "Mobile") for st in NOTE_STATES}
    combine(list(LIB["Note card"].values()), "Note card", body, cols=6, gap=16)
    body = section(s, "Request changes bar · State × Size", d="v", note="Closes the notes list. It names the command "
                    "agents use to read the notes (text property Command). Empty disables the action until a note "
                    "exists; Sending waits for the daemon; Sent confirms who was notified; Read-only on Done items.")
    LIB["Request changes bar"] = {(st, z): send_bar(st, z) for z in ("Desktop", "Mobile") for st in SEND_STATES}
    combine(list(LIB["Request changes bar"].values()), "Request changes bar", body, cols=5, gap=16)
    notes("Annotation", [
        ("Where it opens", ["Clicking any markdown attachment opens this view: Requirements, Design and Tasks of a "
                            "Spec item, and any .md file in Attachments. Images open full size instead.",
                            "For Spec docs this is the only way to request changes: Request changes on the doc "
                            "header opens the view, and the notes are the reason. Approve stays in the doc header."]),
        ("Notes", ["Select text, then Add note. The highlight snaps to the whole source lines it covers, so a note "
                   "always names exact line numbers.",
                   "A note is markdown, like a comment. You may edit or delete your notes until you send them.",
                   "Notes are drafts that only you see until Request changes sends all of them at once."]),
        ("Request changes", ["Sends every draft note in one request. A Spec doc becomes Changes requested.",
                             "Agents watching the item are notified on their watch with the command that reads the "
                             "notes: pernix item notes <id> <file>. Its output lists each note with the line numbers "
                             "that were highlighted."]),
        ("Read-only", ["Sent notes stay on the file as the record. On a Done or Abandoned item the view is "
                       "read-only: notes show, nothing can be added."]),
    ])
    return pg
