#!/bin/sh
# Renders every top-level frame of the screen pages (not the copied design system) to exports/<page>/<frame>.png
set -e
cd "$(dirname "$0")/.."
rm -rf exports && mkdir exports
figcraft-cli info board.figcraft --json | python3 -c 'import json,sys; [print(p["name"]) for p in json.load(sys.stdin)["pages"] if p["name"][:3] in ("01 ","02 ","07 ","09 ","10 ")]' |
while IFS= read -r p; do
  mkdir -p "exports/$p"
  figcraft-cli export board.figcraft -o "exports/$p" --format png --page "$p" --no-system-fonts >/dev/null
done
