#!/bin/sh
# Renders every top-level frame of the screen pages to design/screens/system/exports/<page>/<frame>.png
set -e
cd "$(dirname "$0")"
rm -rf exports && mkdir exports
for p in "00 App shell and navigation" "11 Project" "12 System status" "13 First open and session"; do
  mkdir -p "exports/$p"
  figcraft-cli export system.figcraft -o "exports/$p" --format png --page "$p" --no-system-fonts >/dev/null
done
