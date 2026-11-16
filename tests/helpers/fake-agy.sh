#!/bin/sh
# Fake agy CLI for installer tests. Mirrors the agy plugin store behaviour the
# installer relies on (findings/v2-plugin-install.md): store under
# $HOME/.gemini/config/plugins/<manifest name>, reinstall replaces the tree,
# store mode = (src & 0777) | 0200, uninstall of an unknown name exits 0.
set -eu
store="$HOME/.gemini/config/plugins"
[ -z "${FAKE_AGY_LOG:-}" ] || printf '%s\n' "$*" >> "$FAKE_AGY_LOG"
case "${1:-}" in
  --version) printf '%s\n' "${FAKE_AGY_VERSION:-1.4.10}"; exit 0 ;;
  plugin) shift ;;
  *) printf 'fake agy: unsupported command: %s\n' "$*" >&2; exit 2 ;;
esac
case "${1:-}" in
  install)
    [ "$#" -eq 2 ] || { printf 'fake agy: usage: plugin install <dir>\n' >&2; exit 2; }
    [ -d "$2" ] || { printf 'Error: install target must be a directory: %s\n' "$2" >&2; exit 1; }
    [ -f "$2/plugin.json" ] || { printf 'Error: could not detect plugin structure at %s\n' "$2" >&2; exit 1; }
    name=$(jq -er '.name | select(type == "string" and . != "")' "$2/plugin.json") || { printf 'Error: plugin.json missing name\n' >&2; exit 1; }
    mkdir -p "$store"
    rm -rf "${store:?}/$name"
    cp -RLp "$2" "$store/$name"
    find "$store/$name" -type d -exec chmod 755 {} +
    find "$store/$name" -type f -exec chmod u+w {} +
    printf '[ok] %s\n' "$name" ;;
  list)
    [ "${2:-}" = --json ] || { printf 'fake agy: usage: plugin list --json\n' >&2; exit 2; }
    for dir in "$store"/*; do
      [ -d "$dir" ] || continue
      jq -n --arg name "${dir##*/}" --arg path "$dir" '{name: $name, enabled: true, source: "antigravity", path: $path}'
    done | jq -s . ;;
  uninstall)
    [ "$#" -eq 2 ] || { printf 'fake agy: usage: plugin uninstall <name>\n' >&2; exit 2; }
    rm -rf "${store:?}/$2"
    printf '[ok] %s\n' "$2" ;;
  *) printf 'fake agy: unsupported plugin command: %s\n' "$*" >&2; exit 2 ;;
esac
