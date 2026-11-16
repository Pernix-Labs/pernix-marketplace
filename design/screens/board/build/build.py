#!/usr/bin/env python3
"""Builds design/screens/board/board.figcraft: the design system (copied from design/pernix.figcraft, unchanged) plus
the Board, Filter bar, Create and edit item, Transition dialogs and Needs you pages.
Run: python3 design/screens/board/build/build.py && design/screens/board/build/export.sh"""
import os
import subprocess
import sys

sys.dont_write_bytecode = True  # keep design/build free of __pycache__
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import lib  # noqa: E402
from lib import ROOT, page, finish  # noqa: E402
import screens  # noqa: E402

SRC = os.path.join(ROOT, "design", "pernix.figcraft")
OUT = os.path.join(ROOT, "design", "screens", "board", "board.figcraft")


def main():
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
