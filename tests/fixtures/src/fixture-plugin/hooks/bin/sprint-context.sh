#!/bin/sh
# Fixture startup-context: emits one context line, plus a marker with the
# session id when re-run after a compaction. Uses the shared lib.
set -u
script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
. "$script_dir/../lib/fixture-lib.sh"
input=$(cat || true)
cwd=$(printf '%s' "$input" | jq -r '.cwd // empty')
fixture_lib_marker "$cwd"
if [ "$(printf '%s' "$input" | jq -r '.source // empty')" = compact ]; then
  printf 'FIXTURE AFTER COMPACT %s\n' "$(printf '%s' "$input" | jq -r '.sessionId // empty')"
fi
