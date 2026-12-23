#!/bin/sh
# Renders every top-level frame of page 11 Pause agents to design/screens/pause/exports/<page>/<frame>.png
set -e
cd "$(dirname "$0")/.."
rm -rf exports && mkdir exports
p="11 Pause agents"
mkdir -p "exports/$p"
figcraft-cli export pause.figcraft -o "exports/$p" --format png --page "$p" --no-system-fonts >/dev/null
