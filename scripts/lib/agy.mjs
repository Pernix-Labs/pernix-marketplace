// agy (Antigravity CLI) emitters: plugin manifest, agents, tool and matcher
// translation. Pure functions over canonical descriptors. See
// docs/specs/2026-10-25-antigravity-harness design.md C3.

import { jsonPretty, renderFrontmatter } from './emit.mjs'
import { ValidationError } from './frontmatter.mjs'
import { unquote } from './yaml.mjs'

// --------------------------- plugin metadata ---------------------------

export function emitAgyPluginJson(meta) {
  return jsonPretty({ name: meta.name, description: meta.description })
}

// --------------------------- tools ---------------------------

export const AGY_TOOL_ALIASES = Object.freeze({
  Read: 'read_file',
  Write: 'write_file',
  Edit: 'edit_file',
  MultiEdit: 'edit_file',
  Bash: 'run_command',
  Grep: 'grep_search',
  Glob: 'find_by_name',
  LS: 'list_dir',
  Agent: 'invoke_subagent',
  Task: 'invoke_subagent',
  WebFetch: 'read_url_content',
  WebSearch: 'search_web',
  AskUserQuestion: 'ask_question',
  TaskCreate: 'manage_task',
  TaskGet: 'manage_task',
  TaskUpdate: 'manage_task',
  TaskList: 'manage_task',
})

// Canonical tools with no agy equivalent, dropped silently.
export const AGY_OMITTED_TOOLS = Object.freeze(['ToolSearch', 'Skill'])

// Matches the Claude/OpenCode all-tools default. The API-key route lacks
// grep_search, find_by_name, list_dir, read_url_content (design V4).
export const AGY_DEFAULT_TOOLS = Object.freeze([
  'read_file',
  'write_file',
  'edit_file',
  'run_command',
  'grep_search',
  'find_by_name',
  'list_dir',
  'invoke_subagent',
  'manage_task',
  'send_message',
  'schedule',
  'search_web',
  'read_url_content',
  'ask_question',
])

// Canonical `tools` → native names, de-duplicated in first-seen order.
// agy breaks an agent at runtime on an unknown tool, so unmapped names fail.
export function agyTools(source) {
  if (!source.raw.has('tools')) return [...AGY_DEFAULT_TOOLS]
  const out = []
  for (const tool of unquote(source.raw.get('tools')).split(/[\s,]+/).filter(Boolean)) {
    if (AGY_OMITTED_TOOLS.includes(tool)) continue
    if (!Object.hasOwn(AGY_TOOL_ALIASES, tool)) {
      throw new ValidationError(source.file, `tool '${tool}' has no agy equivalent`)
    }
    const native = AGY_TOOL_ALIASES[tool]
    if (!out.includes(native)) out.push(native)
  }
  return out
}

// --------------------------- agents ---------------------------

// agy agent: name, description, model from agy-model, native tools flow
// list. Every other canonical key is dropped.
export function emitAgyAgent(source, body = source.body) {
  const pairs = [
    ['name', source.raw.get('name')],
    ['description', source.raw.get('description')],
    ['model', source.agyModel],
    ['tools', `[${agyTools(source).join(', ')}]`],
  ]
  return renderFrontmatter(pairs) + body
}

// --------------------------- hook matchers ---------------------------

// MultiEdit is an alias only: agy declares no multi-edit tool (design V4).
export const AGY_MATCHER_ALIASES = Object.freeze({
  Edit: 'edit_file',
  MultiEdit: 'edit_file',
  Write: 'write_file',
  Read: 'read_file',
  Bash: 'run_command',
})

const MATCHER_ALTERNATION_RE = /^[A-Za-z_][A-Za-z0-9_]*(\|[A-Za-z_][A-Za-z0-9_]*)*$/

// Canonical matcher → native matcher. null = match all; undefined = no name
// maps (caller drops the declaration). Only `Name(|Name)*` is translatable.
export function agyMatcher(matcher, file = 'hooks.src.yaml') {
  if (matcher === undefined || matcher === null || matcher === '*') return null
  if (!MATCHER_ALTERNATION_RE.test(matcher)) {
    throw new ValidationError(file, `matcher ${JSON.stringify(matcher)} is not a tool-name alternation; agy cannot translate it`)
  }
  const out = []
  for (const name of matcher.split('|')) {
    const native = Object.hasOwn(AGY_MATCHER_ALIASES, name) ? AGY_MATCHER_ALIASES[name] : undefined
    if (native !== undefined && !out.includes(native)) out.push(native)
  }
  return out.length === 0 ? undefined : out.join('|')
}
