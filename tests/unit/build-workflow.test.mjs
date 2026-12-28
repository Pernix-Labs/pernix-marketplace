import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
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
for (const file of ['.github/workflows/build.yml', '.github/workflows/release.yml', '.github/workflows/perf.yml', '.github/workflows/restart-no-machine.yml']) {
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

const PERF = '.github/workflows/perf.yml'
const perfSrc = () => readFileSync(join(REPO, PERF), 'utf8')

// One budget miss must not hide the others: every perf cargo test step runs after an earlier failure.
test('perf.yml cargo test steps run with --no-fail-fast even after a failed step', () => {
  const lines = perfSrc().split('\n')
  const steps = lines.flatMap((l, i) => (/^\s+run: cargo test /.test(l) ? [i] : []))
  assert.ok(steps.length >= 5)
  for (const i of steps) {
    assert.match(lines[i], /--no-fail-fast/, lines[i].trim())
    assert.equal(lines[i - 1].trim(), '- if: ${{ !cancelled() }}', lines[i].trim())
  }
})

// Human ruling 2026-12-01: run before a release or a merge, never on a schedule.
test('perf.yml runs on manual dispatch only', () => {
  const src = perfSrc()
  assert.match(src, /^on:\n {2}workflow_dispatch:\njobs:\n/m)
  assert.doesNotMatch(src, /schedule|cron/)
})

// The moved tests are #[ignore]d or behind PERNIX_PERF=1: these flags are what selects them.
test('perf.yml selects the moved tests', () => {
  const src = perfSrc()
  for (const flags of [
    '-p pernix-cli --test perf -- --include-ignored',
    '-p pernix-cli --test alloc -- --ignored --exact watch_event_and_idle_allocations',
    '-p pernix-daemon --test perf --test watch_perf --test bell_perf -- --include-ignored',
    '-p pernix-store --test perf -- --include-ignored',
    '-p pernix-engine --test watch -- --exact long_item_replay_linear',
    '-p pernix-daemon --test soak -- --include-ignored',
    'PERNIX_PERF=1 pnpm run e2e',
  ]) assert.ok(src.includes(flags), flags)
})

// `cargo xtask perf` runs the same commands with the ceilings enforced.
test('every cargo xtask perf command is in perf.yml', () => {
  const src = perfSrc()
  const xtask = readFileSync(join(REPO, 'xtask/src/perf.rs'), 'utf8')
  const lines = [...xtask.matchAll(/^ {4}"([^"]+)",$/gm)].map((m) => m[1])
  assert.equal(lines.length, 11)
  for (const l of lines) assert.ok(src.includes(l), l)
})

// The report switch turns time and memory misses into report rows: hosted runners only.
test('PERNIX_PERF_REPORT is set in perf.yml only', () => {
  assert.match(perfSrc(), /^ {6}PERNIX_PERF_REPORT: /m)
  const dir = '.github/workflows'
  const others = readdirSync(join(REPO, dir)).map((f) => `${dir}/${f}`).filter((f) => f !== PERF)
  for (const f of [...others, 'web/package.json', 'xtask/src/main.rs', 'xtask/src/perf.rs', 'xtask/src/release.rs']) {
    const src = readFileSync(join(REPO, f), 'utf8')
    assert.doesNotMatch(src, /PERNIX_PERF_REPORT\s*[:=]|\.env\("PERNIX_PERF_REPORT"/, f)
  }
})

// One macOS job on push to main, not three: GitHub is often short of Macs (it_5b3cd43645).
test('build.yml asks for one Mac, on push only, and every part runs after a failed one', () => {
  const lines = readFileSync(join(REPO, '.github/workflows/build.yml'), 'utf8').split('\n')
  assert.deepEqual(lines.filter((l) => /runs-on: .*macos|"macos/.test(l)), ['    runs-on: macos-15'])
  const at = lines.indexOf('  macos:')
  assert.ok(at > 0)
  assert.ok(lines.slice(at, at + 4).includes("    if: github.event_name == 'push'"))
  const steps = lines.slice(at).flatMap((l, i) => (/^ {6}- name: '(cargo|web|embed): /.test(l) ? [at + i] : []))
  const parts = new Set(steps.map((i) => /'(\w+):/.exec(lines[i])[1]))
  assert.deepEqual([...parts], ['cargo', 'web', 'embed'])
  for (const i of steps) {
    const cond = lines.slice(i + 1, i + 3).map((l) => l.trim())
    assert.ok(cond.includes('if: ${{ !cancelled() }}'), lines[i].trim())
  }
})
