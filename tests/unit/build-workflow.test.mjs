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
for (const file of ['.github/workflows/build.yml', '.github/workflows/release.yml', '.github/workflows/nightly.yml']) {
  test(`${file}: job-level ${KEYS.join(', ')} do not use the runner context`, () => {
    const js = jobKeyLines(file)
    assert.ok(js.size > 0)
    for (const [name, body] of js) {
      for (const l of body) assert.ok(!/\brunner\./.test(l), `${name}: ${l.trim()}`)
    }
  })
}

// One Build run per pull request: a bare `push` trigger also ran it for every PR branch push.
test('build.yml runs on pull_request and on push to main only', () => {
  const src = readFileSync(join(REPO, '.github/workflows/build.yml'), 'utf8')
  assert.match(src, /^on:\n {2}pull_request:\n {2}push:\n {4}branches: \[main\]\n/m)
})

// One budget miss must not hide the others: every nightly cargo test step runs after an earlier failure.
test('nightly.yml cargo test steps run with --no-fail-fast even after a failed step', () => {
  const lines = readFileSync(join(REPO, '.github/workflows/nightly.yml'), 'utf8').split('\n')
  const steps = lines.flatMap((l, i) => (/^\s+run: cargo test /.test(l) ? [i] : []))
  assert.ok(steps.length >= 5)
  for (const i of steps) {
    assert.match(lines[i], /--no-fail-fast/, lines[i].trim())
    assert.equal(lines[i - 1].trim(), '- if: ${{ !cancelled() }}', lines[i].trim())
  }
})
