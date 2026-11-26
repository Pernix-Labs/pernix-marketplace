#!/bin/sh
case $(uname -s) in
  MINGW*|MSYS*|CYGWIN*)
    [ -n "${USERPROFILE:-}" ] || exit 0
    p=${LOCALAPPDATA:-$USERPROFILE/AppData/Local}/Pernix/bin/pernix.exe
    command -v cygpath >/dev/null 2>&1 && p=$(cygpath -u "$p") ;;
  *)
    [ -n "${HOME:-}" ] || exit 0
    p=$HOME/.local/bin/pernix ;;
esac
[ -f "$p" ] || exit 0
printf '{"PERNIX_BIN":"%s"}\n' "$(printf '%s' "$p" | sed 's/[\\"]/\\&/g')"
