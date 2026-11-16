#!/bin/sh
# Fixture post-tool-hint: echoes the first line of the tool result.
set -u
input=$(cat || true)
first=$(printf '%s' "$input" | jq -r '.result // empty' | head -n 1)
[ -z "$first" ] || printf '[result] %s\n' "$first"
exit 0
