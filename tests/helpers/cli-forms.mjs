import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

// Command word lists of `crates/pernix-cli/src/forms.rs`, read as text only.
export const FORM_WORDS = [...readFileSync(fileURLToPath(new URL('../../crates/pernix-cli/src/forms.rs', import.meta.url)), 'utf8')
  .matchAll(/&\[((?:"[^"]*",?\s*)+)\]/g)]
  .map((m) => [...m[1].matchAll(/"([^"]*)"/g)].map((w) => w[1]))

// Longest form whose words lead `words`, or undefined.
export function formOf(words) {
  const lead = []
  for (const w of words) { if (!/^[a-z][a-z-]*$/.test(w)) break; lead.push(w) }
  return FORM_WORDS.filter((f) => f.every((w, i) => lead[i] === w)).sort((a, b) => b.length - a.length)[0]
}
