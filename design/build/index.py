#!/usr/bin/env python3
"""Writes design/INDEX.md from the three screens files: every page, its notes PNG and each state's Desktop and
Mobile PNG, in build order (the review order), then the changes since the first review.
Run after the screens are rebuilt and exported: python3 design/build/index.py"""
import json
import os
import re
import subprocess

DESIGN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SETS = {"board": "board.figcraft", "item": "item.figcraft", "system": "system.figcraft"}
SCREEN = re.compile(r"^\d\d [^.]")   # screen pages are "nn Name"; system sheets are "nn.n Name"

CHANGES = """## Changes since the first review

The human review of 2026-11-17 asked for five changes. Each is made in the design system first, then in every
screen that uses it. "Everywhere" means every frame rebuilt from the system shows it.

| Feedback | What changed | Where to look |
|---|---|---|
| F1 Large inputs sit values and placeholders low | Cause: a truncating text layer kept a 15 px box whatever its line height, so a 16/22 value overflowed downward. Every single-line text now takes its line height as its box, so it centres in Input, Search, Select, Multi-select, Menu item (choice rows with counts), Token, Filter chip and every other control, Md and Touch, light and dark. | System [02.2 Text fields](<exports/02.2 Text fields/02.2 Text fields — Light.png>), [02.3 Selects and menus](<exports/02.3 Selects and menus/02.3 Selects and menus — Light.png>) and their Dark sheets; everywhere, e.g. 07 Create and edit item, 02 Filter bar |
| F2 Status chips look like flag chips | Status chip: r-xs (3 px) corners and no dot. Flag chips keep the pill and dot. Where a status labels a column header, the board rail, the mobile status switcher or a move target, it uses a square 8 px mark instead of a dot. | System [03.1 Status, flags, pips](<exports/03.1 Status, flags, pips/03.1 Status, flags, pips — Light.png>), [04.2 Board column](<exports/04.2 Board column/04.2 Board column — Light.png>); everywhere, e.g. 01 Board, 03 Item detail header |
| F3 Assignee uses the agent logo | Avatar shows the claude, opencode and antigravity logos (`design/assets/agents/`); codex and unknown agents (Other) keep a letter tile, the human keeps the letter circle. Beside a logo the agent name is dropped: "claude · opus-5.5" reads "opus-5.5". Applies to compact and full Assignee, cards, tables, list rows, assignment history, thread posts, and the Agent and Assignee pickers (Select Show avatar, Menu item Agent). | System [03.2 Assignee and avatars](<exports/03.2 Assignee and avatars/03.2 Assignee and avatars — Light.png>), [02.3 Selects and menus](<exports/02.3 Selects and menus/02.3 Selects and menus — Light.png>); everywhere, e.g. 01 Board, 08 Assignment and start, 07 Create and edit item |
| F4 Rich markdown with image attachments | New Markdown editor (Write / Preview, formatting toolbar, attachment strip with upload progress and errors), Image upload and Image thumb. Descriptions, thread replies and new threads, annotation notes and the project charter use it. Images attach by button, paste or drop, show under the message that posted them and in the item's Attachments, which names the message. | System [06.4 Markdown editor](<exports/06.4 Markdown editor/06.4 Markdown editor — Light.png>), [06.2 Thread](<exports/06.2 Thread/06.2 Thread — Light.png>); 07 Create and edit item states "Description · …"; 05 Threads states "Reply with formatting", "Reply preview", "Image pasted, uploading", "Image upload failed", "Reply posted with an image"; 03 Item detail Attachments |
| F5 Markdown annotation and Request changes | New annotation view for every markdown attachment (Spec docs and custom files): rendered document with source line numbers, highlight and note, edit and delete, Request changes that sends all notes and names the CLI command agents use to read them, whose output shows each note's line numbers. Spec docs' Request changes now opens this view, so there is one way to request changes. | System [06.5 Annotation](<exports/06.5 Annotation/06.5 Annotation — Light.png>); page 14 Markdown annotation (every state); 04 Spec docs "Changes requested with notes" |
"""


def pages(set_name):
    path = os.path.join(DESIGN, "screens", set_name, SETS[set_name])
    info = json.loads(subprocess.run(["figcraft-cli", "info", path, "--json"], capture_output=True, text=True,
                                     check=True).stdout)
    for p in info["pages"]:
        if SCREEN.match(p["name"]) and not p["name"].startswith("_"):
            yield p["name"], [f["name"] for f in p["frames"]]


def main():
    out = ["# Pernix design set: review index", "",
           "Design system 2.1 (`design/pernix.figcraft`, sheets in `design/exports/`). All three screen files embed "
           "this same system version.", "",
           "Review in this order. Each row is one state, with its Desktop and Mobile PNG. Notes stay outside the "
           "frames, one Notes PNG per page. The changes asked for in the first review are mapped at the end.", ""]
    allp = []
    for s in SETS:
        for name, frames in pages(s):
            allp.append((name, s, frames))
    allp.sort(key=lambda x: x[0])
    total = 0
    for name, s, frames in allp:
        base = f"screens/{s}/exports/{name}"
        notes = [f for f in frames if f.startswith("Notes")]
        out.append(f"## {name}")
        out.append("")
        line = f"Source: `design/screens/{s}/`."
        if notes:
            line += f" Notes: [{notes[0]}.png](<{base}/{notes[0]}.png>)"
        out += [line, "", "| State | Desktop | Mobile |", "|---|---|---|"]
        states, seen = [], {}
        for f in frames:
            m = re.match(r"^.+? · (Desktop|Mobile) · (.+)$", f)
            if not m:
                continue
            dev, st = m.groups()
            if st not in seen:
                seen[st] = {}
                states.append(st)
            seen[st][dev] = f
        states = [x for x in states if not x.endswith("Dark")] + [x for x in states if x.endswith("Dark")]
        for st in states:
            cells = [f"[PNG](<{base}/{seen[st][d]}.png>)" if d in seen[st] else "none" for d in ("Desktop", "Mobile")]
            out.append(f"| {st} | {cells[0]} | {cells[1]} |")
        total += len(states)
        out.append("")
    out.append(CHANGES)
    with open(os.path.join(DESIGN, "INDEX.md"), "w") as f:
        f.write("\n".join(out))
    print(f"{len(allp)} pages, {total} states -> design/INDEX.md")


if __name__ == "__main__":
    main()
