#!/bin/sh
# Renders every top-level frame of the screen pages to design/screens/item/exports/<page>/<frame>.png
set -e
cd "$(dirname "$0")/.."
rm -rf exports && mkdir exports
figcraft-cli info item.figcraft --json | python3 -c 'import json,sys; [print(p["name"]) for p in json.load(sys.stdin)["pages"] if p["name"][:2] in ("03","04","05","06","08","14") and " " in p["name"] and not p["name"][2:3]=="."]' |
while IFS= read -r p; do
  mkdir -p "exports/$p"
  figcraft-cli export item.figcraft -o "exports/$p" --format png --page "$p" --no-system-fonts >/dev/null
done
