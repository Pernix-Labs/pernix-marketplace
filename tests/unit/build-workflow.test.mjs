import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

// Line-structural checks, as in release-workflow.test.mjs: the repo has no YAML parser and adds none.
const REPO = fileURLToPath(new URL('../../', import.meta.url))
const KEYS = ['env', 'runs-on', 'timeout-minutes', 'strategy']
const indent = (l) => l.length - l.trimStart().length

// Job name -> lines of its job-level KEYS entries (key line plus nested block).
function jobKeyLines(file) {
  const lines = readFileSync(join(REPO, file), 'utf8').split('\n')
  const start = lines.indexOf('jobs:')
  assert.ok(start >= 0, `${file}: jobs missing`)
  const out = new Map()
  let job = null
  let inKey = false
  for (let i = start + 1; i < lines.length && (lines[i] === '' || indent(lines[i]) > 0); i++) {
    const l = lines[i]
    const m = /^ {2}([A-Za-z0-9_-]+):\s*$/.exec(l)
    if (m) {
      out.set((job = m[1]), [])
      inKey = false
      continue
    }
    if (!job || l.trim() === '') continue
    if (indent(l) === 4) inKey = KEYS.some((k) => l.startsWith(`    ${k}:`))
    if (inKey) out.get(job).push(l)
  }
  return out
}

// GitHub rejects the whole workflow when job-level fields use the `runner` context.
for (const file of ['.github/workflows/build.yml', '.github/workflows/release.yml']) {
  test(`${file}: job-level ${KEYS.join(', ')} do not use the runner context`, () => {
    const js = jobKeyLines(file)
    assert.ok(js.size > 0)
    for (const [name, body] of js) {
      for (const l of body) assert.ok(!/\brunner\./.test(l), `${name}: ${l.trim()}`)
    }
  })
}
