#!/bin/sh
# Fixture post-tool-hint: reminds about typecheck after .ts edits.
set -u
input=$(cat || true)
file_path=$(printf '%s' "$input" | jq -r '.args.file_path // empty')
case "$file_path" in
  *.ts) printf '[hint] run the typecheck after editing %s\n' "$file_path" ;;
  *) ;;
esac
exit 0
