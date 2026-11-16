#!/bin/sh
# Renders every top-level frame of every page to design/exports/<page>/<frame>.png
set -e
cd "$(dirname "$0")/.."
rm -rf exports && mkdir exports
figcraft-cli info pernix.figcraft --json | python3 -c 'import json,sys; [print(p["name"]) for p in json.load(sys.stdin)["pages"]]' |
while IFS= read -r p; do
  mkdir -p "exports/$p"
  figcraft-cli export pernix.figcraft -o "exports/$p" --format png --page "$p" --no-system-fonts >/dev/null
done
