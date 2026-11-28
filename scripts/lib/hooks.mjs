// Hook adapter emitters: canonical hook declarations → Claude wiring
// (hooks.json + wrap-claude.sh) and the OpenCode plugin (opencode/plugin.ts).
//
// Canonical contract (the only contract hook scripts may rely on):
//   pre-tool-guard   stdin {event,tool,args,cwd}         stdout {decision,reason,patch?} JSON
//   pre-tool-hint    stdin {event,tool,args,cwd}         stdout raw text
//   post-tool-hint   stdin {event,tool,args,cwd,result}  stdout raw text
//   startup-context  stdin {event,cwd,sessionId,source}  stdout raw text
//   environment-export stdin {event,cwd}               stdout environment map JSON
//   context-pressure-hint stdin {event,cwd,sessionId,usedTokens,limitTokens,remainingTokens} stdout raw text
//   compact-instructions  stdin {event,cwd,trigger}     stdout raw text
// Exit 0 with empty stdout → no decision, inject nothing. Any script crash,
// non-zero exit, or invalid JSON → the adapter fails open.
//
// Verified against: Claude Code 2.1.316 (PreToolUse permissionDecision /
// updatedInput / additionalContext; PostToolUse / UserPromptSubmit
// additionalContext; SessionStart additionalContext and source "compact";
// PreCompact stdout). Verified against OpenCode 2.2.4 (ctx.tool.hook
// execute.before {tool,sessionID,id,input}; execute.after {status,
// result:{output,content}|error}; ctx.session.hook context {sessionID,system};
// ctx.session.hook compaction {sessionID,system}; ctx.shell.hook create.before
// {cwd,env}; ctx.event.subscribe session.deleted e.data.sessionID).

import { jsonPretty } from './emit.mjs'
import { emitOpenCodeTools } from './opencode-tools.mjs'

export const INTENTS = [
  'startup-context',
  'pre-tool-guard',
  'post-tool-hint',
  'pre-tool-hint',
  'environment-export',
  'context-pressure-hint',
  'compact-instructions',
]

const CLAUDE_EVENT_FOR_INTENT = {
  'pre-tool-guard': ['PreToolUse'],
  'post-tool-hint': ['PostToolUse'],
  'startup-context': ['SessionStart'],
  'environment-export': ['SessionStart'],
  'pre-tool-hint': ['PreToolUse'],
  'context-pressure-hint': ['PostToolUse', 'UserPromptSubmit', 'SessionStart'],
  'compact-instructions': ['PreCompact'],
}

// --------------------------- Claude: hooks.json ---------------------------

export function emitClaudeHooksJson(pluginName, hooks) {
  const groups = new Map()
  for (const hook of hooks) {
    for (const event of CLAUDE_EVENT_FOR_INTENT[hook.intent]) {
      const key = event + '\u0000' + (hook.matcher ?? '')
      if (!groups.has(key)) {
        groups.set(key, { event, matcher: hook.matcher ?? null, hooks: [] })
      }
      groups.get(key).hooks.push({
        type: 'command',
        command: 'sh "${CLAUDE_PLUGIN_ROOT}/hooks/wrap-claude.sh" ' + hook.id,
      })
    }
  }
  const byEvent = {}
  for (const g of groups.values()) {
    if (!byEvent[g.event]) byEvent[g.event] = []
    byEvent[g.event].push(g.matcher === null ? { hooks: g.hooks } : { matcher: g.matcher, hooks: g.hooks })
  }
  return jsonPretty({ hooks: byEvent })
}

// --------------------------- Shared sh fragments ---------------------------
// Adapter-independent sh text, emitted verbatim by wrap-claude.sh and reused by
// other generated adapters. Diagnostics naming the plugin or adapter stay at
// the call site.

export const FAIL_OPEN_SH = `fail_open() {
  [ -n "\${1:-}" ] && printf '%s\\n' "$1" >&2
  exit 0
}`

// Expects $ifexpr and $canonical. Returns 0 when the hook applies.
export const IF_APPLIES_SH = `if_applies() {
  [ -n "$ifexpr" ] || return 0
  args_json=\$(printf '%s' "$canonical" | jq -c '.args' 2>/dev/null) || return 1
  printf '%s' "$args_json" | jq -e "$ifexpr" >/dev/null 2>&1
}`

// run_script body, split around the exit-code diagnostic: capture stdout of
// $script fed $canonical (a '.' sentinel keeps trailing newlines) and its exit
// code, then strip the sentinel and exit on empty output.
export const RUN_SCRIPT_CAPTURE_SH = `  out=\$(printf '%s' "$canonical" | sh "$script"; rc=$?; printf '.'; exit "$rc")
  rc=$?`
export const RUN_SCRIPT_RESULT_SH = `  out=\${out%.}
  [ -n "$out" ] || exit 0`

// jq -se program: exactly one guard response object.
export const GUARD_RESPONSE_JQ = `
    length == 1 and (.[0] | type == "object" and
      (.decision == "allow" or .decision == "deny") and
      ((has("reason") | not) or (.reason | type == "string")) and
      ((has("patch") | not) or (.patch | type == "object")))
  `

// jq -se program: exactly one object of shell-safe keys to string values.
export const ENVIRONMENT_MAP_JQ = 'length == 1 and (.[0] | type == "object" and (to_entries | all((.key | test("^[A-Za-z_][A-Za-z0-9_]*$")) and (.value | type == "string"))))'

// --------------------------- Claude: context pressure ---------------------------
// Design D5–D8 (docs/specs/2026-10-30-context-pressure-hooks). Emitted only for
// plugins declaring context-pressure-hint / compact-instructions.

// jq -s program over transcript records (tail window, grep prefilter, fromjson?):
// mirrors Claude Code's own last-usage selection (findings/d1-claude/usage.jq).
// Emits {used, model} for the last main-chain assistant line after the last
// compact_boundary, "boundary" when a boundary has no assistant line after it,
// "none" when the window holds neither.
export const CLAUDE_USAGE_JQ = String.raw`
    map(select(type == "object"))
    | ([to_entries[] | select(.value.type == "system" and .value.subtype == "compact_boundary") | .key] | last) as $b
    | (if $b == null then . else .[$b + 1:] end)
    | map(select(.type == "assistant" and (.isSidechain | not) and (.message | type) == "object"
        and .message.model != "<synthetic>" and (.message.usage | type) == "object"))
    | last
    | if . == null then (if $b == null then "none" else "boundary" end) else
        ((.requestedModel // .message.model // "") | tostring) as $model
        | .message.usage
        | ((.iterations // []) | map(select(type == "object" and .type != "advisor_message" and .type != "compaction")) | last) as $it
        | (if ($it.type == "message" or $it.type == "fallback_message")
              and (($it.input_tokens + $it.cache_creation_input_tokens + $it.cache_read_input_tokens) > 0)
           then $it else . end)
        | {used: ((.input_tokens // 0) + (.cache_read_input_tokens // 0) + (.cache_creation_input_tokens // 0) + (.output_tokens // 0)),
           model: $model}
      end
  `

// Claude Code 2.1.316 native-1M model ids (date suffix stripped), design D6.
const CLAUDE_NATIVE_1M = [
  'claude-sonnet-5', 'claude-opus-4-7', 'claude-opus-4-8', 'claude-opus-5', 'claude-fable-5',
  'claude-fable-5-1', 'claude-mythos-5', 'claude-mythos-5-1', 'claude-haiku-5-5', 'claude-sonnet-5-5',
  'claude-opus-5-5',
]

// jq -n program: limitTokens (auto-compact threshold). Args: $model, $mh
// (validated MULTI_HARNESS_CONTEXT_LIMIT or ""), settings files $u $p $l (raw
// text; /dev/null when unreadable). Prints "<limit>".
export const CLAUDE_LIMIT_JQ = String.raw`
    def positive: type == "number" and . > 0;
    ($model | sub("\\[1m\\]$"; "")) as $plain
    | ($plain | sub("-[0-9]{8}$"; "")) as $base
    | ([$model, $plain, $base] | unique) as $keys
    | def setting:
        (try fromjson catch null) as $j
        | if ($j | type) != "object" then null else
            ([$keys[] as $k | (if ($j.modelSettings | type) == "object" then $j.modelSettings[$k] else null end)
              | select(type == "object") | .autoCompactWindow | select(positive or . == "auto")] | first)
            // ($j.autoCompactWindow | select(positive or . == "auto"))
            // null
          end;
      ($ENV.CLAUDE_CODE_AUTO_COMPACT_WINDOW // "" | [capture("^(?<n>[0-9]+)(?<s>[kM]?)$")] | first) as $c
    | (if $c == null then null else
        ($c.n | tonumber) * (if $c.s == "k" then 1000 elif $c.s == "M" then 1000000 else 1 end)
        | [([., 100000] | max), 1000000] | min
      end) as $envw
    | (reduce ($u, $p, $l | setting) as $v (null; if $v == null then . else $v end)
        | if positive then . else null end) as $setw
    | ($ENV.ANTHROPIC_BASE_URL // "") as $url
    | ($url == ""
        or ($url | [capture("^[A-Za-z][A-Za-z0-9+.-]*://(?<h>[^/:?#@]+)")] | first | .h // "" | ascii_downcase
            | . == "anthropic.com" or endswith(".anthropic.com"))
        or (($ENV.CLAUDE_CODE_USE_BEDROCK // "") != "")
        or (($ENV.CLAUDE_CODE_USE_VERTEX // "") != "")
        or (($ENV.CLAUDE_CODE_USE_FOUNDRY // "") != "")) as $firstparty
    | (if ($model | endswith("[1m]")) and (($ENV.CLAUDE_CODE_DISABLE_1M_CONTEXT // "") == "") then 1000000
       elif $firstparty and ($base | IN($native[])) then 1000000
       else 200000 end) as $mw
    | ([($envw // $setw // $mw), $mw] | min) as $window
    | ($window - 20000) as $effective
    | ($effective - 13000) as $auto
    | ($ENV.CLAUDE_AUTOCOMPACT_PCT_OVERRIDE // "") as $pct
    | (if $pct | test("^([1-9][0-9]?|100)$")
       then [(($effective * ($pct | tonumber) / 100) | floor), $auto] | min
       else $auto end) as $harness
    | (if $mh != "" then ($mh | tonumber) else $harness end) as $limit
    # A tiny settings window drives the estimate to <= 0: undeterminable.
    | if $limit < 1 then empty else "\($limit | floor)" end
  `

function claudePressureSh(pluginName) {
  return `# context-pressure-hint: usage from the transcript tail (4 MiB window),
# limit from env, settings files, and the model table. A hook fires once per
# compaction cycle when limit - used <= its remaining threshold; when several
# cross on one step only the smallest threshold runs, the others are consumed.
# State: one dir per session, fired-<id>.d
# claimed via mkdir (atomic, fails if present), diag-<kind> markers written
# via temp file + mv.
pressure_root=
state=

# Write marker $1 under $state atomically.
mark() {
  tmp="$state/.$1.$$"
  : > "$tmp" 2>/dev/null && mv -f "$tmp" "$state/$1" 2>/dev/null
}

# Claim marker dir $1.d under $state atomically: mkdir fails when it already
# exists, so of concurrent callers exactly one wins. 0 = claimed, 1 = already
# present, 2 = write failure.
claim() {
  mkdir "$state/$1.d" 2>/dev/null && return 0
  [ -d "$state/$1.d" ] && return 1
  return 2
}

# One diagnostic per session per kind ($1), message $2.
diag_once() {
  if [ -n "$state" ]; then
    [ -e "$state/diag-$1" ] && return 0
    mark "diag-$1" || true
  fi
  printf '%s\\n' "$2" >&2
}

# Settings file $1 if readable, else /dev/null (jq --rawfile needs a file).
settings_file() {
  if [ -f "$1" ] && [ -r "$1" ]; then printf '%s' "$1"; else printf '/dev/null'; fi
}

pressure_hint() {
  fields=\$(printf '%s' "$input" | jq -r '@sh "ev=\\(.hook_event_name // "") agent=\\(.agent_id // "") sid=\\(.session_id // "") src=\\(.source // "") tp=\\(.transcript_path // "") cwd=\\(.cwd // "")"' 2>/dev/null) \\
    || fail_open "${pluginName} wrap-claude.sh: unparseable hook stdin"
  eval "$fields"
  # Subagent events carry agent_id; the main chain never does.
  [ -z "$agent" ] || exit 0
  case "$ev" in SessionStart|PostToolUse|UserPromptSubmit) ;; *) exit 0 ;; esac
  case "$sid" in
    ''|*[!A-Za-z0-9_-]*) fail_open "${pluginName} wrap-claude.sh: invalid session_id; context-pressure-hint skipped" ;;
  esac
  [ "\${#sid}" -le 128 ] || fail_open "${pluginName} wrap-claude.sh: invalid session_id; context-pressure-hint skipped"
  state_home="\${XDG_STATE_HOME:-}"
  [ -n "$state_home" ] || { [ -n "\${HOME:-}" ] && state_home="$HOME/.local/state"; }
  [ -n "$state_home" ] || fail_open "${pluginName} wrap-claude.sh: neither XDG_STATE_HOME nor HOME set; context-pressure-hint skipped"
  pressure_root="$state_home/multi-harness/claude/${pluginName}"
  mkdir -p "$pressure_root/$sid" 2>/dev/null && touch "$pressure_root/$sid" 2>/dev/null \\
    || fail_open "${pluginName} wrap-claude.sh: state dir $pressure_root/$sid not writable; context-pressure-hint skipped"
  state="$pressure_root/$sid"

  if [ "$ev" = "SessionStart" ]; then
    # A completed compaction starts a new cycle.
    [ "$src" = "compact" ] && rm -rf "$state"/fired-*
    find "$pressure_root" -mindepth 1 -maxdepth 1 -type d -mmin +1440 -exec rm -rf {} + 2>/dev/null
    exit 0
  fi

  [ -e "$state/fired-$hook_id.d" ] && exit 0

  if [ -z "$tp" ] || [ ! -f "$tp" ] || [ ! -r "$tp" ]; then
    diag_once usage "${pluginName} wrap-claude.sh: context usage unavailable (no readable transcript_path); context-pressure-hint skipped"
    exit 0
  fi
  usage=\$(tail -c 4194304 "$tp" | grep -e '"type":"assistant"' -e '"compact_boundary"' | jq -R 'fromjson?' | jq -sc '${CLAUDE_USAGE_JQ}' 2>/dev/null)
  case "$usage" in
    '"boundary"') exit 0 ;;
    '"none"')
      size=\$(wc -c < "$tp" | tr -d ' ')
      [ "$size" -gt 4194304 ] && diag_once usage "${pluginName} wrap-claude.sh: context usage unavailable (no assistant usage in transcript tail); context-pressure-hint skipped"
      exit 0
      ;;
    '{'*) ;;
    *)
      diag_once usage "${pluginName} wrap-claude.sh: context usage unavailable (unreadable transcript); context-pressure-hint skipped"
      exit 0
      ;;
  esac
  fields=\$(printf '%s' "$usage" | jq -r '@sh "used=\\(.used | floor) model=\\(.model)"') || exit 0
  eval "$fields"
  [ "$used" -gt 0 ] 2>/dev/null || exit 0

  mh="\${MULTI_HARNESS_CONTEXT_LIMIT:-}"
  case "$mh" in
    '') ;;
    0*|*[!0-9]*) mh= ;;
    *) [ "\${#mh}" -le 10 ] || mh= ;;
  esac
  [ -n "\${MULTI_HARNESS_CONTEXT_LIMIT:-}" ] && [ -z "$mh" ] \\
    && diag_once limit-env "${pluginName}: MULTI_HARNESS_CONTEXT_LIMIT ignored (not a positive integer)"

  config_dir="\${CLAUDE_CONFIG_DIR:-}"
  [ -n "$config_dir" ] || { [ -n "\${HOME:-}" ] && config_dir="$HOME/.claude"; }
  user_settings=/dev/null
  [ -z "$config_dir" ] || user_settings=\$(settings_file "$config_dir/settings.json")
  project_dir="\${CLAUDE_PROJECT_DIR:-$cwd}"
  limit=\$(jq -nr --arg model "$model" --arg mh "$mh" \\
    --argjson native '${JSON.stringify(CLAUDE_NATIVE_1M)}' \\
    --rawfile u "$user_settings" \\
    --rawfile p "\$(settings_file "$project_dir/.claude/settings.json")" \\
    --rawfile l "\$(settings_file "$project_dir/.claude/settings.local.json")" \\
    '${CLAUDE_LIMIT_JQ}' 2>/dev/null)
  case "$limit" in
    ''|*[!0-9]*)
      diag_once limit "${pluginName} wrap-claude.sh: context limit unavailable; context-pressure-hint skipped"
      exit 0
      ;;
  esac
  left=\$((limit - used))
  [ "$left" -le "$remaining" ] || exit 0

  # Mark before running: failure or empty output still consumes the cycle.
  claim "fired-$hook_id"
  case $? in
    0) ;;
    1) exit 0 ;;
    *) fail_open "${pluginName} wrap-claude.sh: cannot record fired state in $state; context-pressure-hint skipped" ;;
  esac
  # A smaller threshold crossed on this step supersedes this hook.
  for r in $pressure_remaining; do
    [ "$r" -lt "$remaining" ] && [ "$left" -le "$r" ] && exit 0
  done
  canonical=\$(jq -nc --arg cwd "$cwd" --arg sid "$sid" --argjson u "$used" --argjson l "$limit" --argjson r "$left" \\
    '{event:"context-pressure-hint",cwd:$cwd,sessionId:$sid,usedTokens:$u,limitTokens:$l,remainingTokens:$r}')
  run_script
  jq -nc --arg t "$out" --arg e "$ev" \\
    '{hookSpecificOutput:{hookEventName:$e,additionalContext:$t}}'
  exit 0
}
`
}

// --------------------------- Claude: wrap-claude.sh ---------------------------

export function emitWrapClaudeSh(pluginName, hooks) {
  const pressures = hooks.filter((h) => h.intent === 'context-pressure-hint')
  const pressure = pressures.length > 0
  const compact = hooks.some((h) => h.intent === 'compact-instructions')
  const startup = hooks.some((h) => h.intent === 'startup-context')
  const cases = hooks
    .map(
      (h) =>
        `  ${h.id}) intent="${h.intent}"; ifexpr='${(h.if ?? '').replaceAll("'", "'\\''")}'` +
        (h.intent === 'context-pressure-hint' ? `; remaining=${h.remaining}` : '') +
        ' ;;',
    )
    .sort()
    .join('\n')
  const remainingInit = pressure
    ? `remaining=\npressure_remaining='${pressures.map((h) => h.remaining).join(' ')}'\n`
    : ''
  // sessionId and source only for plugins declaring startup-context, so other
  // plugins keep byte-identical output.
  const startupCanonical = startup
    ? `{
    event: "startup-context",
    cwd: (.cwd // ""),
    sessionId: (.session_id // ""),
    source: (if .source == "compact" then "compact" else "startup" end)
  }`
    : `{
    event: "startup-context",
    cwd: (.cwd // "")
  }`
  const branches =
    (pressure
      ? `${claudePressureSh(pluginName)}
if [ "$intent" = "context-pressure-hint" ]; then
  pressure_hint
fi

`
      : '') +
    (compact
      ? `# compact-instructions: stdout is appended to Claude's compaction prompt.
# Never exit 2 and never emit a decision: compaction must not be blocked.
if [ "$intent" = "compact-instructions" ]; then
  canonical=\$(printf '%s' "$input" | jq -c '{
    event: "compact-instructions",
    cwd: (.cwd // ""),
    trigger: (if .trigger == "manual" or .trigger == "auto" then .trigger else "unknown" end)
  }') || fail_open "${pluginName} wrap-claude.sh: unparseable hook stdin"
  run_script
  printf '%s' "$out"
  exit 0
fi

`
      : '')
  return `#!/bin/sh
# Generated by scripts/build.mjs for ${pluginName} from hooks.src.yaml — DO NOT EDIT.
# Claude Code adapter for the canonical hook contract. Converts Claude hook
# stdin to canonical stdin, runs the canonical script (hooks/bin/<id>.sh),
# converts canonical stdout back to Claude JSON. Fail open on any script
# crash, non-zero exit, or invalid JSON: exit 0 with no decision.
set -u

hook_id="\${1:-}"
[ -n "$hook_id" ] || { echo "${pluginName} wrap-claude.sh: missing hook id argument" >&2; exit 0; }

script_dir=\$(CDPATH= cd -- "\$(dirname -- "$0")" && pwd)
script="$script_dir/bin/$hook_id.sh"
[ -f "$script" ] || { echo "${pluginName} wrap-claude.sh: no hook script at $script" >&2; exit 0; }

input=\$(cat || true)

${FAIL_OPEN_SH}

intent=
ifexpr=
${remainingInit}case "$hook_id" in
${cases}
esac
[ -n "$intent" ] || fail_open "${pluginName} wrap-claude.sh: unknown hook id '$hook_id'"

# An \`if\` expression is a jq program evaluated against the canonical args;
# jq -e exits 0 exactly when the result is truthy. Any other outcome (falsy
# result, no output, error) skips the hook — the script's own defenses remain
# the real guard.
${IF_APPLIES_SH}

run_script() {
${RUN_SCRIPT_CAPTURE_SH}
  [ "$rc" -eq 0 ] || fail_open "${pluginName} wrap-claude.sh: hook '$hook_id' exited $rc"
${RUN_SCRIPT_RESULT_SH}
}

if [ "$intent" = "pre-tool-guard" ]; then
  canonical=\$(printf '%s' "$input" | jq -c '{
    event: "pre-tool-guard",
    tool: (.tool_name // ""),
    args: (.tool_input // {}),
    cwd:  (.cwd // "")
  }') || fail_open "${pluginName} wrap-claude.sh: unparseable hook stdin"
  if_applies || exit 0
  run_script
  printf '%s' "$out" | jq -se '${GUARD_RESPONSE_JQ}' >/dev/null 2>&1 || fail_open "${pluginName} wrap-claude.sh: hook '$hook_id' emitted an invalid guard response"
  decision=\$(printf '%s' "$out" | jq -r '.decision // empty' 2>/dev/null) \\
    || fail_open "${pluginName} wrap-claude.sh: hook '$hook_id' emitted invalid JSON"
  case "$decision" in
    deny)
      reason=\$(printf '%s' "$out" | jq -r '.reason // ""')
      jq -nc --arg r "$reason" \\
        '{hookSpecificOutput:{hookEventName:"PreToolUse",permissionDecision:"deny",permissionDecisionReason:$r}}'
      exit 0
      ;;
    allow)
      reason=\$(printf '%s' "$out" | jq -r '.reason // ""')
      patch=\$(printf '%s' "$out" | jq -c '.patch // empty' 2>/dev/null)
      [ -n "$patch" ] || patch='{}'
      printf '%s' "$input" | jq -c --arg r "$reason" --argjson p "$patch" '
        (.tool_input // {}) as $ti |
        ($ti + $p) as $updated |
        {hookSpecificOutput:{hookEventName:"PreToolUse",
          permissionDecision:"allow",
          permissionDecisionReason:$r,
          updatedInput:(if ($p | length) == 0 then null else $updated end)}}
        | if .hookSpecificOutput.updatedInput == null
          then .hookSpecificOutput |= del(.updatedInput) else . end'
      exit 0
      ;;
    *)
      fail_open "${pluginName} wrap-claude.sh: hook '$hook_id' emitted unknown decision '$decision'"
      ;;
  esac
fi

if [ "$intent" = "post-tool-hint" ] || [ "$intent" = "pre-tool-hint" ]; then
  canonical=\$(printf '%s' "$input" | jq -c '{
    event: "post-tool-hint",
    tool: (.tool_name // ""),
    args: (.tool_input // {}),
    cwd:  (.cwd // ""),
    result: (if (.tool_response | type) == "string" then .tool_response
             else (.tool_response | tojson) end)
  }') || fail_open "${pluginName} wrap-claude.sh: unparseable hook stdin"
  event=PostToolUse
  if [ "$intent" = "pre-tool-hint" ]; then
    event=PreToolUse
    canonical=\$(printf '%s' "$canonical" | jq -c 'del(.result) | .event="pre-tool-hint"')
  fi
  if_applies || exit 0
  run_script
  jq -nc --arg t "$out" --arg e "$event" \\
    '{hookSpecificOutput:{hookEventName:$e,additionalContext:$t}}'
  exit 0
fi

if [ "$intent" = "startup-context" ]; then
  canonical=\$(printf '%s' "$input" | jq -c '${startupCanonical}') || fail_open "${pluginName} wrap-claude.sh: unparseable hook stdin"
  run_script
  jq -nc --arg t "$out" \\
    '{hookSpecificOutput:{hookEventName:"SessionStart",additionalContext:$t}}'
  exit 0
fi

if [ "$intent" = "environment-export" ]; then
  canonical=\$(printf '%s' "$input" | jq -c '{event:"environment-export",cwd:(.cwd // "")}') || fail_open "invalid environment-export input"
  run_script
  printf '%s' "$out" | jq -se '${ENVIRONMENT_MAP_JQ}' >/dev/null 2>&1 || fail_open "invalid environment-export response"
  [ -n "\${CLAUDE_ENV_FILE:-}" ] || exit 0
  printf '%s' "$out" | jq -r 'to_entries[] | "export " + .key + "=" + (.value | @sh)' >> "$CLAUDE_ENV_FILE"
  exit 0
fi

${branches}fail_open "${pluginName} wrap-claude.sh: unhandled intent '$intent'"
`
}

// --------------------------- OpenCode: plugin.ts ---------------------------
// V2 module: plain `{ id, setup }` default export. Each intent is one emitter
// unit; the composer registers one callback per V2 hook point and calls the
// contributing unit functions in HOOK_POINT_ORDER. A new intent adds one unit
// to OPENCODE_UNITS plus its entries in HOOK_POINT_ORDER.

// Unit shape: { prelude: module-scope lines, setup: setup-scope lines,
// points: { <hook point>: <unit function name> }, prune?: <function name>,
// history?: true (unit reads sessionHistory(event)), fsImports?: names }.
// Unit functions take (event) or, at execute.after, (event, snapshot).
const OPENCODE_UNITS = {
  'pre-tool-guard': guardUnit,
  'pre-tool-hint': preHintUnit,
  'post-tool-hint': postHintUnit,
  'startup-context': startupUnit,
  'environment-export': envUnit,
  'context-pressure-hint': pressureUnit,
  'compact-instructions': compactUnit,
}

const HOOK_POINT_ORDER = {
  'execute.before': ['pre-tool-guard', 'pre-tool-hint'],
  'execute.after': ['pre-tool-hint', 'post-tool-hint'],
  context: ['startup-context', 'context-pressure-hint'],
  'create.before': ['environment-export'],
  compaction: ['compact-instructions'],
}

const HOOK_POINT_TARGET = {
  'execute.before': 'ctx.tool.hook',
  'execute.after': 'ctx.tool.hook',
  context: 'ctx.session.hook',
  'create.before': 'ctx.shell.hook',
  compaction: 'ctx.session.hook',
}

// Bounds every adapter-run hook script: the OpenCode guard default and every agy hook (agy D7: >=2 s below its 30 s handler timeout).
export const ADAPTER_SCRIPT_TIMEOUT_S = 25

function guardUnit(pluginName) {
  return {
    prelude: [
      `const GUARDS = HOOKS.filter((h) => h.intent === "pre-tool-guard")`,
      `// Longest one guard run may take before it is killed and the call fails open.`,
      // Node clamps a delay above 2147483647 ms to 1 ms, so larger values fall back to the default.
      `const GUARD_TIMEOUT_MS = /^[1-9][0-9]*$/.test(process.env.MULTI_HARNESS_OPENCODE_GUARD_TIMEOUT_MS ?? "") && Number(process.env.MULTI_HARNESS_OPENCODE_GUARD_TIMEOUT_MS) <= 2147483647 ? Number(process.env.MULTI_HARNESS_OPENCODE_GUARD_TIMEOUT_MS) : ${ADAPTER_SCRIPT_TIMEOUT_S * 1000}`,
    ],
    setup: [
      `  // deny -> throw (reason reaches the model); patch -> merge into event.input.`,
      `  async function guardBefore(event: any) {`,
      `    if (!event.input || typeof event.input !== "object") event.input = {}`,
      `    for (const hook of GUARDS) {`,
      `      if (!matcherApplies(hook.matcher, event.tool)) continue`,
      `      const args = canonicalArgs(event.tool, event.input, cwd)`,
      `      if (!(await ifApplies(hook.ifExpr, args))) continue`,
      `      const r = await runHookScript(hook.id, JSON.stringify({ event: "pre-tool-guard", tool: canonicalTool(event.tool), args, cwd }), GUARD_TIMEOUT_MS)`,
      `      if (r?.timedOut) { console.error("[${pluginName}] hook '" + hook.id + "' timed out after " + GUARD_TIMEOUT_MS + " ms; failing open"); continue }`,
      `      if (r && r.code !== 0) { console.error("[${pluginName}] hook '" + hook.id + "' exited " + r.code + "; failing open"); continue }`,
      `      if (!r || r.stdout.trim() === "") continue`,
      `      let parsed: any`,
      `      try {`,
      `        parsed = JSON.parse(r.stdout)`,
      `      } catch {`,
      `        console.error("[${pluginName}] hook '" + hook.id + "' emitted invalid JSON; failing open")`,
      `        continue`,
      `      }`,
      `      if (!validGuard(parsed)) { console.error("[${pluginName}] invalid guard response"); continue }`,
      `      if (parsed.decision === "deny") {`,
      `        throw new Error(String(parsed.reason ?? "blocked by hook " + hook.id))`,
      `      }`,
      `      if (parsed.patch) Object.assign(event.input, nativePatch(event.tool, parsed.patch))`,
      `    }`,
      `  }`,
    ],
    points: { 'execute.before': 'guardBefore' },
  }
}

function preHintUnit(pluginName) {
  return {
    prelude: [`const PRE_HINTS = HOOKS.filter((h) => h.intent === "pre-tool-hint")`],
    setup: [
      `  // Texts computed before the call are appended to its result or error text.`,
      `  const pending = new Map<string, string[]>()`,
      `  const callKey = (event: any) => event.sessionID + ":" + event.id`,
      `  // Fail open: a pre-hint failure must never fail the tool call.`,
      `  async function preHintBefore(event: any) {`,
      `    try {`,
      `      const texts: string[] = []`,
      `      const args = canonicalArgs(event.tool, event.input, cwd)`,
      `      for (const hook of PRE_HINTS) {`,
      `        if (!matcherApplies(hook.matcher, event.tool) || !(await ifApplies(hook.ifExpr, args))) continue`,
      `        const r = await runHookScript(hook.id, JSON.stringify({ event: "pre-tool-hint", tool: canonicalTool(event.tool), args, cwd }))`,
      `        if (r?.code === 0 && r.stdout) texts.push(r.stdout)`,
      `      }`,
      `      if (texts.length) pending.set(callKey(event), texts)`,
      `    } catch (error) {`,
      `      console.error("[${pluginName}] pre-tool-hint failed; failing open:", error)`,
      `    }`,
      `  }`,
      `  async function flushPending(event: any, _snapshot: string | null) {`,
      `    const key = callKey(event)`,
      `    const texts = pending.get(key)`,
      `    pending.delete(key)`,
      `    if (!texts) return`,
      `    if (event.status === "completed") { appendTexts(event, texts); return }`,
      `    try {`,
      `      event.error.message = String(event.error.message ?? "") + "\\n" + texts.join("")`,
      `    } catch (error) {`,
      `      console.error("[${pluginName}] pre-tool-hint: cannot append to tool error, dropping hint:", error)`,
      `    }`,
      `  }`,
      `  function prunePending(sessionID: string) {`,
      `    for (const key of pending.keys()) if (key.startsWith(sessionID + ":")) pending.delete(key)`,
      `  }`,
    ],
    points: { 'execute.before': 'preHintBefore', 'execute.after': 'flushPending' },
    prune: 'prunePending',
  }
}

function postHintUnit() {
  return {
    prelude: [`const HINTS = HOOKS.filter((h) => h.intent === "post-tool-hint")`],
    setup: [
      `  async function postHintAfter(event: any, snapshot: string | null) {`,
      `    if (snapshot === null) return`,
      `    const args = canonicalArgs(event.tool, event.input, cwd)`,
      `    for (const hook of HINTS) {`,
      `      if (!matcherApplies(hook.matcher, event.tool)) continue`,
      `      if (!(await ifApplies(hook.ifExpr, args))) continue`,
      `      const stdin = JSON.stringify({ event: "post-tool-hint", tool: canonicalTool(event.tool), args, cwd, result: snapshot })`,
      `      const r = await runHookScript(hook.id, stdin)`,
      `      if (!r || r.code !== 0 || r.stdout === "") continue`,
      `      appendTexts(event, [r.stdout])`,
      `    }`,
      `  }`,
    ],
    points: { 'execute.after': 'postHintAfter' },
  }
}

function startupUnit(pluginName) {
  return {
    prelude: [`const STARTUPS = HOOKS.filter((h) => h.intent === "startup-context")`],
    setup: [
      `  // Cached per session and compaction cycle: a new completed compaction`,
      `  // re-runs the scripts so the context survives compaction.`,
      `  const startup = new Map<string, { cid: string | null; texts: Promise<string[]> }>()`,
      `  const startupDiag = new Set<string>()`,
      `  // source "compact" once the session has a completed compaction.`,
      `  async function runStartups(sessionID: string, cid: string | null): Promise<string[]> {`,
      `    const texts: string[] = []`,
      `    const source = cid === null ? "startup" : "compact"`,
      `    for (const hook of STARTUPS) {`,
      `      const r = await runHookScript(hook.id, JSON.stringify({ event: "startup-context", cwd, sessionId: sessionID, source }))`,
      `      if (!r || r.code !== 0 || r.stdout === "") continue`,
      `      texts.push(r.stdout)`,
      `    }`,
      `    return texts`,
      `  }`,
      `  async function startupContext(event: any) {`,
      `    const sessionID = event.sessionID`,
      `    if (!sessionID || !Array.isArray(event.system)) return`,
      `    let cid: string | null`,
      `    try {`,
      `      cid = latestCompactionID(await sessionHistory(event))`,
      `    } catch (error) {`,
      `      if (!startupDiag.has(sessionID)) {`,
      `        startupDiag.add(sessionID)`,
      `        console.error("[${pluginName}] startup-context: session history unavailable; re-hydration skipped:", error)`,
      `      }`,
      `      cid = startup.get(sessionID)?.cid ?? null`,
      `    }`,
      `    let entry = startup.get(sessionID)`,
      `    if (!entry || entry.cid !== cid) {`,
      `      entry = { cid, texts: runStartups(sessionID, cid) }`,
      `      startup.set(sessionID, entry)`,
      `    }`,
      `    for (const text of await entry.texts) event.system.push({ type: "text", text })`,
      `  }`,
      `  function pruneStartup(sessionID: string) {`,
      `    startup.delete(sessionID)`,
      `    startupDiag.delete(sessionID)`,
      `  }`,
    ],
    points: { context: 'startupContext' },
    prune: 'pruneStartup',
    history: true,
  }
}

// Module-scope history helpers (design D9), emitted when any unit reads
// session history. Messages come from ctx.session.context({sessionID}).
const HISTORY_PRELUDE = [
  ``,
  `function isCompleted(m: any): boolean {`,
  `  return m?.type === "compaction" && m.status === "completed"`,
  `}`,
  ``,
  `// Cycle key: id of the latest completed compaction, null before the first.`,
  `function latestCompactionID(history: any[]): string | null {`,
  `  for (let i = history.length - 1; i >= 0; i--) if (isCompleted(history[i])) return String(history[i].id)`,
  `  return null`,
  `}`,
]

// Setup-scope shared history read: one ctx.session.context() call per request
// event, shared by every unit on that event.
const HISTORY_SETUP = [
  `  const histories = new WeakMap<object, Promise<any[]>>()`,
  `  function sessionHistory(event: any): Promise<any[]> {`,
  `    let history = histories.get(event)`,
  `    if (!history) {`,
  `      history = Promise.resolve()`,
  `        .then(() => ctx.session.context({ sessionID: event.sessionID }))`,
  `        .then((h: any) => {`,
  `          if (!Array.isArray(h)) throw new Error("session history is not an array")`,
  `          return h`,
  `        })`,
  `      histories.set(event, history)`,
  `    }`,
  `    return history`,
  `  }`,
]

function pressureUnit(pluginName, hooks) {
  const remaining = hooks
    .filter((h) => h.intent === 'context-pressure-hint')
    .map((h) => `${JSON.stringify(h.id)}: ${h.remaining}`)
    .join(', ')
  return {
    prelude: [
      `const PRESSURES = HOOKS.filter((h) => h.intent === "context-pressure-hint")`,
      `// Tokens left before compaction at or below which each hook fires.`,
      `const PRESSURE_REMAINING: Record<string, number> = { ${remaining} }`,
      `// Longest a request waits on one pressure run (no adapter hook timeout exists).`,
      `const PRESSURE_WAIT_MS = 30000`,
      ``,
      `// Resolves after PRESSURE_WAIT_MS at most. On timeout the run leaves`,
      `// pending so later requests stop waiting on it; it keeps going and a late`,
      `// text still joins its cycle's texts.`,
      `function boundedWait(pending: Map<string, Promise<unknown>>, id: string, run: Promise<unknown>): Promise<unknown> {`,
      `  let timer: ReturnType<typeof setTimeout> | undefined`,
      `  const timeout = new Promise((resolve) => {`,
      `    timer = setTimeout(() => {`,
      `      if (pending.get(id) === run) pending.delete(id)`,
      `      resolve(undefined)`,
      `    }, PRESSURE_WAIT_MS)`,
      `  })`,
      `  return Promise.race([run, timeout]).finally(() => clearTimeout(timer))`,
      `}`,
      ``,
      `// Tokens of the last measured assistant message after the latest completed`,
      `// compaction: input + cache.read + cache.write + output + reasoning (OpenCode`,
      `// TokenUsage.total). null when this cycle has no measured message yet.`,
      `function measuredTokens(history: any[]): number | null {`,
      `  let start = 0`,
      `  for (let i = history.length - 1; i >= 0; i--) if (isCompleted(history[i])) { start = i + 1; break }`,
      `  const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : 0)`,
      `  for (let i = history.length - 1; i >= start; i--) {`,
      `    const m = history[i]`,
      `    if (m?.type !== "assistant" || !m.tokens || typeof m.tokens !== "object") continue`,
      `    const t = m.tokens`,
      `    const prompt = num(t.input) + num(t.cache?.read) + num(t.cache?.write)`,
      `    if (prompt > 0) return prompt + num(t.output) + num(t.reasoning)`,
      `  }`,
      `  return null`,
      `}`,
      ``,
      `// JSONC: drop // and /* */ comments outside strings, then trailing commas.`,
      `function stripJsonc(text: string): string {`,
      `  const scan = (src: string, onChar: (i: number) => number) => {`,
      `    let out = ""`,
      `    for (let i = 0; i < src.length; i++) {`,
      `      if (src[i] === '"') {`,
      `        let j = i + 1`,
      `        while (j < src.length && src[j] !== '"') j += src[j] === "\\\\" ? 2 : 1`,
      `        out += src.slice(i, j + 1)`,
      `        i = j`,
      `        continue`,
      `      }`,
      `      const next = onChar(i)`,
      `      if (next < 0) out += src[i]`,
      `      else { out += " "; i = next }`,
      `    }`,
      `    return out`,
      `  }`,
      `  const noComments = scan(text, (i) => {`,
      `    if (text[i] !== "/") return -1`,
      `    if (text[i + 1] === "/") { const end = text.indexOf("\\n", i); return end < 0 ? text.length : end - 1 }`,
      `    if (text[i + 1] === "*") { const end = text.indexOf("*/", i + 2); return end < 0 ? text.length : end + 1 }`,
      `    return -1`,
      `  })`,
      `  return scan(noComments, (i) => {`,
      `    if (noComments[i] !== ",") return -1`,
      `    let j = i + 1`,
      `    while (j < noComments.length && /\\s/.test(noComments[j])) j++`,
      `    return noComments[j] === "}" || noComments[j] === "]" ? i : -1`,
      `  })`,
      `}`,
    ],
    setup: [
      `  // Per session, bound to the compaction cycle: fired ids, the texts pushed`,
      `  // into every request of the cycle, and per-hook runs still in flight.`,
      `  // diag survives cycle resets.`,
      `  type PressureState = { cid: string | null; fired: Set<string>; texts: string[]; pending: Map<string, Promise<string | undefined>>; diag: Set<string> }`,
      `  const pressure = new Map<string, PressureState>()`,
      `  function pressureDiag(state: { diag: Set<string> }, kind: string, message: string) {`,
      `    if (state.diag.has(kind)) return`,
      `    state.diag.add(kind)`,
      `    console.error(message)`,
      `  }`,
      ``,
      `  // compaction.buffer from OpenCode's config file layers, lowest to highest;`,
      `  // last document defining a value wins. Resolved once per setup.`,
      `  let buffer: Promise<number | undefined> | null = null`,
      `  function compactionBuffer(): Promise<number | undefined> {`,
      `    if (!buffer) {`,
      `      // A throw falls back to the default reserve, once, never a memoized rejection.`,
      `      buffer = Promise.resolve().then(readCompactionBuffer).catch(() => {`,
      `        console.error("[${pluginName}] context-pressure-hint: cannot resolve compaction.buffer; default reserve used")`,
      `        return undefined`,
      `      })`,
      `    }`,
      `    return buffer`,
      `  }`,
      `  function readCompactionBuffer(): number | undefined {`,
      `    const env = process.env`,
      `    const truthy = (v: string | undefined) => v !== undefined && (v.toLowerCase() === "true" || v === "1")`,
      `    const globalDir = resolve(env.OPENCODE_CONFIG_DIR || join(env.XDG_CONFIG_HOME || join(homedir(), ".config"), "opencode"))`,
      `    const systemDir = process.platform === "darwin" ? "/Library/Application Support/opencode" : "/etc/opencode"`,
      `    const docs: Array<{ source: string; text?: string }> = []`,
      `    const files = (dir: string) => docs.push({ source: join(dir, "opencode.json") }, { source: join(dir, "opencode.jsonc") })`,
      `    files(globalDir)`,
      `    if (env.OPENCODE_CONFIG) docs.push({ source: resolve(env.OPENCODE_CONFIG) })`,
      `    if (!truthy(env.OPENCODE_DISABLE_PROJECT_CONFIG) && !truthy(env.OPENCODE_CONFIG_PROJECT_DISABLE)) {`,
      `      const ancestors: string[] = []`,
      `      for (let dir = resolve(cwd); ; dir = dirname(dir)) {`,
      `        if (dir !== globalDir && dir !== systemDir) ancestors.unshift(dir)`,
      `        if (dirname(dir) === dir) break`,
      `      }`,
      `      for (const dir of ancestors) files(dir)`,
      `      for (const dir of ancestors) files(join(dir, ".opencode"))`,
      `    }`,
      `    if (env.OPENCODE_CONFIG_CONTENT) docs.push({ source: "OPENCODE_CONFIG_CONTENT", text: env.OPENCODE_CONFIG_CONTENT })`,
      `    files(systemDir)`,
      `    let value: number | undefined`,
      `    for (const doc of docs) {`,
      `      let text = doc.text`,
      `      if (text === undefined) {`,
      `        try {`,
      `          text = readFileSync(doc.source, "utf8")`,
      `        } catch (error: any) {`,
      `          if (error?.code !== "ENOENT" && error?.code !== "ENOTDIR") console.error("[${pluginName}] context-pressure-hint: cannot read " + doc.source + "; skipped")`,
      `          continue`,
      `        }`,
      `      }`,
      `      let config: any`,
      `      try {`,
      `        config = JSON.parse(stripJsonc(text))`,
      `      } catch {`,
      `        console.error("[${pluginName}] context-pressure-hint: cannot parse " + doc.source + "; skipped")`,
      `        continue`,
      `      }`,
      `      const b = config?.compaction?.buffer ?? config?.compaction?.reserved`,
      `      if (b === undefined || b === null) continue`,
      `      if (typeof b === "number" && Number.isFinite(b) && b >= 0) value = b`,
      `      else console.error("[${pluginName}] context-pressure-hint: compaction.buffer in " + doc.source + " is not a number; ignored")`,
      `    }`,
      `    return value`,
      `  }`,
      ``,
      `  // Model window per providerID:id, memoized once resolved.`,
      `  const windows = new Map<string, number>()`,
      ``,
      `  // MULTI_HARNESS_CONTEXT_LIMIT > window - compaction.buffer > OpenCode default`,
      `  // ceiling. Window from the request's own model, never ctx.model.default().`,
      `  async function contextLimit(event: any, state: { diag: Set<string> }): Promise<number | null> {`,
      `    const raw = process.env.MULTI_HARNESS_CONTEXT_LIMIT`,
      `    if (raw !== undefined && raw !== "") {`,
      `      if (/^[1-9][0-9]{0,9}$/.test(raw)) return Number(raw)`,
      `      pressureDiag(state, "limit-env", "${pluginName}: MULTI_HARNESS_CONTEXT_LIMIT ignored (not a positive integer)")`,
      `    }`,
      `    const ref = event.model`,
      `    if (!ref) return null`,
      `    const key = ref.providerID + ":" + ref.id`,
      `    let window = windows.get(key)`,
      `    if (window === undefined) {`,
      `      const list = await ctx.model.list()`,
      `      const m = (list?.data ?? []).find((x: any) => x?.providerID === ref.providerID && x?.id === ref.id)`,
      `      window = Number(m?.limit?.input || m?.limit?.context)`,
      `      if (!Number.isFinite(window) || window <= 0) return null`,
      `      windows.set(key, window)`,
      `    }`,
      `    const b = await compactionBuffer()`,
      `    if (b !== undefined && b < window) return window - b`,
      `    return window - Math.max(Math.floor(window * 0.15), window >= 32000 ? 16000 : 0)`,
      `  }`,
      ``,
      `  async function pressureContext(event: any) {`,
      `    const sessionID = event.sessionID`,
      `    if (!sessionID || !Array.isArray(event.system)) return`,
      `    let state = pressure.get(sessionID)`,
      `    if (!state) {`,
      `      state = { cid: null, fired: new Set(), texts: [], pending: new Map(), diag: new Set() }`,
      `      pressure.set(sessionID, state)`,
      `    }`,
      `    let history: any[] | null = null`,
      `    try {`,
      `      history = await sessionHistory(event)`,
      `    } catch (error) {`,
      `      // No measurement; the current cycle's stored texts are still pushed.`,
      `      pressureDiag(state, "usage", "[${pluginName}] context-pressure-hint: context usage unavailable (session history unreadable); skipped")`,
      `    }`,
      `    if (history) {`,
      `      const cid = latestCompactionID(history)`,
      `      if (cid !== state.cid) {`,
      `        state.cid = cid`,
      `        state.fired = new Set()`,
      `        state.texts = []`,
      `        state.pending = new Map()`,
      `      }`,
      `    }`,
      `    const fired = state.fired`,
      `    const texts = state.texts`,
      `    const pending = state.pending`,
      `    const waited = new Set<Promise<unknown>>()`,
      `    const used = history && PRESSURES.some((h) => !fired.has(h.id)) ? measuredTokens(history) : null`,
      `    if (used !== null) {`,
      `      let limit: number | null = null`,
      `      try {`,
      `        limit = await contextLimit(event, state)`,
      `      } catch {`,
      `        limit = null`,
      `      }`,
      `      if (limit === null) {`,
      `        pressureDiag(state, "limit", "[${pluginName}] context-pressure-hint: context limit unavailable; skipped")`,
      `      } else {`,
      `        const left = limit - used`,
      `        const crossed = PRESSURES.filter((h) => left <= PRESSURE_REMAINING[h.id])`,
      `        // Several crossed on one request: only the smallest threshold runs.`,
      `        const urgent = Math.min(...crossed.map((h) => PRESSURE_REMAINING[h.id]))`,
      `        for (const hook of crossed) {`,
      `          if (fired.has(hook.id)) continue`,
      `          // Mark before running: failure, empty output or supersession still consumes the cycle.`,
      `          fired.add(hook.id)`,
      `          if (PRESSURE_REMAINING[hook.id] !== urgent) continue`,
      `          const run = runHookScript(hook.id, JSON.stringify({ event: "context-pressure-hint", cwd, sessionId: sessionID, usedTokens: used, limitTokens: limit, remainingTokens: left }))`,
      `            .then((r: any) => {`,
      `              if (r?.code !== 0 || !r.stdout) return undefined`,
      `              texts.push(r.stdout)`,
      `              return r.stdout as string`,
      `            }, () => undefined)`,
      `          pending.set(hook.id, run)`,
      `          run.finally(() => { if (pending.get(hook.id) === run) pending.delete(hook.id) })`,
      `          // A hung script costs this request its text, not the request itself.`,
      `          await boundedWait(pending, hook.id, run)`,
      `          waited.add(run)`,
      `        }`,
      `      }`,
      `    }`,
      `    // A concurrent request of this cycle that fired a hook: wait for its text,`,
      `    // bounded per run so a hung script cannot stall every request.`,
      `    const inflight = [...pending.entries()].filter(([, run]) => !waited.has(run))`,
      `    if (inflight.length) await Promise.all(inflight.map(([id, run]) => boundedWait(pending, id, run)))`,
      `    // Texts of a cycle replaced meanwhile are dropped with their arrays.`,
      `    if (state.texts !== texts) return`,
      `    for (const text of texts) event.system.push({ type: "text", text })`,
      `  }`,
      `  function prunePressure(sessionID: string) {`,
      `    pressure.delete(sessionID)`,
      `  }`,
    ],
    points: { context: 'pressureContext' },
    prune: 'prunePressure',
    history: true,
    fsImports: ['readFileSync'],
  }
}

function compactUnit() {
  return {
    prelude: [`const COMPACT = HOOKS.filter((h) => h.intent === "compact-instructions")`],
    setup: [
      `  // Script stdout joins the summarizer's system prompt. Never sets`,
      `  // event.result: compaction is neither replaced nor blocked.`,
      `  async function compactInstructions(event: any) {`,
      `    if (!Array.isArray(event.system)) return`,
      `    let trigger = "unknown"`,
      `    if (event.sessionID) {`,
      `      try {`,
      `        const history = await sessionHistory(event)`,
      `        let reason: unknown`,
      `        for (let i = history.length - 1; i >= 0; i--) {`,
      `          const m = history[i]`,
      `          if (m?.type === "compaction" && m.status === "running") { reason = m.reason; break }`,
      `        }`,
      `        if (reason === "auto" || reason === "manual") trigger = reason`,
      `      } catch {}`,
      `    }`,
      `    for (const hook of COMPACT) {`,
      `      const r = await runHookScript(hook.id, JSON.stringify({ event: "compact-instructions", cwd, trigger }))`,
      `      if (r?.code === 0 && r.stdout) event.system.push({ type: "text", text: r.stdout })`,
      `    }`,
      `  }`,
    ],
    points: { compaction: 'compactInstructions' },
    history: true,
  }
}

function envUnit(pluginName) {
  return {
    prelude: [`const ENVIRONMENT = HOOKS.filter((h) => h.intent === "environment-export")`],
    setup: [
      `  async function envCreate(event: any) {`,
      `    for (const hook of ENVIRONMENT) {`,
      `      const r = await runHookScript(hook.id, JSON.stringify({ event: "environment-export", cwd: event.cwd }))`,
      `      if (!r || r.code !== 0 || !r.stdout) continue`,
      `      try {`,
      `        const values = JSON.parse(r.stdout)`,
      `        if (!values || Array.isArray(values) || typeof values !== "object" || !Object.entries(values).every(([key, value]) => /^[A-Za-z_][A-Za-z0-9_]*$/.test(key) && typeof value === "string")) throw new Error("invalid environment response")`,
      `        Object.assign(event.env, values)`,
      `      } catch (error) { console.error("[${pluginName}] environment-export:", error) }`,
      `    }`,
      `  }`,
    ],
    points: { 'create.before': 'envCreate' },
  }
}

function sharedPrelude(pluginName, hooks) {
  const hookTable = hooks
    .map(
      (h) =>
        `  { id: ${JSON.stringify(h.id)}, intent: ${JSON.stringify(h.intent)},` +
        ` matcher: ${JSON.stringify(h.matcher)}, ifExpr: ${JSON.stringify(h.if)} },`,
    )
    .join('\n')
  const lines = [
    `type Hook = {`,
    `  id: string`,
    `  intent: string`,
    `  matcher: string | null`,
    `  ifExpr: string | null`,
    `}`,
    ``,
    `const HOOKS: Hook[] = [`,
    hookTable,
    `]`,
    ``,
    `// Resolve this plugin's real location so the hook scripts are found after`,
    `// the symlink into ~/.config/opencode/plugins/:`,
    `// <plugin>/opencode/plugin.ts -> <plugin>/hooks/bin/<id>.sh`,
    `const PLUGIN_ROOT = join(dirname(realpathSync(fileURLToPath(import.meta.url))), "..")`,
    `const BIN_DIR = join(PLUGIN_ROOT, "hooks", "bin")`,
    ``,
    `// OpenCode tool names -> Claude tool names. Matching is case-insensitive;`,
    `// the candidates let Claude-cased matchers (Edit|Write|MultiEdit, Bash,`,
    `// Task|Agent) keep firing on the equivalent OpenCode tools.`,
    `const TOOL_ALIASES: Record<string, string[]> = {`,
    `  shell: ["Bash"],`,
    `  edit: ["Edit", "MultiEdit"],`,
    `  write: ["Write"],`,
    `  read: ["Read"],`,
    `  glob: ["Glob"],`,
    `  grep: ["Grep"],`,
    `  subagent: ["Task", "Agent"],`,
    `  todowrite: ["TodoWrite"],`,
    `  webfetch: ["WebFetch"],`,
    `  websearch: ["WebSearch"],`,
    `  question: ["AskUserQuestion"],`,
    `}`,
    ``,
    `// Canonical stdin carries Claude Code tool naming (the vocabulary`,
    `// hooks.src.yaml matchers and hook scripts are written against). The`,
    `// OpenCode adapter normalizes the OpenCode tool name to it, so hook`,
    `// scripts see identical \`tool\` values from both harnesses.`,
    `const CANONICAL_TOOL: Record<string, string> = {`,
    `  shell: "Bash",`,
    `  edit: "Edit",`,
    `  write: "Write",`,
    `  read: "Read",`,
    `  glob: "Glob",`,
    `  grep: "Grep",`,
    `  subagent: "Task",`,
    `  todowrite: "TodoWrite",`,
    `  webfetch: "WebFetch",`,
    `  websearch: "WebSearch",`,
    `  question: "AskUserQuestion",`,
    `}`,
    ``,
    `function canonicalTool(tool: string): string {`,
    `  return CANONICAL_TOOL[String(tool).toLowerCase()] ?? tool`,
    `}`,
    ``,
    `const ARGUMENT_NAMES: Record<string, string> = { path: "file_path", oldString: "old_string", newString: "new_string", replaceAll: "replace_all" }`,
    `const FILE_TOOLS = ["edit", "write", "read"]`,
    `// Canonical file_path is absolute: mirror OpenCode 2.2.4 FileAccess.resolvePath.`,
    `function resolveFilePath(directory: string, input: unknown): unknown {`,
    `  if (typeof input !== "string" || input === "") return input`,
    `  const home = process.env.OPENCODE_TEST_HOME ?? homedir()`,
    `  return resolve(directory, input === "~" ? home : input.startsWith("~/") ? join(home, input.slice(2)) : input)`,
    `}`,
    `function canonicalArgs(tool: string, args: any, directory: string): any {`,
    `  if (!FILE_TOOLS.includes(String(tool).toLowerCase())) return args ?? {}`,
    `  return Object.fromEntries(Object.entries(args ?? {}).map(([k, v]) => k === "path" ? ["file_path", resolveFilePath(directory, v)] : [ARGUMENT_NAMES[k] ?? k, v]))`,
    `}`,
    `function nativePatch(tool: string, patch: any): any {`,
    `  if (!FILE_TOOLS.includes(String(tool).toLowerCase())) return patch`,
    `  const reverse = Object.fromEntries(Object.entries(ARGUMENT_NAMES).map(([k, v]) => [v, k]))`,
    `  return Object.fromEntries(Object.entries(patch).map(([k, v]) => [reverse[k] ?? k, v]))`,
    `}`,
    `function validGuard(value: any): boolean {`,
    `  return value && !Array.isArray(value) && ["allow", "deny"].includes(value.decision)`,
    `    && (value.reason === undefined || typeof value.reason === "string")`,
    `    && (value.patch === undefined || (value.patch !== null && typeof value.patch === "object" && !Array.isArray(value.patch)))`,
    `}`,
    ``,
    `function matcherApplies(matcher: string | null, tool: string): boolean {`,
    `  if (!matcher || matcher === "*") return true`,
    `  const candidates = [tool, ...(TOOL_ALIASES[String(tool).toLowerCase()] ?? [])]`,
    `  let re: RegExp`,
    `  try {`,
    `    re = new RegExp(\`^(?:\${matcher})$\`, "i")`,
    `  } catch {`,
    `    console.error("[${pluginName}] unparseable matcher, failing open:", matcher)`,
    `    return true`,
    `  }`,
    `  return candidates.some((c) => re.test(c))`,
    `}`,
    ``,
  ]
  if (hooks.some((h) => h.if)) {
    lines.push(
      `// An \`if\` expression is a jq program evaluated against the canonical args;`,
      `// jq -e exits 0 exactly when the result is truthy. Any other outcome`,
      `// (falsy result, no output, error) skips the hook — same semantics as the`,
      `// Claude wrapper, and the script's own defenses remain the real guard.`,
      `function ifApplies(ifExpr: string | null, args: unknown): Promise<boolean> {`,
      `  if (!ifExpr) return Promise.resolve(true)`,
      `  return runCapture("jq", ["-e", ifExpr], JSON.stringify(args ?? {}))`,
      `    .then((r) => r !== null && r.code === 0)`,
      `    .catch(() => false)`,
      `}`,
      ``,
    )
  } else {
    lines.push(
      `function ifApplies(_ifExpr: string | null, _args: unknown): Promise<boolean> {`,
      `  return Promise.resolve(true) // no if-expressions declared`,
      `}`,
      ``,
    )
  }
  lines.push(
    `function runCapture(cmd: string, argv: string[], stdinData: string, timeoutMs?: number) {`,
    `  return new Promise<{ code: number; stdout: string; timedOut?: boolean } | null>((resolve) => {`,
    `    try {`,
    `      const child = spawn(cmd, argv)`,
    `      let out = ""`,
    `      let settled = false`,
    `      const done = (r: { code: number; stdout: string; timedOut?: boolean } | null) => {`,
    `        if (!settled) { settled = true; resolve(r) }`,
    `      }`,
    `      const timer = timeoutMs === undefined ? undefined : setTimeout(() => {`,
    `        child.kill("SIGKILL")`,
    `        done({ code: -1, stdout: "", timedOut: true })`,
    `      }, timeoutMs)`,
    `      child.stdout?.on("data", (d: Buffer) => { out += d.toString() })`,
    `      child.stderr?.on("data", (d: Buffer) => { process.stderr.write(d) })`,
    `      child.on("error", (err: Error) => {`,
    `        clearTimeout(timer)`,
    `        console.error("[${pluginName}] spawn failed:", cmd, err)`,
    `        done(null)`,
    `      })`,
    `      child.on("close", (code: number | null) => { clearTimeout(timer); done({ code: code ?? -1, stdout: out }) })`,
    `      child.stdin?.on("error", () => {})`,
    `      child.stdin?.end(stdinData)`,
    `    } catch (err) {`,
    `      console.error("[${pluginName}] spawn failed:", cmd, err)`,
    `      resolve(null)`,
    `    }`,
    `  })`,
    `}`,
    ``,
    `function runHookScript(id: string, stdinData: string, timeoutMs?: number) {`,
    `  return runCapture("sh", [join(BIN_DIR, id + ".sh")], stdinData, timeoutMs)`,
    `}`,
  )
  return lines
}

// Module-scope helpers for execute.after: the model-visible result text and
// hint append across V2 result shapes (content array, string, or absent).
const RESULT_PRELUDE = [
  ``,
  `function resultText(result: any): string {`,
  `  const content = result?.content`,
  `  if (typeof content === "string") return content`,
  `  if (Array.isArray(content)) {`,
  `    return content.filter((part: any) => part?.type === "text" && typeof part.text === "string").map((part: any) => part.text).join("\\n")`,
  `  }`,
  `  const output = result?.output`,
  `  return typeof output === "string" ? output : JSON.stringify(output ?? null)`,
  `}`,
  ``,
  `function appendTexts(event: any, texts: string[]): void {`,
  `  if (!event.result || typeof event.result !== "object") event.result = {}`,
  `  const result = event.result`,
  `  const parts = texts.map((text) => ({ type: "text", text }))`,
  `  if (Array.isArray(result.content)) result.content = [...result.content, ...parts]`,
  `  else if (typeof result.content === "string") result.content = result.content + texts.join("")`,
  `  else result.content = [{ type: "text", text: resultText(result) }, ...parts]`,
  `}`,
]

function composeRegistrations(units) {
  const lines = []
  for (const [point, intents] of Object.entries(HOOK_POINT_ORDER)) {
    const fns = intents.map((intent) => units.get(intent)?.points[point]).filter(Boolean)
    if (fns.length === 0) continue
    lines.push(`  await ${HOOK_POINT_TARGET[point]}(${JSON.stringify(point)}, async (event: any) => {`)
    if (point === 'execute.after') {
      lines.push(`    const snapshot = event.status === "completed" ? resultText(event.result) : null`)
      for (const fn of fns) lines.push(`    await ${fn}(event, snapshot)`)
    } else {
      for (const fn of fns) lines.push(`    await ${fn}(event)`)
    }
    lines.push(`  })`)
  }
  return lines
}

export function emitOpenCodePluginTs(pluginName, hooks, opencodeTools = []) {
  const customTools = emitOpenCodeTools(pluginName, opencodeTools)
  const units = new Map()
  for (const intent of Object.keys(OPENCODE_UNITS)) {
    if (hooks.some((h) => h.intent === intent)) units.set(intent, OPENCODE_UNITS[intent](pluginName, hooks))
  }
  const hasHooks = hooks.length > 0
  const hasAfter = [...units.values()].some((u) => u.points['execute.after'])
  const prunes = [...units.values()].map((u) => u.prune).filter(Boolean)
  const hasHistory = [...units.values()].some((u) => u.history)

  const lines = []
  lines.push(opencodeTools.length > 0
    ? `// Generated by scripts/build.mjs for ${pluginName} — DO NOT EDIT.`
    : `// Generated by scripts/build.mjs for ${pluginName} from hooks.src.yaml — DO NOT EDIT.`)
  lines.push(`// OpenCode V2 adapter for the canonical hook contract. Runs the same hook`)
  lines.push(`// scripts as the Claude adapter (hooks/bin/<id>.sh) and registers them on`)
  lines.push(`// V2 hook points: tool execute.before (guard, pre-tool hint), tool`)
  lines.push(`// execute.after (hints), session context (startup context), shell`)
  lines.push(`// create.before (environment). Verified against OpenCode 2.2.4.`)
  if (hasHooks || customTools.needsSpawn) lines.push(`import { spawn } from "node:child_process"`)
  const fsImports = [...new Set([...(hasHooks ? ['realpathSync'] : []), ...[...units.values()].flatMap((u) => u.fsImports ?? []), ...customTools.fsImports])].sort()
  const pathImports = [...new Set([...(hasHooks ? ['dirname', 'join', 'resolve'] : []), ...customTools.pathImports])].sort()
  if (fsImports.length > 0) lines.push(`import { ${fsImports.join(', ')} } from "node:fs"`)
  if (pathImports.length > 0) lines.push(`import { ${pathImports.join(', ')} } from "node:path"`)
  const osImport = `import { homedir } from "node:os"`
  if (hasHooks && !customTools.imports.includes(osImport)) lines.push(osImport)
  if (hasHooks) lines.push(`import { fileURLToPath } from "node:url"`)
  lines.push(...customTools.imports)
  lines.push(``)
  if (hasHooks) {
    lines.push(...sharedPrelude(pluginName, hooks))
    lines.push(``)
    for (const unit of units.values()) lines.push(...unit.prelude)
    if (hasHistory) lines.push(...HISTORY_PRELUDE)
    if (hasAfter) lines.push(...RESULT_PRELUDE)
  }
  if (customTools.moduleCode) {
    lines.push(``)
    lines.push(customTools.moduleCode)
  }
  lines.push(``)
  lines.push(`async function setup(ctx: any) {`)
  lines.push(`  const cwd = ctx.location?.directory || process.cwd()`)
  if (hasHistory) {
    lines.push(``)
    lines.push(...HISTORY_SETUP)
  }
  for (const unit of units.values()) {
    lines.push(``)
    lines.push(...unit.setup)
  }
  if (customTools.setupCode) {
    lines.push(``)
    lines.push(customTools.setupCode)
  }
  const registrations = composeRegistrations(units)
  if (registrations.length > 0) {
    lines.push(``)
    lines.push(...registrations)
  }
  if (prunes.length > 0) {
    lines.push(``)
    lines.push(`  const controller = new AbortController()`)
    lines.push(`  void (async () => {`)
    lines.push(`    try {`)
    lines.push(`      for await (const e of ctx.event.subscribe({ signal: controller.signal })) {`)
    lines.push(`        if (e?.type !== "session.deleted") continue`)
    lines.push(`        const sessionID = e.data?.sessionID`)
    lines.push(`        if (typeof sessionID !== "string") continue`)
    for (const prune of prunes) lines.push(`        ${prune}(sessionID)`)
    lines.push(`      }`)
    lines.push(`    } catch (error) {`)
    lines.push(`      if (!controller.signal.aborted) console.error("[${pluginName}] event subscription ended:", error)`)
    lines.push(`    }`)
    lines.push(`  })()`)
  }
  lines.push(``)
  lines.push(`  return async () => {`)
  if (prunes.length > 0) lines.push(`    controller.abort()`)
  if (customTools.cleanupCode) lines.push(customTools.cleanupCode)
  lines.push(`  }`)
  lines.push(`}`)
  lines.push(``)
  lines.push(`export default { id: ${JSON.stringify(pluginName + '-hooks')}, setup }`)
  lines.push(``)
  return lines.join('\n')
}
