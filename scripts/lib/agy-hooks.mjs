// agy hook emitters: canonical hook declarations → agy wiring (hooks.json)
// and adapter (hooks/wrap-agy.sh). Pure functions over loadHooksYaml output.
// See docs/specs/2026-10-25-antigravity-harness design.md C4–C7, D3–D8.

import { AGY_MATCHER_ALIASES, agyMatcher } from './agy.mjs'
import { jsonPretty } from './emit.mjs'
import { ENVIRONMENT_MAP_JQ, FAIL_OPEN_SH, ADAPTER_SCRIPT_TIMEOUT_S, GUARD_RESPONSE_JQ, IF_APPLIES_SH, RUN_SCRIPT_RESULT_SH } from './hooks.mjs'
import { ValidationError } from './frontmatter.mjs'

const TOOL_INTENTS = new Set(['pre-tool-guard', 'pre-tool-hint', 'post-tool-hint'])
// Intents delivered through the one PreInvocation handler (D12).
const PRE_INVOCATION_INTENTS = new Set([
  'pre-tool-hint',
  'post-tool-hint',
  'startup-context',
  'context-pressure-hint',
  'compact-instructions',
])

// Ids land unquoted in the `sh -c` command line (design V3).
const SAFE_ID_RE = /^[A-Za-z0-9_-]+$/

// Handler timeout in seconds; the adapter's own script limit is 25 s (D7).
export const AGY_HOOK_TIMEOUT = 30

// --------------------------- plan ---------------------------

// Split declarations into wired (tool intents carry their native matcher as
// `agyMatcher`), dropped (no matcher name maps to an agy tool) and partial
// (wired, but some matcher names map to no agy tool and are left out).
export function planAgyHooks(pluginName, declarations) {
  const file = `src/${pluginName}/hooks/hooks.src.yaml`
  const wired = []
  const dropped = []
  const partial = []
  for (const decl of declarations) {
    if (!SAFE_ID_RE.test(decl.id)) {
      throw new ValidationError(file, `hook id ${JSON.stringify(decl.id)} is not safe for an agy command line`)
    }
    if (!TOOL_INTENTS.has(decl.intent)) {
      wired.push(decl)
      continue
    }
    const matcher = agyMatcher(decl.matcher, file)
    if (matcher === undefined) dropped.push({ id: decl.id, matcher: decl.matcher })
    else wired.push({ ...decl, agyMatcher: matcher })
    if (typeof matcher === 'string') {
      const tools = decl.matcher.split('|').filter((name) => !Object.hasOwn(AGY_MATCHER_ALIASES, name))
      if (tools.length) partial.push({ id: decl.id, matcher: decl.matcher, tools })
    }
  }
  return { wired, dropped, partial }
}

// --------------------------- hooks.json ---------------------------

function handler(event, id) {
  const command = id === undefined ? `./hooks/wrap-agy.sh ${event}` : `./hooks/wrap-agy.sh ${event} ${id}`
  return { type: 'command', command, timeout: AGY_HOOK_TIMEOUT }
}

function group(matcher, event, id) {
  const hooks = [handler(event, id)]
  return matcher === null ? { hooks } : { matcher, hooks }
}

// One hook name (the plugin), one group or handler per declaration in source
// order, environment-export PreToolUse groups last (D3).
export function emitAgyHooksJson(pluginName, wired) {
  const sessionStart = []
  const preToolUse = []
  const exportGroups = []
  const postToolUse = []
  for (const hook of wired) {
    switch (hook.intent) {
      case 'pre-tool-guard':
      case 'pre-tool-hint':
        preToolUse.push(group(hook.agyMatcher, 'PreToolUse', hook.id))
        break
      case 'post-tool-hint':
        postToolUse.push(group(hook.agyMatcher, 'PostToolUse', hook.id))
        break
      case 'startup-context':
        sessionStart.push(handler('SessionStart', hook.id))
        break
      case 'environment-export':
        sessionStart.push(handler('SessionStart', hook.id))
        exportGroups.push(group('run_command', 'PreToolUse', hook.id))
        break
    }
  }
  const events = {
    SessionStart: sessionStart,
    PreToolUse: [...preToolUse, ...exportGroups],
    PostToolUse: postToolUse,
    PreInvocation: wired.some((h) => PRE_INVOCATION_INTENTS.has(h.intent)) ? [handler('PreInvocation')] : [],
  }
  const byEvent = {}
  for (const [event, entries] of Object.entries(events)) {
    if (entries.length > 0) byEvent[event] = entries
  }
  return jsonPretty({ [pluginName]: byEvent })
}

// --------------------------- wrap-agy.sh ---------------------------

// Single-quote a string for sh.
function shq(s) {
  return `'${s.replaceAll("'", "'\\''")}'`
}

// Environment-export prefix: export segments ending in the sentinel segment
// (D6, C6). `\A` anchors to string start whatever jq's `^` means (V5).
const EXPORT_PREFIX_RE = String.raw`\A(?:export [A-Za-z_][A-Za-z0-9_]*='(?:[^']|'\\'')*'; )*export MULTI_HARNESS_ENV=1; `

const CID_JQ = String.raw`.conversationId | select(type == "string" and test("\\A[A-Za-z0-9_-]{1,128}\\z"))`

const STEP_JQ = '.stepIdx | select(type == "number" and . >= 0 and . == floor and . < 10000000000) | tostring'

const APPEND_PATH_JQ = 'if .toolCall.name == "write_file" and .toolCall.args.Append == true then (.toolCall.args.Path // empty | strings) else empty end'

// agy stdin → {canonical, prefix}; prefix = export prefixes stripped from
// run_command CommandLine (C5, C6).
const CANONICAL_JQ = `
def strip_all($re):
  if test($re) then
    sub($re; "") as $rest
    | .[0:(length - ($rest | length))] as $p
    | ($rest | strip_all($re)) | .prefix = $p + .prefix
  else {prefix: "", rest: .} end;
. as $in
| ($in.toolCall.name // "") as $n
| ($in.toolCall.args // {}) as $a
| {edit_file: "Edit", write_file: "Write", read_file: "Read", run_command: "Bash"} as $tools
| {edit_file: {Path: "file_path", Target: "old_string", Replacement: "new_string"},
   write_file: {Path: "file_path", Content: "content"},
   read_file: {Path: "file_path"},
   run_command: {CommandLine: "command"}} as $renames
| (if $n == "run_command" and ($a.CommandLine | type) == "string"
   then $a.CommandLine | strip_all($re) else {prefix: "", rest: null} end) as $s
| ($a | if type == "object" then . else {} end
   | with_entries(.key = ($renames[$n][.key] // .key))
   | if $n == "edit_file" then .replace_all = true else . end
   | if $s.rest != null then .command = $s.rest else . end
   | if $n == "write_file" and $a.Append == true and (.content | type) == "string" then
       .content = (if $ev == "post-tool-hint"
                   then (if $readable == "1" then $cur else .content end)
                   else $cur + .content end)
     else . end) as $args
| {canonical: ({event: $ev, tool: ($tools[$n] // $n), args: $args, cwd: ($in.workspacePaths[0] // "")}
    + (if $ev == "post-tool-hint" then
         {result: (if $hasres == "1" then $res
                   elif ($in.error | type) == "string" and $in.error != "" then $in.error
                   else "null" end)}
       else {} end)),
   prefix: $s.prefix}`

// {canonical, prefix} + canonical patch → native allow response (Req 6.2, 6.6).
const PATCH_JQ = `
.prefix as $prefix
| {file_path: "Path", old_string: "Target", new_string: "Replacement", command: "CommandLine", content: "Content"} as $map
| $p | del(.replace_all)
| with_entries(.key = ($map[.key] // .key))
| if (.CommandLine | type) == "string" then .CommandLine = $prefix + .CommandLine else . end
| if $n == "write_file" and has("Content") then .Append = false | .Overwrite = true else . end
| if length == 0 then {decision: "allow"} else {decision: "allow", overwrite: .} end`

const EXPORT_REWRITE_JQ = `
.toolCall.args.CommandLine as $cmd
| if ($env | length) == 0 or ($cmd | type) != "string" then {decision: "allow"}
  else {decision: "allow", overwrite: {CommandLine:
    (($env | to_entries | map("export " + .key + "=" + (.value | @sh) + "; ") | join(""))
     + "export MULTI_HARNESS_ENV=1; " + $cmd)}} end`

const HINTS_JQ = 'if ($a | length) == 0 then {} else {injectSteps: [{systemMessage: {systemMessage: ($a | join("\\n"))}}]} end'

// Startup text cap below agy's ~48,909-byte stored cut (Req 7.4, C7).
const STARTUP_MAX_BYTES = 45000

// Adapter script limit in seconds, ≥2 s below the handler timeout (D7).
export const AGY_SCRIPT_TIMEOUT = ADAPTER_SCRIPT_TIMEOUT_S

// PreInvocation handler deadline in seconds, below agy's 30 s handler timeout (D15).
const AGY_INVOCATION_DEADLINE = 25

// Default limitTokens: lowest measured agy auto-compaction point (D14).
const AGY_DEFAULT_CONTEXT_LIMIT = 200000

const COMPACT_INPUT_JQ = String.raw`.lastUserInput | strings | test("\\A/compact( |\\z)")`

const TRANSCRIPT_PATH_JQ = '.transcriptPath // "" | strings'

const PR_TOKENS_JQ =
  'def n: if type == "number" and . >= 0 then floor else 0 end; (.input_tokens | n) + (.cache_read_tokens | n) + (.output_tokens | n)'

// Scan complete lines of one transcript byte range (D13). Prints
// "<checkpoints> <since> <pr_end> <scanned>" (-1 = none in range), then the
// last PLANNER_RESPONSE line after the last CHECKPOINT on a second line when
// there is one. A final line without newline ($partial) is left for the next
// scan.
const SCAN_AWK = `
function step(l) {
  off += length(l) + 1
  if (index(l, ckp)) { n++; since = off; prend = -1 }
  else if (index(l, prp)) { prend = off; pr = l }
}
BEGIN { off = base + 0; n = 0; since = -1; prend = -1; have = 0 }
{ if (have) step(prev); prev = $0; have = 1 }
END {
  if (have && partial != "1") step(prev)
  printf "%d %d %d %d\\n", n, since, prend, off
  if (prend >= 0) print pr
}`

// Context pressure, compact instructions and startup re-hydration on
// PreInvocation (D12–D16); emitted only when the plugin declares one of them.
function preInvocationExtSh(lists) {
  return `
${lists}

# One diagnostic per conversation per kind ($state/diag-<kind>).
diag_once() {
  [ ! -e "$state/diag-$1" ] || return 0
  printf '%s\\n' "$2" >&2
  { mkdir -p "$state" && : > "$state/diag-$1"; } 2>/dev/null
}

# Append $1 to the $texts JSON array unless empty.
add_text() {
  [ -n "$1" ] || return 0
  texts=\$(jq -nc --argjson a "$texts" --arg t "$1" '$a + [$t]') || fail_open "$diag: cannot build response"
}

# Handler deadline (D15): sets $limit = min(script limit, remaining seconds);
# returns 1 once the deadline has passed, with one diagnostic per call.
budget() {
  [ -z "$expired" ] || return 1
  now=\$(date +%s 2>/dev/null) || now=$deadline
  remaining=\$((deadline - now))
  if [ "$remaining" -le 0 ]; then
    expired=1
    printf '%s\\n' "$diag: handler deadline reached, remaining hooks skipped" >&2
    return 1
  fi
  limit=$base_limit
  [ "$remaining" -ge "$limit" ] || limit=$remaining
}

# Run hooks/bin/$1.sh fed $canonical under the watchdog without ending the
# handler; sets $out (sentinel stripped). Returns 1 on any failure.
soft_run() {
  budget || return 1
  script="$script_dir/bin/$1.sh"
  if [ ! -f "$script" ]; then
    printf '%s\\n' "$diag: PreInvocation $1: hook script missing" >&2
    return 1
  fi
  out=\$(trap - EXIT; diag="$diag: PreInvocation $1"; run_capture; printf '%s' "$out")
  [ -n "$out" ] || return 1
  out=\${out%.}
}

is_uint() {
  case "$1" in ''|*[!0-9]*) return 1 ;; esac
}

# Transcript scan (D13). State $state/transcript holds
# "<scanned> <since> <checkpoints> <pr_end> <pr_tokens|->". Sets $used, $reset
# (new CHECKPOINT since a previous scan) and $scan_state; save_scan persists
# it. Returns 2 when the transcript does not exist yet, 1 when undeterminable.
scan_transcript() {
  used=0
  reset=
  tp=\$(printf '%s' "$input" | jq -r ${shq(TRANSCRIPT_PATH_JQ)} 2>/dev/null) || tp=
  [ -n "$tp" ] || return 1
  [ -e "$tp" ] || return 2
  { [ -f "$tp" ] && [ -r "$tp" ]; } || return 1
  size=\$(wc -c < "$tp" 2>/dev/null | tr -d ' ')
  case "$size" in ''|*[!0-9]*) return 1 ;; esac
  scanned=0; since=0; checkpoints=0; pr_end=0; pr_tokens=-; first=1
  if [ -f "$state/transcript" ]; then
    s1=; s2=; s3=; s4=; s5=
    read -r s1 s2 s3 s4 s5 < "$state/transcript" 2>/dev/null || :
    if is_uint "$s1" && is_uint "$s2" && is_uint "$s3" && is_uint "$s4" && { [ "$s5" = - ] || is_uint "$s5"; }; then
      scanned=$s1; since=$s2; checkpoints=$s3; pr_end=$s4; pr_tokens=$s5; first=
    fi
  fi
  prev_checkpoints=$checkpoints
  if [ "$size" -lt "$scanned" ]; then
    scanned=0; since=0; checkpoints=0; pr_end=0; pr_tokens=-
  fi
  if [ "$size" -gt "$scanned" ]; then
    last=\$(tail -c +"$size" "$tp" 2>/dev/null | head -c 1 | od -An -tx1 | tr -d ' \\n')
    partial=1
    [ "$last" != 0a ] || partial=
    scan=\$(tail -c +\$((scanned + 1)) "$tp" 2>/dev/null | head -c \$((size - scanned)) \\
      | LC_ALL=C awk -v base="$scanned" -v partial="$partial" \\
          -v ckp=',"type":"CHECKPOINT",' -v prp=',"type":"PLANNER_RESPONSE",' ${shq(SCAN_AWK)}) || return 1
    stats=\$(printf '%s\\n' "$scan" | head -n 1)
    set -- $stats
    [ "$#" -eq 4 ] || return 1
    if [ "$1" -gt 0 ]; then
      checkpoints=\$((checkpoints + $1)); since=$2; pr_end=0; pr_tokens=-
    fi
    if [ "$3" -ge 0 ]; then
      t=\$(printf '%s\\n' "$scan" | sed 1d | jq -r ${shq(PR_TOKENS_JQ)} 2>/dev/null) || t=
      case "$t" in
        ''|*[!0-9]*) ;;
        *) pr_tokens=$t; pr_end=$3 ;;
      esac
    fi
    scanned=$4
  fi
  [ -n "$first" ] || [ "$checkpoints" -le "$prev_checkpoints" ] || reset=1
  scan_state="$scanned $since $checkpoints $pr_end $pr_tokens"
  # Writable state is required: an unsaved reset would re-run every time.
  { mkdir -p "$state" && [ -w "$state" ]; } 2>/dev/null || return 1
  est_bytes=\$(((size - since) / 4))
  if [ "$pr_tokens" = - ]; then
    est_reported=$est_bytes
  else
    est_reported=\$((pr_tokens + (size - pr_end) / 4))
  fi
  used=$est_reported
  [ "$est_bytes" -le "$used" ] || used=$est_bytes
}

# Persist $scan_state; called after any reset work completed, so a handler
# killed mid-reset sees the new CHECKPOINT again next time.
save_scan() {
  { printf '%s\\n' "$scan_state" > "$state/.transcript.$$" \\
    && mv -f "$state/.transcript.$$" "$state/transcript"; } 2>/dev/null \\
    || { rm -f "$state/.transcript.$$" 2>/dev/null; diag_once state "$diag: cannot write transcript state"; }
}

# Claim the reset of CHECKPOINT $checkpoints so overlapping handlers
# re-hydrate once. agy kills a handler at 30 s, so a claim without done
# untouched for over 60 s was killed mid-reset (scan unsaved) and is taken
# over. Takers race on mkdir of the next t<n> entry; counting before the age
# check makes a taker that saw an older generation fail (the winner's mkdir
# refreshes the claim mtime). Older claims are pruned.
claim_reset() {
  claim="$state/reset-$checkpoints.d"
  if ! mkdir "$claim" 2>/dev/null; then
    n=1
    while [ -e "$claim/t$n" ]; do n=\$((n + 1)); done
    [ ! -e "$claim/done" ] || return 1
    [ -n "\$(find "$claim" -prune -mmin +1 2>/dev/null)" ] || return 1
    mkdir "$claim/t$n" 2>/dev/null || return 1
  fi
  for d in "$state"/reset-*.d; do
    [ "$d" = "$claim" ] || rm -rf "$d" 2>/dev/null
  done
  return 0
}

# Re-run every startup-context script after a compaction (Req 6.6).
run_startup() {
  canonical=\$(printf '%s' "$input" | jq -c --arg sid "$cid" '{event: "startup-context", cwd: (.workspacePaths[0] // ""), sessionId: $sid, source: "compact"}') || return 0
  for id in \${startup_ids:-}; do
    soft_run "$id" || continue
    [ -n "$out" ] || continue
    bytes=\$(printf '%s' "$out" | wc -c | tr -d ' ')
    if [ "$bytes" -gt ${STARTUP_MAX_BYTES} ]; then
      if ! command -v iconv >/dev/null 2>&1; then
        printf '%s\\n' "$diag: PreInvocation $id: iconv not found" >&2
        continue
      fi
      out=\$(printf '%s' "$out" | head -c ${STARTUP_MAX_BYTES} | iconv -c -f UTF-8 -t UTF-8 2>/dev/null; printf '.')
      out="\${out%.}
[startup context truncated by $plugin adapter]
"
      printf '%s\\n' "$diag: PreInvocation $id: startup context truncated to ${STARTUP_MAX_BYTES} bytes" >&2
    fi
    add_text "$out"
  done
}

# /compact, with or without arguments: summarizer instructions, trigger
# manual (Req 6.5).
run_compact() {
  canonical=\$(printf '%s' "$input" | jq -c '{event: "compact-instructions", cwd: (.workspacePaths[0] // ""), trigger: "manual"}') || return 0
  for id in \${compact_ids:-}; do
    soft_run "$id" || continue
    add_text "$out"
  done
}

# Context pressure (D2, D3, D14): a hook fires once per cycle when tokens left
# <= its threshold; fired marker written before the script runs. When several
# cross at once only the smallest threshold runs, the others are consumed.
run_pressure() {
  context_limit=${AGY_DEFAULT_CONTEXT_LIMIT}
  if [ -n "\${MULTI_HARNESS_CONTEXT_LIMIT+x}" ]; then
    v=$MULTI_HARNESS_CONTEXT_LIMIT
    case "$v" in
      ''|0*|*[!0-9]*) v= ;;
    esac
    [ "\${#v}" -le 10 ] || v=
    if [ -n "$v" ]; then
      context_limit=$v
    else
      diag_once limit-env "$plugin: MULTI_HARNESS_CONTEXT_LIMIT ignored (not a positive integer)"
    fi
  fi
  left=\$((context_limit - used))
  canonical=\$(printf '%s' "$input" | jq -c --arg sid "$cid" --argjson u "$used" --argjson l "$context_limit" --argjson r "$left" \\
    '{event: "context-pressure-hint", cwd: (.workspacePaths[0] // ""), sessionId: $sid, usedTokens: $u, limitTokens: $l, remainingTokens: $r}') || return 0
  urgent=
  for spec in \${pressure_specs:-}; do
    rem=\${spec#*:}
    [ "$left" -le "$rem" ] || continue
    [ -n "$urgent" ] && [ "$urgent" -le "$rem" ] || urgent=$rem
  done
  for spec in \${pressure_specs:-}; do
    id=\${spec%%:*}
    rem=\${spec#*:}
    [ "$left" -le "$rem" ] || continue
    [ ! -e "$state/fired/$id" ] || continue
    budget || return 0
    if ! { mkdir -p "$state/fired" && : > "$state/fired/.$id.$$" && mv -f "$state/fired/.$id.$$" "$state/fired/$id"; } 2>/dev/null; then
      printf '%s\\n' "$diag: PreInvocation $id: cannot write fired marker" >&2
      continue
    fi
    [ "$rem" -eq "$urgent" ] || continue
    soft_run "$id" || continue
    add_text "$out"
  done
}
`
}

// Extended pre-invocation branch body (D15 order).
const PRE_INVOCATION_EXT_BRANCH = `    base_limit=$limit
    deadline=\$((\$(date +%s 2>/dev/null || echo 0) + ${AGY_INVOCATION_DEADLINE}))
    expired=
    texts='[]'
    if [ -z "$tmp" ]; then
      tmp=\$(mktemp -d "\${TMPDIR:-/tmp}/wrap-agy.XXXXXX") || { tmp=; fail_open "$diag: cannot create temp directory"; }
    fi
    measured=
    if [ -n "\${startup_ids:-}\${pressure_specs:-}" ]; then
      scan_transcript
      case $? in
        0) measured=1 ;;
        2) ;;
        *) diag_once usage "$diag: transcript/state unavailable; re-hydration and pressure skipped" ;;
      esac
    fi
    if [ -n "$measured" ] && [ -n "$reset" ]; then
      if claim_reset; then
        rm -rf "$state/fired" 2>/dev/null
        run_startup
        save_scan
        : > "$claim/done" 2>/dev/null
      fi
    elif [ -n "$measured" ]; then
      save_scan
    fi
    if printf '%s' "$input" | jq -e ${shq(COMPACT_INPUT_JQ)} >/dev/null 2>&1; then
      run_compact
    elif [ -n "$measured" ] && [ "$used" -gt 0 ]; then
      run_pressure
    fi
    hints="$state/hints"
    if [ -d "$hints" ]; then
      for f in "$hints"/*.txt; do
        [ -f "$f" ] || continue
        mv "$f" "$f.claimed" 2>/dev/null || continue
        texts=\$(jq -nc --argjson a "$texts" --rawfile t "$f.claimed" '$a + [$t]') \\
          || { rm -f "$f.claimed"; fail_open "$diag: unreadable hint marker"; }
        rm -f "$f.claimed"
      done
    fi
    response=\$(jq -nc --argjson a "$texts" ${shq(HINTS_JQ)}) || fail_open "$diag: cannot build response"
    emit "$response"
    ;;`

const PRE_INVOCATION_BRANCH = `    hints="$state/hints"
    [ -d "$hints" ] || emit '{}'
    joined='[]'
    for f in "$hints"/*.txt; do
      [ -f "$f" ] || continue
      mv "$f" "$f.claimed" 2>/dev/null || continue
      joined=\$(jq -nc --argjson a "$joined" --rawfile t "$f.claimed" '$a + [$t]') \\
        || { rm -f "$f.claimed"; fail_open "$diag: unreadable hint marker"; }
      rm -f "$f.claimed"
    done
    response=\$(jq -nc --argjson a "$joined" ${shq(HINTS_JQ)}) || fail_open "$diag: cannot build response"
    emit "$response"
    ;;`

export function emitWrapAgySh(pluginName, wired) {
  const idsOf = (intent) => wired.filter((h) => h.intent === intent).map((h) => h.id)
  const startupIds = idsOf('startup-context')
  const compactIds = idsOf('compact-instructions')
  const pressureSpecs = wired.filter((h) => h.intent === 'context-pressure-hint').map((h) => `${h.id}:${h.remaining}`)
  const lists = [
    ['startup_ids', startupIds],
    ['compact_ids', compactIds],
    ['pressure_specs', pressureSpecs],
  ]
    .filter(([, values]) => values.length > 0)
    .map(([name, values]) => `${name}=${shq(values.join(' '))}`)
  const extended = lists.length > 0
  const cases = wired
    .map(
      (h) =>
        `  ${h.id}) intent="${h.intent}"; ifexpr=${shq(h.if ?? '')} ;;`,
    )
    .sort()
    .join('\n')
  return `#!/bin/sh
# Generated by scripts/build.mjs for ${pluginName} from hooks.src.yaml — DO NOT EDIT.
# agy adapter for the canonical hook contract: ./hooks/wrap-agy.sh <Event> [<id>].
# Converts agy hook stdin to canonical stdin, runs the canonical script
# (hooks/bin/<id>.sh) under a watchdog, converts canonical stdout back to agy
# JSON. Always exits 0 with one JSON object; any failure prints the event's
# neutral output (PreToolUse {"decision":"allow"}, else {}). Diagnostics never
# echo stdin, env, args, or env-derived paths: stderr lands in agy's cli log.
set -u

plugin=${shq(pluginName)}
event="\${1:-}"
hook_id="\${2:-}"
emitted=
tmp=
out=
rc=0

neutral() {
  if [ "$event" = "PreToolUse" ]; then
    printf '%s\\n' '{"decision":"allow"}'
  else
    printf '%s\\n' '{}'
  fi
}

on_exit() {
  [ -n "$emitted" ] || neutral
  [ -z "$tmp" ] || rm -rf "$tmp"
  exit 0
}
trap on_exit EXIT
trap 'exit 0' HUP INT TERM

${FAIL_OPEN_SH}

emit() {
  printf '%s\\n' "$1"
  emitted=1
  exit 0
}

diag="$plugin wrap-agy.sh"
case "$event" in
  SessionStart|PreToolUse|PostToolUse|PreInvocation) ;;
  *) event=; fail_open "$diag: unknown event" ;;
esac

intent=
ifexpr=
if [ "$event" = "PreInvocation" ]; then
  intent=pre-invocation
else
  case "$hook_id" in
${cases}
  esac
  [ -n "$intent" ] || fail_open "$diag: $event: unknown hook id"
  diag="$diag: $event $hook_id"
fi

case "$event:$intent" in
  SessionStart:startup-context|SessionStart:environment-export) ;;
  PreToolUse:pre-tool-guard|PreToolUse:pre-tool-hint|PreToolUse:environment-export) ;;
  PostToolUse:post-tool-hint|PreInvocation:pre-invocation) ;;
  *) fail_open "$diag: hook not wired for this event" ;;
esac

script_dir=\$(CDPATH= cd -- "\$(dirname -- "$0")" && pwd) || fail_open "$diag: cannot resolve adapter directory"
script="$script_dir/bin/$hook_id.sh"
if [ "$intent" != pre-invocation ]; then
  [ -f "$script" ] || fail_open "$diag: hook script missing"
fi

input=\$(cat || true)
command -v jq >/dev/null 2>&1 || fail_open "$diag: jq not found"
printf '%s' "$input" | jq -e 'type == "object"' >/dev/null 2>&1 || fail_open "$diag: unparseable hook stdin"

# Only intents with per-conversation state (hints, env cache) need a valid id; guards still run.
cid=\$(printf '%s' "$input" | jq -r ${shq(CID_JQ)} 2>/dev/null) || cid=
case "$intent" in
  pre-invocation|pre-tool-hint|post-tool-hint|environment-export)
    [ -n "$cid" ] || fail_open "$diag: invalid conversation id" ;;
esac

if [ -n "\${XDG_STATE_HOME:-}" ]; then
  state_root=$XDG_STATE_HOME
elif [ -n "\${HOME:-}" ]; then
  state_root=$HOME/.local/state
else
  # Guards and startup context run without state; only stateful intents need it.
  case "$intent" in
    pre-invocation|pre-tool-hint|post-tool-hint|environment-export)
      fail_open "$diag: no state directory" ;;
  esac
  state_root=
fi
if [ -n "$state_root" ]; then
  state_root="$state_root/multi-harness/agy/$plugin"
  state="$state_root/$cid"
else
  state=
fi

limit=\${MULTI_HARNESS_AGY_HOOK_TIMEOUT:-${AGY_SCRIPT_TIMEOUT}}
case "$limit" in
  ''|*[!0-9]*) limit=${AGY_SCRIPT_TIMEOUT} ;;
esac

strip_re=${shq(EXPORT_PREFIX_RE)}

# An \`if\` expression is a jq program evaluated against the canonical args;
# jq -e exits 0 exactly when the result is truthy. Any other outcome skips the
# hook.
${IF_APPLIES_SH}

# Run $script fed $canonical in the background; a watchdog sends TERM after
# $limit seconds, KILL one second later. Sets $out (with a '.' sentinel) on
# success; fails open on timeout or non-zero exit.
run_capture() {
  if [ -z "$tmp" ]; then
    tmp=\$(mktemp -d "\${TMPDIR:-/tmp}/wrap-agy.XXXXXX") || { tmp=; fail_open "$diag: cannot create temp directory"; }
  fi
  rm -f "$tmp/out" "$tmp/err" "$tmp/timeout"
  printf '%s' "$canonical" > "$tmp/in" || fail_open "$diag: cannot write temp file"
  sh "$script" < "$tmp/in" > "$tmp/out" 2> "$tmp/err" &
  pid=$!
  (
    i=0
    while [ "$i" -lt "$limit" ]; do
      sleep 1
      kill -0 "$pid" 2>/dev/null || exit 0
      i=\$((i + 1))
    done
    : > "$tmp/timeout"
    kill -TERM "$pid" 2>/dev/null
    sleep 1
    kill -KILL "$pid" 2>/dev/null
  ) </dev/null >/dev/null 2>&1 &
  # dash reports a signal-killed job on the shell's stderr; the guard's own stderr is in $tmp/err.
  wait "$pid" 2>/dev/null
  rc=$?
  cat "$tmp/err" >&2 2>/dev/null
  [ ! -e "$tmp/timeout" ] || fail_open "$diag: hook timed out after \${limit}s"
  [ "$rc" -eq 0 ] || fail_open "$diag: hook exited $rc"
  out=\$(cat "$tmp/out"; printf '.')
}

run_script() {
  run_capture
${RUN_SCRIPT_RESULT_SH}
}

step=\$(printf '%s' "$input" | jq -r ${shq(STEP_JQ)} 2>/dev/null) || step=

# Sets $built ({canonical, prefix}) and $canonical for a tool event.
build_canonical() {
  cur=/dev/null
  readable=
  path=\$(printf '%s' "$input" | jq -r ${shq(APPEND_PATH_JQ)} 2>/dev/null) || path=
  if [ -n "$path" ]; then
    case "$path" in
      /*) ;;
      *) path="\$(printf '%s' "$input" | jq -r '.workspacePaths[0] // "" | strings' 2>/dev/null)/$path" ;;
    esac
    if [ -f "$path" ] && [ -r "$path" ]; then
      cur=$path
      readable=1
    fi
  fi
  res=/dev/null
  hasres=
  if [ "$1" = "post-tool-hint" ] && [ -n "$step" ]; then
    adp=\$(printf '%s' "$input" | jq -r '.artifactDirectoryPath // "" | strings' 2>/dev/null) || adp=
    if [ -n "$adp" ] && [ -f "$adp/.system_generated/steps/$step/output.txt" ]; then
      res="$adp/.system_generated/steps/$step/output.txt"
      hasres=1
    fi
  fi
  built=\$(printf '%s' "$input" | jq -c --arg ev "$1" --arg re "$strip_re" \\
    --rawfile cur "$cur" --arg readable "$readable" --rawfile res "$res" --arg hasres "$hasres" \\
    ${shq(CANONICAL_JQ)}) || fail_open "$diag: unparseable hook stdin"
  canonical=\$(printf '%s' "$built" | jq -c '.canonical') || fail_open "$diag: unparseable hook stdin"
}

# Store $out as a pending hint for the next PreInvocation (temp + mv).
write_hint() {
  mkdir -p "$state/hints" 2>/dev/null && touch "$state" 2>/dev/null || fail_open "$diag: cannot create state directory"
  name=\$(printf '%010d-%s-%s.txt' "\${step:-0}" "$hook_id" "$$")
  { printf '%s' "$out" > "$state/hints/.$name.tmp" && mv -f "$state/hints/.$name.tmp" "$state/hints/$name"; } 2>/dev/null \\
    || fail_open "$diag: cannot write hint marker"
}

# Remove conversation state untouched for more than 24 h.
prune_state() {
  [ -n "$state_root" ] || return 0
  for d in "$state_root"/*; do
    [ -d "$d" ] || continue
    [ -z "\$(find "$d" -prune -mtime +0 2>/dev/null)" ] || rm -rf "$d"
  done
}

# Run the environment-export script; sets $env_map (reserved key dropped).
compute_env() {
  canonical=\$(printf '%s' "$input" | jq -c '{event: "environment-export", cwd: (.workspacePaths[0] // "")}') \\
    || fail_open "$diag: unparseable hook stdin"
  run_capture
  out=\${out%.}
  [ -n "$out" ] || out='{}'
  printf '%s' "$out" | jq -se '${ENVIRONMENT_MAP_JQ}' >/dev/null 2>&1 || fail_open "$diag: invalid environment-export response"
  if printf '%s' "$out" | jq -e 'has("MULTI_HARNESS_ENV")' >/dev/null 2>&1; then
    printf '%s\\n' "$diag: reserved key MULTI_HARNESS_ENV dropped" >&2
  fi
  env_map=\$(printf '%s' "$out" | jq -c 'del(.MULTI_HARNESS_ENV)') || fail_open "$diag: invalid environment-export response"
}

write_env_cache() {
  { mkdir -p "$state" && printf '%s' "$env_map" > "$state/.env.json.$$" && mv -f "$state/.env.json.$$" "$state/env.json"; } 2>/dev/null
}
${extended ? preInvocationExtSh(lists.join('\n')) : ''}
case "$intent" in
  pre-invocation)
${extended ? PRE_INVOCATION_EXT_BRANCH : PRE_INVOCATION_BRANCH}

  startup-context)
    prune_state
    canonical=\$(printf '%s' "$input" | jq -c ${startupIds.length ? `--arg sid "$cid" '{event: "startup-context", cwd: (.workspacePaths[0] // ""), sessionId: $sid, source: "startup"}'` : `'{event: "startup-context", cwd: (.workspacePaths[0] // "")}'`}) \\
      || fail_open "$diag: unparseable hook stdin"
    run_script
    bytes=\$(printf '%s' "$out" | wc -c | tr -d ' ')
    if [ "$bytes" -gt ${STARTUP_MAX_BYTES} ]; then
      command -v iconv >/dev/null 2>&1 || fail_open "$diag: iconv not found"
      out=\$(printf '%s' "$out" | head -c ${STARTUP_MAX_BYTES} | iconv -c -f UTF-8 -t UTF-8 2>/dev/null; printf '.')
      out="\${out%.}
[startup context truncated by $plugin adapter]
"
      printf '%s\\n' "$diag: startup context truncated to ${STARTUP_MAX_BYTES} bytes" >&2
    fi
    response=\$(jq -nc --arg t "$out" '{injectSteps: [{systemMessage: {systemMessage: $t}}]}') \\
      || fail_open "$diag: cannot build response"
    emit "$response"
    ;;

  environment-export)
    if [ "$event" = "SessionStart" ]; then
      prune_state
      compute_env
      write_env_cache || fail_open "$diag: cannot write environment cache"
      emit '{}'
    fi
    env_map=
    if [ -f "$state/env.json" ] && jq -se '${ENVIRONMENT_MAP_JQ}' "$state/env.json" >/dev/null 2>&1; then
      env_map=\$(jq -c '.' "$state/env.json" 2>/dev/null) || env_map=
    fi
    if [ -z "$env_map" ]; then
      compute_env
      write_env_cache || printf '%s\\n' "$diag: cannot write environment cache" >&2
    fi
    response=\$(printf '%s' "$input" | jq -c --argjson env "$env_map" ${shq(EXPORT_REWRITE_JQ)}) \\
      || fail_open "$diag: cannot build response"
    emit "$response"
    ;;

  pre-tool-guard)
    build_canonical pre-tool-guard
    if_applies || exit 0
    run_script
    printf '%s' "$out" | jq -se '${GUARD_RESPONSE_JQ}' >/dev/null 2>&1 || fail_open "$diag: invalid guard response"
    decision=\$(printf '%s' "$out" | jq -r '.decision') || fail_open "$diag: invalid guard response"
    case "$decision" in
      deny)
        response=\$(printf '%s' "$out" | jq -c '{decision: "deny", reason: (.reason // "")}') \\
          || fail_open "$diag: cannot build response"
        ;;
      allow)
        patch=\$(printf '%s' "$out" | jq -c '.patch // {}') || fail_open "$diag: invalid guard response"
        native=\$(printf '%s' "$input" | jq -r '.toolCall.name // "" | strings') || native=
        response=\$(printf '%s' "$built" | jq -c --argjson p "$patch" --arg n "$native" ${shq(PATCH_JQ)}) \\
          || fail_open "$diag: cannot build response"
        ;;
      *)
        fail_open "$diag: unknown guard decision"
        ;;
    esac
    emit "$response"
    ;;

  pre-tool-hint|post-tool-hint)
    build_canonical "$intent"
    if_applies || exit 0
    run_script
    write_hint
    if [ "$intent" = "pre-tool-hint" ]; then
      emit '{"decision":"allow"}'
    fi
    emit '{}'
    ;;
esac

fail_open "$diag: unhandled intent"
`
}
