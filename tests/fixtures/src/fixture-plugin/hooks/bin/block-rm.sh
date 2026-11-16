#!/bin/sh
# Fixture pre-tool-guard: denies `rm -rf` attempts.
set -u
input=$(cat || true)
tool=$(printf '%s' "$input" | jq -r '.tool // empty')
command=$(printf '%s' "$input" | jq -r '.args.command // empty')
if [ "$tool" = "Bash" ] && printf '%s' "$command" | grep -q 'rm -rf'; then
  printf '{"decision":"deny","reason":"rm -rf is blocked by fixture-plugin"}\n'
  exit 0
fi
exit 0
