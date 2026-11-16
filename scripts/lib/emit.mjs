// Emitters: canonical descriptors → generated file bytes. Deterministic —
// fixed key order, trailing newline, stable file ordering. Byte-identical
// across machines.

import { ValidationError } from './frontmatter.mjs'
import { unquote } from './yaml.mjs'

// --------------------------- shared helpers ---------------------------

// Serialize a JSON object with sorted keys, 2-space indent, trailing newline.
export function jsonPretty(obj) {
  const sorted = sortKeysDeep(obj)
  return JSON.stringify(sorted, null, 2) + '\n'
}

function sortKeysDeep(value) {
  if (Array.isArray(value)) return value.map(sortKeysDeep)
  if (value && typeof value === 'object') {
    const out = {}
    for (const key of Object.keys(value).sort()) out[key] = sortKeysDeep(value[key])
    return out
  }
  return value
}

// Render frontmatter lines from [key, rawScalar] pairs in the given order.
// Emits `---\nkey: value\n...\n---\n`.
export function renderFrontmatter(pairs) {
  let out = '---\n'
  for (const [key, raw] of pairs) {
    if (raw === undefined || raw === null) continue
    out += `${key}: ${raw}\n`
  }
  out += '---\n'
  return out
}

// --------------------------- plugin metadata ---------------------------

// Merge plugin.src.json with the version from src/<plugin>/VERSION into the
// Claude plugin manifest bytes.
export function emitClaudePluginJson(meta, version) {
  return jsonPretty({
    name: meta.name,
    description: meta.description,
    version,
    author: meta.author,
  })
}

// --------------------------- skills ---------------------------

// Claude skill: name, description, then Claude-only passthrough keys, then
// model from claude-model. `harnesses` selects targets and is never emitted.
// OpenCode skill: name and description only (OpenCode ignores the rest, and
// the projection keeps trees minimal).
export function emitSkill(source, harness, body = source.body) {
  const pairs = [['name', source.raw.get('name')], ['description', source.raw.get('description')]]
  if (harness === 'claude') {
    for (const key of ['disable-model-invocation', 'user-invocable', 'allowed-tools', 'context']) {
      if (source.raw.has(key)) pairs.push([key, source.raw.get(key)])
    }
    pairs.push(['model', source.claudeModel])
  }
  return renderFrontmatter(pairs) + body
}

// --------------------------- commands ---------------------------

// Claude positions are zero-based; canonical/OpenCode positions are one-based.
// OpenCode: a native command at commands/<name>.md with agent,
// subtask-free frontmatter and the opencode model pin.
export function emitCommandClaudeSkill(source) {
  const pairs = [
    ['name', source.raw.get('name')],
    ['description', source.raw.get('description')],
    ['argument-hint', source.raw.get('argument-hint')],
    ['agent', source.raw.get('agent')],
    ['model', source.claudeModel],
  ]
  const body = source.body.replace(/\$([1-9]\d*)\b/g, (_, n) => `$${BigInt(n) - 1n}`)
  return renderFrontmatter(pairs) + body
}

export function emitCommandOpenCode(source) {
  const pairs = [
    ['description', source.raw.get('description')],
    ['agent', source.raw.get('agent')],
    ['model', source.opencodeModel],
  ]
  return renderFrontmatter(pairs) + source.body
}

// --------------------------- agents ---------------------------

// Claude agent: name, description, model from claude-model, space-separated
// tools, memory and color passthrough. OpenCode agent: name (filename),
// description, `mode: all` (V2 defaults to primary, which blocks delegation),
// model from opencode-model, V2 `permissions` ruleset (deny all, allow mapped
// tools); memory and color dropped (Claude-only).
export const OPENCODE_PERMISSION_ACTION = {
  Read: 'read',
  Write: 'edit',
  Edit: 'edit',
  MultiEdit: 'edit',
  Bash: 'shell',
  Glob: 'glob',
  Grep: 'grep',
  Task: 'subagent',
  Agent: 'subagent',
  TodoWrite: 'todowrite',
  TaskCreate: 'todowrite',
  TaskGet: 'todowrite',
  TaskUpdate: 'todowrite',
  TaskList: 'todowrite',
  WebFetch: 'webfetch',
  WebSearch: 'websearch',
  AskUserQuestion: 'question',
  Skill: 'skill',
}

// Canonical tools with no OpenCode equivalent, dropped silently.
export const OPENCODE_OMITTED_TOOLS = Object.freeze(['ToolSearch'])

export function emitAgent(source, harness, body = source.body) {
  if (harness === 'claude') {
    const pairs = [
      ['name', source.raw.get('name')],
      ['description', source.raw.get('description')],
      ['model', source.claudeModel],
      ['tools', source.raw.get('tools')],
      ['memory', source.raw.get('memory')],
      ['color', source.raw.get('color')],
    ]
    return renderFrontmatter(pairs) + body
  }
  const tools = source.raw.get('tools')
  let permissions
  if (tools !== undefined) {
    const actions = new Set()
    for (const tool of unquote(tools).split(/[\s,]+/).filter(Boolean)) {
      if (OPENCODE_OMITTED_TOOLS.includes(tool)) continue
      if (!Object.hasOwn(OPENCODE_PERMISSION_ACTION, tool)) throw new ValidationError(source.file, `unknown OpenCode tool ${JSON.stringify(tool)}`)
      actions.add(OPENCODE_PERMISSION_ACTION[tool])
    }
    permissions = JSON.stringify([
      { action: '*', resource: '*', effect: 'deny' },
      ...[...actions].sort().map((action) => ({ action, resource: '*', effect: 'allow' })),
    ])
  }
  const pairs = [
    ['description', source.raw.get('description')],
    ['mode', 'all'],
    ['model', source.opencodeModel],
    ['permissions', permissions],
  ]
  return renderFrontmatter(pairs) + body
}
