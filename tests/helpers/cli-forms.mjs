import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const cliText = (file) => readFileSync(fileURLToPath(new URL(`../../crates/pernix-cli/src/${file}`, import.meta.url)), 'utf8')

// Command word lists of `crates/pernix-cli/src/forms.rs`, read as text only.
export const FORM_WORDS = [...cliText('forms.rs')
  .matchAll(/&\[((?:"[^"]*",?\s*)+)\]/g)]
  .map((m) => [...m[1].matchAll(/"([^"]*)"/g)].map((w) => w[1]))

// Longest form whose words lead `words`, or undefined. A positional (`<id>`, ids) may sit between form words only after a
// two-word lead that a longer form continues, as in `spec event <id> override`; a group word takes no positional.
export function formOf(words) {
  const lead = []
  const continues = () => lead.length > 1 && FORM_WORDS.some((f) => f.length > lead.length && lead.every((w, i) => f[i] === w))
  for (const w of words) {
    if (w.startsWith('-')) break
    if (/^[a-z][a-z-]*$/.test(w)) lead.push(w)
    else if (!continues()) break
  }
  return FORM_WORDS.filter((f) => f.every((w, i) => lead[i] === w)).sort((a, b) => b.length - a.length)[0]
}

// Code text: inline spans and fenced block lines (fences may be indented under a list item).
export function codeTexts(md) {
  const out = []
  const rest = md.replace(/^ *```[^\n]*\n([\s\S]*?)^ *```$/gm, (_, block) => { out.push(...block.split('\n')); return '' })
  for (const m of rest.matchAll(/`([^`\n]+)`/g)) out.push(m[1])
  return out
}

// Each `pernix <args>` in code text; `"$PERNIX_BIN"` counts as `pernix`. A `pernix` inside a quoted argument is text, not a command.
export function pernixCommands(md) {
  const out = []
  // `$(...)` bodies are commands even inside a quoted argument: scan them before quotes are blanked.
  for (const text of codeTexts(md).flatMap((x) => [x, ...[...x.matchAll(/\$\(([^()]*)\)/g)].map((m) => m[1])])) {
    const t = text.replaceAll('"$PERNIX_BIN"', 'pernix').replace(/"[^"]*"|'[^']*'/g, '""')
    // Placeholders may hold `|` (value lists); blank them so the stage split sees only real pipes.
    const u = t.replace(/<[^<>]*>/g, '<x>')
    for (const m of u.matchAll(/(?:^|[\s(])pernix ((?:(?!\bpernix )[^|])*)/g)) out.push(m[1].trim())
  }
  return out
}

// Long flags of every `#[arg(long...)]` field in cli.rs (pub or not, incl. enum variant fields), plus `pernix watch` HELP.
export function declaredFlags() {
  const flags = new Set(['help', 'version'])
  const lines = cliText('cli.rs').split('\n')
  for (let i = 0; i < lines.length; i++) {
    if (!lines[i].includes('#[arg(')) continue
    let attr = lines[i]
    while (!attr.includes(')]')) attr += lines[++i]
    if (!/[(,\s]long\b/.test(attr)) continue
    const explicit = attr.match(/\blong\s*=\s*"([^"]+)"/)
    if (explicit) { flags.add(explicit[1]); continue }
    let j = i + 1
    while (!/^\s*(?:pub )?\w+:/.test(lines[j])) j++
    flags.add(lines[j].match(/^\s*(?:pub )?(\w+):/)[1].replaceAll('_', '-'))
  }
  const help = cliText('watch.rs').match(/pub const HELP: &str = "\\\n([\s\S]*?)\n";/)[1]
  for (const m of help.matchAll(/--([a-z][a-z-]*)/g)) flags.add(m[1])
  return flags
}

const EXIT = cliText('exit.rs')
const codesOf = (name) => [...EXIT.matchAll(new RegExp(`\\b${name}::\\w+ => (\\d+)`, 'g'))].map((m) => Number(m[1]))
const SPEC_CODES = EXIT.match(/pub const SPEC_HELP: &str = "([\s\S]*?)";/)[1].split('\n')
  .flatMap((l) => { const m = l.match(/^\s+(\d+)(?:-(\d+))?\s/); if (!m) return []; const a = Number(m[1]), b = Number(m[2] ?? m[1]); return Array.from({ length: b - a + 1 }, (_, k) => a + k) })

// Exit codes a `pernix <words>` command may return (manuals-on-board DD12), read from exit.rs text.
export function exitFamily(words) {
  if (words[0] === 'worker') return new Set(codesOf('Worker'))
  if (words[0] === 'spec') return new Set(SPEC_CODES)
  const base = [0, ...codesOf('Local'), ...codesOf('ErrorKind')]
  return new Set(words[0] === 'item' && words[1] === 'start' ? [...base, ...codesOf('Start')] : base)
}

// Long flags per form, read from the clap derive tree in cli.rs as text: `form words joined by ' '` -> Set of flags.
// Global flags are in every form; `watch` adds its HELP flags. Map keys cover every subcommand path from `Cmd`.
export function formFlags() {
  const lines = cliText('cli.rs').split('\n')
  const blocks = new Map()
  for (let i = 0; i < lines.length; i++) {
    const m = lines[i].match(/^pub (enum|struct) (\w+)\s*\{/)
    if (!m) continue
    let j = i + 1
    while (lines[j] !== '}') j++
    blocks.set(m[2], { kind: m[1], body: lines.slice(i + 1, j) })
    i = j
  }
  const base = (t) => t.replace(/^(?:Option|Box|Vec)<(.*)>$/, '$1').replace(/^(?:Option|Box|Vec)<(.*)>$/, '$1')
  // A field list: struct body or inline variant body -> { flags, flatten, sub }.
  const fields = (body) => {
    const out = { flags: new Set(), flatten: [], sub: null }
    let attrs = ''
    for (let i = 0; i < body.length; i++) {
      const t = body[i].trim()
      if (t.startsWith('///') || t === '') continue
      if (t.startsWith('#[')) {
        let a = t
        while (!a.endsWith(']')) a += body[++i].trim()
        attrs += a
        continue
      }
      const f = t.match(/^(?:pub )?(\w+): (.+),$/)
      if (!f) continue
      if (attrs.includes('#[command(flatten)]')) out.flatten.push(base(f[2]))
      else if (attrs.includes('#[command(subcommand)]')) out.sub = base(f[2])
      else if (/#\[arg\((?:[^\]]*[,\s])?long\b/.test(attrs)) out.flags.add(attrs.match(/\blong\s*=\s*"([^"]+)"/)?.[1] ?? f[1].replaceAll('_', '-'))
      attrs = ''
    }
    return out
  }
  const map = new Map()
  const kebab = (n) => n.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase()
  const visit = (words, f) => {
    const flags = new Set(f.flags)
    for (const t of f.flatten) for (const x of structFields(t).flags) flags.add(x)
    map.set(words.join(' '), flags)
    if (f.sub) variants(words, f.sub)
  }
  const structFields = (name) => {
    const f = fields(blocks.get(name).body)
    for (const t of f.flatten) for (const x of structFields(t).flags) f.flags.add(x)
    return f
  }
  const variants = (words, name) => {
    const body = blocks.get(name).body
    let sub = false
    for (let i = 0; i < body.length; i++) {
      const l = body[i]
      if (/^ {4}#\[command\(subcommand\)\]/.test(l)) { sub = true; continue }
      const v = l.match(/^ {4}([A-Z]\w*)(?:\((.+)\))?(,| \{| \{ .* \},)$/)
      if (!v) continue
      const w = [...words, kebab(v[1])]
      if (v[3].endsWith('},')) visit(w, fields([v[3].slice(3, -3)]))
      else if (v[3] === ' {') {
        let j = i + 1
        while (!/^ {4}\},?$/.test(body[j])) j++
        visit(w, fields(body.slice(i + 1, j)))
        i = j
      } else if (!v[2]) visit(w, { flags: new Set(), flatten: [], sub: null })
      else if (sub) visit(w, { flags: new Set(), flatten: [], sub: base(v[2]) })
      else visit(w, structFields(base(v[2])))
      sub = false
    }
  }
  variants([], 'Cmd')
  const global = fields(blocks.get('Global').body).flags
  const help = cliText('watch.rs').match(/pub const HELP: &str = "\\\n([\s\S]*?)\n";/)[1]
  for (const m of help.matchAll(/--([a-z][a-z-]*)/g)) map.get('watch').add(m[1])
  for (const s of map.values()) for (const g of [...global, 'help']) s.add(g)
  return map
}
