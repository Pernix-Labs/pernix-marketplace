#!/bin/sh
dir=$(CDPATH= cd -- "$(dirname -- "$0")/../../bin" 2>/dev/null && pwd) || exit 0
[ -f "$dir/pernix-bootstrap" ] || exit 0
exec sh "$dir/pernix-bootstrap" --hook </dev/null
