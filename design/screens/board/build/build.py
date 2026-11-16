#!/usr/bin/env python3
"""Builds design/screens/board/board.figcraft: the design system (copied from design/pernix.figcraft, unchanged) plus
the Board, Filter bar, Create and edit item, Transition dialogs and Needs you pages.
Run: python3 design/screens/board/build/build.py && design/screens/board/build/export.sh"""
import json
import os
import subprocess
import sys

sys.dont_write_bytecode = True  # keep design/build free of __pycache__
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import lib  # noqa: E402
from lib import ROOT, PG, cmd, page, build_assignees, finish  # noqa: E402
import screens  # noqa: E402

SRC = os.path.join(ROOT, "design", "pernix.figcraft")
OUT = os.path.join(ROOT, "design", "screens", "board", "board.figcraft")


def check_ids():
    """The SET ids must still name the expected component sets in the design system."""
    probe = os.path.join(lib.HERE, "probe.json")
    with open(probe, "w") as f:
        json.dump([{"command": "component.list", "params": {}}], f)
    r = subprocess.run(["figcraft-cli", "run", probe, "--in", SRC, "--no-system-fonts"], capture_output=True, text=True)
    os.remove(probe)
    names = {c["id"]: c["name"] for c in json.loads(r.stdout.splitlines()[-1])["result"]}
    bad = [n for n, i in lib.SET.items() if names.get(i) != n]
    bad += [n for n, i in lib.ICON.items() if names.get(i) != f"Icon/{n}"]
    if bad:
        sys.exit(f"design system ids moved for: {bad}")


def main():
    check_ids()
    PG["parts"] = cmd("page.add", {"name": "_Parts · slot content"})
    PG["tmp"] = cmd("page.add", {"name": "_tmp"})
    lib.goto(PG["parts"])
    build_assignees()
    only = sys.argv[1:]
    for name, fn in screens.SCREENS:
        if not only or any(o in name for o in only):
            page(name)
            fn()
    finish()
    script = os.path.join(lib.HERE, "out.script.json")
    lib.core.dump(script)
    r = subprocess.run(["figcraft-cli", "run", script, "--in", SRC, "--out", OUT, "--no-system-fonts"],
                       capture_output=True, text=True)
    bad = [line for line in r.stdout.splitlines() if '"ok":false' in line]
    print("\n".join(bad) or f"{len(lib.core.CMDS)} commands ok", r.stderr[-2000:])
    os.remove(script)
    sys.exit(r.returncode)


if __name__ == "__main__":
    main()
