// Minimal strict YAML subset for canonical plugin sources. Zero dependencies.
//
// Supports exactly two shapes:
//   1. Flat mapping of single-line scalars (markdown frontmatter):
//        name: value
//        disable-model-invocation: true
//   2. List of flat mappings (hooks.src.yaml):
//        - id: block-adr-edits
//          intent: pre-tool-guard
//          matcher: Edit
//
// Values are kept as raw strings (the exact remainder of the line) so the
// build can re-emit them byte-identically. Bool interpretation is done by
// the caller via `parseBool`.

export class YamlError extends Error {
  constructor(file, message) {
    super(`${file}: ${message}`)
    this.name = 'YamlError'
  }
}

const KEY_RE = /^[A-Za-z][A-Za-z0-9-]*$/

// Split a `key: value` line. Returns null when the line is not an entry.
// The raw value preserves the source bytes after the first `: ` (leading
// spaces beyond the single separator are preserved; trailing CR is stripped).
function splitEntry(line) {
  const idx = line.indexOf(':')
  if (idx === -1) return null
  const key = line.slice(0, idx)
  if (!KEY_RE.test(key)) return null
  let value = line.slice(idx + 1)
  if (value.startsWith(' ')) value = value.slice(1)
  if (value.startsWith('"') || value.startsWith("'")) {
    const quoted = value.match(/^("(?:\\.|[^"\\])*"|'(?:''|[^'])*')(?:\s*(?:#.*)?)$/)
    if (!quoted) return null
    value = quoted[1]
  } else {
    value = value.replace(/\s+#.*$/, '').trimEnd()
  }
  return { key, raw: value }
}

// Parse markdown frontmatter. `text` must start with `---` on the first line.
// Returns { entries: [{ key, raw }], body } where body is the exact text
// after the closing `---` line. Throws YamlError on malformed structure.
export function parseFrontmatter(text, file) {
  const lines = text.split('\n')
  if (lines[0].replace(/\r$/, '') !== '---') {
    throw new YamlError(file, "must start with a '---' frontmatter marker line")
  }
  let end = -1
  for (let i = 1; i < lines.length; i++) {
    if (lines[i].replace(/\r$/, '') === '---') { end = i; break }
  }
  if (end === -1) throw new YamlError(file, "frontmatter has no closing '---' marker")
  const entries = []
  for (let i = 1; i < end; i++) {
    const line = lines[i].replace(/\r$/, '')
    if (line.trim() === '') {
      throw new YamlError(file, `blank line inside frontmatter (line ${i + 1})`)
    }
    const entry = splitEntry(line)
    if (!entry) {
      throw new YamlError(file, `line ${i + 1} is not a 'key: value' entry: ${JSON.stringify(line)}`)
    }
    if (entries.some((e) => e.key === entry.key)) {
      throw new YamlError(file, `duplicate frontmatter key '${entry.key}' (line ${i + 1})`)
    }
    entries.push(entry)
  }
  const body = lines.slice(end + 1).join('\n')
  return { entries, body }
}

// Parse a hooks.src.yaml document: a list of flat mappings. Each item starts
// with `- key: value`; continuation lines are `key: value` at deeper indent.
// Returns [{ key: raw }] per item. Throws YamlError on anything else.
export function parseListDocument(text, file) {
  const items = []
  const lines = text.split('\n')
  let current = null
  for (let i = 0; i < lines.length; i++) {
    let line = lines[i].replace(/\r$/, '')
    const lineNo = i + 1
    // Allow a single trailing blank line; blank lines inside a document fail.
    if (line.trim() === '') {
      if (current === null && line === '' && i === lines.length - 1) continue
      if (line === '' && i === lines.length - 1) continue
      throw new YamlError(file, `blank line inside document (line ${lineNo})`)
    }
    if (line.startsWith('- ')) {
      if (current) items.push(current)
      const entry = splitEntry(line.slice(2))
      if (!entry) throw new YamlError(file, `line ${lineNo} is not a '- key: value' entry`)
      current = [entry]
    } else if (line.startsWith('  ') && current) {
      const entry = splitEntry(line.trim())
      if (!entry) throw new YamlError(file, `line ${lineNo} is not a 'key: value' entry`)
      if (current.some((e) => e.key === entry.key)) {
        throw new YamlError(file, `duplicate key '${entry.key}' in item starting line ${lineNo}`)
      }
      current.push(entry)
    } else {
      throw new YamlError(file, `line ${lineNo} is not a list item: ${JSON.stringify(line)}`)
    }
  }
  if (current) items.push(current)
  return items
}

// Interpret a raw scalar as a boolean. Throws YamlError on anything else.
export function parseBool(raw, file, key) {
  if (raw === 'true') return true
  if (raw === 'false') return false
  throw new YamlError(file, `key '${key}' must be true or false, got ${JSON.stringify(raw)}`)
}

// Unquote a scalar only when it is wrapped in matching single or double
// quotes (used for hooks fields where values are our own identifiers).
export function unquote(raw) {
  if (raw.startsWith('"') && raw.endsWith('"')) return JSON.parse(raw)
  if (raw.startsWith("'") && raw.endsWith("'")) return raw.slice(1, -1).replaceAll("''", "'")
  return raw
}
