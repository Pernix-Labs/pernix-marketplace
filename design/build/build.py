#!/usr/bin/env python3
"""Builds design/pernix.figcraft. Run: python3 design/build/build.py (needs figcraft-cli on PATH)."""
import json
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(__file__))
from core import *  # noqa: E402,F403
import sheets_a, sheets_b, sheets_c  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
DESIGN = os.path.dirname(HERE)
OUT = os.path.join(DESIGN, "pernix.figcraft")


def main():
    cmd("variable.createCollection", {"name": "Pernix", "modes": ["light", "dark"]})
    for name, (light, dark, use) in COLOR.items():
        cmd("variable.create", {"collection": "Pernix", "name": "color/" + name, "type": "color",
                                "values": {"light": light, "dark": dark}})
    for name, v in SPACE:
        cmd("variable.create", {"collection": "Pernix", "name": "space/" + name, "type": "number", "value": v})
    for name, v, _ in RADIUS:
        cmd("variable.create", {"collection": "Pernix", "name": "radius/" + name, "type": "number", "value": v})

    sheets_a.build()
    sheets_b.build()
    sheets_c.build()
    finish_bindings()
    sheets_a.dark_copies()
    # the default page FigCraft starts with stays empty: remove it
    cmd("page.delete", {"id": 1})
    script = os.path.join(HERE, "out.script.json")
    dump(script)
    r = subprocess.run(["figcraft-cli", "run", script, "--out", OUT, "--no-system-fonts"],
                       capture_output=True, text=True)
    bad = [l for l in r.stdout.splitlines() if '"ok":false' in l]
    print("\n".join(bad) or f"{len(CMDS)} commands ok", r.stderr[-2000:])
    os.remove(script)
    sys.exit(r.returncode)


if __name__ == "__main__":
    main()
