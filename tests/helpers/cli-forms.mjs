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
