import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const cliText = (file) => readFileSync(fileURLToPath(new URL(`../../crates/pernix-cli/src/${file}`, import.meta.url)), 'utf8')

// Command word lists of `crates/pernix-cli/src/forms.rs`, read as text only.
export const FORM_WORDS = [...cliText('forms.rs')
  .matchAll(/&\[((?:"[^"]*",?\s*)+)\]/g)]
  .map((m) => [...m[1].matchAll(/"([^"]*)"/g)].map((w) => w[1]))

// --- until tasks 4 and 5: expert forms, flags and args, declared here while the CLI does not declare them. ---
// Task 5 deletes this block (EXPERT_ARGS, the FORM_WORDS push, the EXPERT_FLAGS spread and the formArgs merge).
const xf = (required, valued = true) => ({ required, valued })
const EXPERT_ARGS = new Map([
  ['expert add', { flags: new Map([['about', xf(true)], ['persona', xf(false)], ['persona-file', xf(false)], ['reason', xf(false)], ['agent', xf(false)], ['model', xf(false)], ['effort', xf(false)], ['project', xf(false)], ['global', xf(false, false)]]), groups: [['persona', 'persona-file']], positional: { min: 1, max: 1 } }],
  ['expert list', { flags: new Map([['item', xf(false)]]), groups: [], positional: { min: 0, max: 0 } }],
  ['expert show', { flags: new Map(), groups: [], positional: { min: 1, max: 1 } }],
  ['expert ask', { flags: new Map([['item', xf(true)], ['session', xf(false)], ['file', xf(false)], ['allow-changes', xf(false, false)], ['wait', xf(false)]]), groups: [], positional: { min: 2, max: 2 } }],
  ['expert wait', { flags: new Map([['turn', xf(true)], ['wait', xf(false)]]), groups: [], positional: { min: 1, max: 1 } }],
  ['expert stop', { flags: new Map(), groups: [], positional: { min: 1, max: 1 } }],
  ['expert log', { flags: new Map([['item', xf(true)], ['session', xf(false)]]), groups: [], positional: { min: 0, max: 0 } }],
  ['expert verify', { flags: new Map([['item', xf(true)]]), groups: [], positional: { min: 1, max: 1 } }],
])
const EXPERT_FLAGS = [...EXPERT_ARGS.values()].flatMap((a) => [...a.flags.keys()])
FORM_WORDS.push(...[...EXPERT_ARGS.keys()].map((k) => k.split(' ')))
// --- end of the until-tasks-4-and-5 block ---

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
  const flags = new Set(['help', 'version', ...EXPERT_FLAGS])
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
  return new Set((words[0] === 'item' || words[0] === 'role') && words[1] === 'start' ? [...base, ...codesOf('Start')] : base)
}

// Args per form, read from the clap derive tree in cli.rs as text (DD10): `form words joined by ' '` ->
// { flags: Map<name, { required, valued }>, groups: [[a, b]] (one needed), positional: { min, max } }.
// Global flags are in every form. Map keys cover every subcommand path from `Cmd`.
export function formArgs() {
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
  const kebab = (n) => n.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase()
  const empty = () => ({ flags: new Map(), groups: [], positional: { min: 0, max: 0 }, inherit: { flags: new Map(), min: 0, max: 0 }, flatten: [], sub: null })
  // A field list: struct body or inline variant body. `inherit` holds what passes to subcommands: `global = true` flags, positionals.
  const fields = (body) => {
    const out = empty()
    const unless = []
    const longOf = new Map()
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
      const [, name, ty] = f
      const a = attrs
      attrs = ''
      if (a.includes('#[command(flatten)]')) { out.flatten.push(base(ty)); continue }
      if (a.includes('#[command(subcommand)]')) { out.sub = base(ty); continue }
      const optional = /^(?:Option|Vec)</.test(ty) || a.includes('required_unless_present')
      const toggle = /ArgAction::(?:Count|SetTrue)/.test(a)
      if (/#\[arg\((?:[^\]]*[,\s])?long\b/.test(a)) {
        const flag = a.match(/\blong\s*=\s*"([^"]+)"/)?.[1] ?? name.replaceAll('_', '-')
        longOf.set(name, flag)
        const required = /\brequired\s*=\s*true\b/.test(a) || !(optional || ty === 'bool' || toggle || /\bdefault_value/.test(a))
        const spec = { required, valued: !(ty === 'bool' || toggle || /num_args\s*=\s*0\.\.=1/.test(a)) }
        out.flags.set(flag, spec)
        if (/\bglobal\s*=\s*true\b/.test(a)) out.inherit.flags.set(flag, spec)
        const u = a.match(/required_unless_present\s*=\s*"(\w+)"/)
        if (u) unless.push([flag, u[1]])
        continue
      }
      // A positional with `required_unless_present` (spec render <id>) is optional; its pair holds no flag, so no group.
      out.positional.max += ty.startsWith('Vec<') ? Infinity : 1
      if (!optional) out.positional.min++
    }
    for (const [flag, other] of unless) if (longOf.has(other)) out.groups.push([flag, longOf.get(other)])
    out.inherit.min = out.positional.min
    out.inherit.max = out.positional.max
    return out
  }
  // Flattened structs merge once into the field list that names them.
  const structFields = (name) => {
    const f = fields(blocks.get(name).body)
    for (const t of f.flatten) {
      const g = structFields(t)
      for (const [k, v] of g.flags) f.flags.set(k, v)
      f.groups.push(...g.groups)
      f.positional.min += g.positional.min
      f.positional.max += g.positional.max
      if (!f.sub) f.sub = g.sub
    }
    f.flatten = []
    return f
  }
  const map = new Map()
  const visit = (words, f, up) => {
    const flags = new Map([...up.flags, ...f.flags])
    map.set(words.join(' '), { flags, groups: f.groups, positional: { min: up.min + f.positional.min, max: up.max + f.positional.max } })
    if (f.sub) variants(words, f.sub, { flags: new Map([...up.flags, ...f.inherit.flags]), min: up.min + f.inherit.min, max: up.max + f.inherit.max })
  }
  const variants = (words, name, up) => {
    const body = blocks.get(name).body
    let sub = false
    for (let i = 0; i < body.length; i++) {
      const l = body[i]
      if (/^ {4}#\[command\(subcommand\)\]/.test(l)) { sub = true; continue }
      const v = l.match(/^ {4}([A-Z]\w*)(?:\((.+)\))?(,| \{| \{ .* \},)$/)
      if (!v) continue
      const w = [...words, kebab(v[1])]
      // Inline variant `V { f: T },`: one field, given back its trailing comma.
      if (v[3].endsWith('},')) visit(w, fields([`${v[3].slice(3, -3)},`]), up)
      else if (v[3] === ' {') {
        let j = i + 1
        while (!/^ {4}\},?$/.test(body[j])) j++
        visit(w, fields(body.slice(i + 1, j)), up)
        i = j
      } else if (!v[2]) visit(w, empty(), up)
      else if (sub) visit(w, { ...empty(), sub: base(v[2]) }, up)
      else visit(w, structFields(base(v[2])), up)
      sub = false
    }
  }
  variants([], 'Cmd', { flags: fields(blocks.get('Global').body).flags, min: 0, max: 0 })
  for (const [k, a] of EXPERT_ARGS) map.set(k, a) // until tasks 4 and 5
  return map
}

// Long flags per form: `formArgs` flag names plus `help`; `watch` adds its HELP flags.
export function formFlags() {
  const map = new Map([...formArgs()].map(([k, a]) => [k, new Set([...a.flags.keys(), 'help'])]))
  const help = cliText('watch.rs').match(/pub const HELP: &str = "\\\n([\s\S]*?)\n";/)[1]
  for (const m of help.matchAll(/--([a-z][a-z-]*)/g)) map.get('watch').add(m[1])
  return map
}

let ARGS
// Problems of one `pernixCommands` string against its form's args (DD10); `[]` = fine or a reference (form words only).
export function checkArgs(cmd) {
  ARGS ??= formArgs()
  // Global flags, as in 'every command is a CLI form'.
  if (/^--(help|version)$/.test(cmd.trim())) return []
  // A trailing ` # ...` is a shell comment; `[...]` / `[...]...` spans are optional parts, not arguments.
  const tokens = cmd.replace(/\s#(?:\s.*)?$/, '').replace(/\[[^\]]*\](?:\.\.\.)?/g, ' ').split(/\s+/).filter(Boolean)
  const form = formOf(tokens)
  if (!form) return [`not a CLI form: ${cmd}`]
  let k = 0
  // Form words lead; a positional may sit between them (`spec event <id> verify-done`).
  const rest = tokens.filter((t) => !(k < form.length && t === form[k] && ++k))
  if (rest.length === 0) return []
  const args = ARGS.get(form.join(' '))
  const seen = new Set()
  let positionals = 0
  for (let i = 0; i < rest.length; i++) {
    const m = rest[i].match(/^--([a-z][a-z-]*)(=.*)?$/)
    if (!m) { positionals++; continue }
    seen.add(m[1])
    if (!m[2] && args.flags.get(m[1])?.valued) i++
  }
  const out = []
  const { min, max } = args.positional
  if (positionals < min || positionals > max) out.push(`${positionals} positionals, want ${min}..${max}: ${cmd}`)
  // A line without flags is a reference for them (`pernix item create` named in prose with a positional only).
  if (seen.size === 0) return out
  for (const [name, a] of args.flags) if (a.required && !seen.has(name)) out.push(`missing --${name}: ${cmd}`)
  for (const g of args.groups) if (!g.some((x) => seen.has(x))) out.push(`missing one of ${g.map((x) => `--${x}`).join(' | ')}: ${cmd}`)
  return out
}
