// Canonical frontmatter parsing and validation for skills, commands, and
// agents. Strict: unknown keys fail naming file and key; every invalid value
// fails naming file and value. See docs/specs/2026-09-16-multi-harness-plugin
// design.md "Data Models" for the schemas.
//
// `user-invocable` is a Claude-only passthrough carried from the live plugin
// trees (it predates this spec); dropping it would change Claude behavior,
// so the canonical schema accepts it for skills.

import { parseFrontmatter, parseListDocument, parseBool, unquote } from './yaml.mjs'
import { SUPPORTED_HARNESSES } from './harnesses.mjs'

export class ValidationError extends Error {
  constructor(file, message) {
    super(`${file}: ${message}`)
    this.name = 'ValidationError'
  }
}

const KEBAB_RE = /^[a-z0-9]+(-[a-z0-9]+)*$/
const CLAUDE_MODELS = new Set(['sonnet', 'opus', 'haiku', 'fable'])
const OPENCODE_MODEL_RE = /^[^/\s]+\/\S+$/
const AGY_MODELS = new Set(['flash', 'flash_lite', 'pro'])

// Patterns forbidden in skill bodies (skills are argument-free; OpenCode
// skills substitute nothing). Commands allow all of these.
const SKILL_BODY_PATTERNS = [
  { re: /\$ARGUMENTS/, label: '$ARGUMENTS' },
  { re: /\$(\d+)\b/, label: 'positional argument $N' },
  { re: /(^|[^\p{L}\p{N}_])!(?:`|[\p{L}_][\p{L}\p{N}_-]*)/u, label: '!cmd inline execution' },
  // A word-like character before @ identifies email/URL address text rather
  // than Claude's @file token. Slash is included so URL paths such as
  // https://example.test/@scope/package remain ordinary content. The token
  // itself is delimiter-based so non-ASCII filenames remain detectable.
  { re: /(^|[^\p{L}\p{N}\p{M}._%+\/-])@[^\s`<>()\[\]{}'",;:!?]+/u, label: '@file reference' },
]

export function validateSkillBody(file, body) {
  for (const { re, label } of SKILL_BODY_PATTERNS) {
    const match = body.match(re)
    if (match) {
      throw new ValidationError(
        file,
        `skill body contains ${label} (${JSON.stringify(match[0])}) — skills are argument-free;` +
          ' use a command (src/<plugin>/commands/<name>.src.md) for argument-taking prompts',
      )
    }
  }
}

const SCHEMA = {
  skill: {
    required: ['name', 'description'],
    optional: ['disable-model-invocation', 'user-invocable', 'allowed-tools', 'context', 'claude-model', 'harnesses'],
    bools: ['disable-model-invocation', 'user-invocable'],
  },
  command: {
    required: ['name', 'description'],
    optional: [
      'argument-hint', 'agent',
      'claude-model', 'opencode-model',
    ],
    bools: [],
  },
  agent: {
    required: ['name', 'description'],
    optional: [
      'claude-model', 'opencode-model', 'agy-model', 'tools', 'memory', 'color',
    ],
    bools: [],
  },
}

function stringScalar(raw, file, key) {
  const quoted = raw.startsWith('"') || raw.startsWith("'")
  if (!quoted && (/^(?:true|false|null|~|[-+]?\d+(?:\.\d+)?(?:e[-+]?\d+)?|[+-]?\.(?:inf|nan))$/i.test(raw) || /^[\[\]{}&*!|>]/.test(raw))) {
    throw new ValidationError(file, `key '${key}' must be a string; quote the value ${JSON.stringify(raw)}`)
  }
  try { return unquote(raw) } catch {
    throw new ValidationError(file, `key '${key}' has an invalid quoted scalar ${JSON.stringify(raw)}`)
  }
}

function validateModelField(raw, field, file) {
  if (field === 'claude-model') {
    if (!CLAUDE_MODELS.has(raw)) {
      throw new ValidationError(
        file,
        `claude-model must be one of sonnet|opus|haiku|fable, got ${JSON.stringify(raw)}` +
          ' (no explicit inherit support; omit the field to use the harness default)',
      )
    }
  } else if (field === 'agy-model') {
    if (!AGY_MODELS.has(raw)) {
      throw new ValidationError(
        file,
        `agy-model must be one of flash|flash_lite|pro, got ${JSON.stringify(raw)}` +
          ' (no explicit inherit support; omit the field to use the harness default)',
      )
    }
  } else {
    if (!OPENCODE_MODEL_RE.test(raw)) {
      throw new ValidationError(
        file,
        `opencode-model must be a provider/model-id, got ${JSON.stringify(raw)}` +
          ' (no explicit inherit support; omit the field to use the harness default)',
      )
    }
  }
}

// Load and validate one canonical markdown source.
// `kind` is 'skill' | 'command' | 'agent'. Returns a descriptor:
//   { kind, file, name, description, body, raw: Map<key,rawScalar>,
//     boolean: Map<key,bool>, claudeModel, opencodeModel, agyModel,
//     context, harnesses }
export function loadMarkdownSource(kind, file, text) {
  const schema = SCHEMA[kind]
  let fm
  try {
    fm = parseFrontmatter(text, file)
  } catch (err) {
    throw new ValidationError(file, err.message.replace(`${file}: `, ''))
  }

  const raw = new Map()
  for (const e of fm.entries) raw.set(e.key, e.raw)

  for (const key of raw.keys()) {
    if (!schema.required.includes(key) && !schema.optional.includes(key)) {
      throw new ValidationError(file, `unknown ${kind} frontmatter key '${key}'`)
    }
  }
  for (const key of schema.required) {
    if (!raw.has(key)) throw new ValidationError(file, `missing required frontmatter key '${key}'`)
  }
  for (const [key, value] of raw) {
    if (!schema.bools.includes(key)) stringScalar(value, file, key)
  }

  const name = unquote(raw.get('name'))
  if (!KEBAB_RE.test(name) || name.length > 64) {
    throw new ValidationError(
      file,
      `name must be kebab-lowercase (lowercase alphanumerics joined by single hyphens), got ${JSON.stringify(name)}`,
    )
  }
  const description = unquote(raw.get('description'))
  if (description.trim() === '' || description.length > 1024) {
    throw new ValidationError(file, 'description must contain 1–1024 characters')
  }

  const bools = new Map()
  for (const key of schema.bools) {
    if (raw.has(key)) {
      try {
        bools.set(key, parseBool(raw.get(key), file, key))
      } catch (err) {
        throw new ValidationError(file, err.message.replace(`${file}: `, ''))
      }
    }
  }

  for (const field of ['claude-model', 'opencode-model', 'agy-model']) {
    if (raw.has(field)) validateModelField(unquote(raw.get(field)), field, file)
  }

  if (kind === 'agent' && raw.has('memory') && !['project', 'local'].includes(unquote(raw.get('memory')))) {
    throw new ValidationError(file, `memory must be project|local, got ${JSON.stringify(raw.get('memory'))}`)
  }
  if (kind === 'command' && /\$0\b/.test(fm.body)) {
    throw new ValidationError(file, 'canonical command positions start at $1; $0 is Claude output syntax')
  }

  let context = null
  let harnesses = null
  if (kind === 'skill') {
    if (raw.has('context')) {
      context = unquote(raw.get('context'))
      if (context !== 'fork') throw new ValidationError(file, `context must be fork, got "${context}"`)
    }
    if (raw.has('harnesses')) harnesses = parseHarnesses(raw.get('harnesses'), file)
    validateSkillBody(file, fm.body)
  }

  return {
    kind,
    file,
    name,
    description,
    body: fm.body,
    raw,
    bools,
    claudeModel: raw.has('claude-model') ? unquote(raw.get('claude-model')) : null,
    opencodeModel: raw.has('opencode-model') ? unquote(raw.get('opencode-model')) : null,
    agyModel: raw.has('agy-model') ? unquote(raw.get('agy-model')) : null,
    context,
    harnesses,
  }
}

// Skill `harnesses`: space- or comma-separated harness IDs, source order kept.
function parseHarnesses(raw, file) {
  const ids = unquote(raw).split(/[\s,]+/).filter(Boolean)
  const expected = SUPPORTED_HARNESSES.join('|')
  if (ids.length === 0) throw new ValidationError(file, `harnesses must list one or more of ${expected}, got "${raw}"`)
  const seen = new Set()
  for (const id of ids) {
    if (!SUPPORTED_HARNESSES.includes(id)) {
      throw new ValidationError(file, `harnesses names unknown harness "${id}" (expected ${expected})`)
    }
    if (seen.has(id)) throw new ValidationError(file, `harnesses repeats harness "${id}"`)
    seen.add(id)
  }
  return Object.freeze(ids)
}

// Load hooks.src.yaml entries. Returns a list of validated declarations.
export function loadHooksYaml(file, text) {
  let items
  try {
    items = parseListDocument(text, file)
  } catch (err) {
    throw new ValidationError(file, err.message.replace(`${file}: `, ''))
  }
  const INTENTS = new Set(['startup-context', 'pre-tool-guard', 'post-tool-hint', 'pre-tool-hint', 'environment-export',
    'context-pressure-hint', 'compact-instructions'])
  const KEYS = new Set(['id', 'intent', 'matcher', 'if', 'remaining'])
  const TOOL_INTENTS = new Set(['pre-tool-guard', 'post-tool-hint', 'pre-tool-hint'])
  const seen = new Set()
  const hooks = []
  for (const entries of items) {
    for (const entry of entries) {
      if (entry.key === 'at') {
        throw new ValidationError(file, 'hooks.src.yaml key at was replaced by remaining (tokens left before compaction)')
      }
      if (!KEYS.has(entry.key)) {
        throw new ValidationError(file, `unknown hooks.src.yaml key '${entry.key}'`)
      }
    }
    // `remaining` is numeric, so it bypasses stringScalar's quote-numbers rule.
    const map = new Map(entries.map((e) => [
      e.key,
      e.key === 'remaining' && !/^["']/.test(e.raw) ? e.raw : stringScalar(e.raw, file, e.key),
    ]))
    if (!map.has('id')) throw new ValidationError(file, 'hook entry missing required key id')
    if (!map.has('intent')) throw new ValidationError(file, `hook '${map.get('id')}' missing required key intent`)
    const id = map.get('id')
    if (!KEBAB_RE.test(id)) {
      throw new ValidationError(file, `hook id must be kebab-lowercase, got ${JSON.stringify(id)}`)
    }
    if (seen.has(id)) throw new ValidationError(file, `duplicate hook id '${id}'`)
    seen.add(id)
    const intent = map.get('intent')
    if (!INTENTS.has(intent)) {
      throw new ValidationError(
        file,
        `hook '${id}': intent must be one of ${[...INTENTS].join('|')}, got ${JSON.stringify(intent)}`,
      )
    }
    if (!TOOL_INTENTS.has(intent) && (map.has('matcher') || map.has('if'))) {
      throw new ValidationError(
        file,
        `hook '${id}': matcher/if apply only to the tool intents (${[...TOOL_INTENTS].join(', ')}), not '${intent}'`,
      )
    }
    if (intent === 'context-pressure-hint') {
      if (!map.has('remaining')) {
        throw new ValidationError(file, `hook '${id}': context-pressure-hint requires remaining (tokens left, positive integer)`)
      }
      if (!/^[1-9][0-9]{0,8}$/.test(map.get('remaining'))) {
        throw new ValidationError(
          file,
          `hook '${id}': remaining must be a positive integer token count below 1000000000, got "${map.get('remaining')}"`,
        )
      }
    } else if (map.has('remaining')) {
      throw new ValidationError(file, `hook '${id}': remaining applies only to context-pressure-hint, not '${intent}'`)
    }
    if (map.has('matcher') && map.get('matcher') !== '*') {
      try { new RegExp(map.get('matcher')) } catch {
        throw new ValidationError(file, `hook '${id}': invalid matcher ${JSON.stringify(map.get('matcher'))}`)
      }
    }
    const hook = {
      id,
      intent,
      matcher: map.get('matcher') ?? null,
      if: map.get('if') ?? null,
    }
    if (intent === 'context-pressure-hint') hook.remaining = Number(map.get('remaining'))
    hooks.push(hook)
  }
  return hooks
}
