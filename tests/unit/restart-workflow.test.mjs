import { test } from 'node:test'
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

// Line-structural checks, as in release-workflow.test.mjs: the repo has no YAML parser and adds none.
const REPO = fileURLToPath(new URL('../../', import.meta.url))
const text = readFileSync(join(REPO, '.github/workflows/restart-no-machine.yml'), 'utf8')
const lines = text.split('\n')

test('runs after a completed Build pipeline or Release run only', () => {
  assert.match(text, /^on:\n {2}workflow_run:\n {4}workflows: \[Build pipeline, Release\]\n {4}types: \[completed\]\npermissions:\n/m)
  for (const t of ['pull_request', 'schedule', 'workflow_dispatch', 'push:']) assert.ok(!text.includes(t), t)
  for (const cond of [
    "github.event.workflow_run.conclusion != 'success'",
    "github.event.workflow_run.event == 'push'",
    "(github.event.workflow_run.name == 'Release' || github.event.workflow_run.head_branch == 'main')",
    'github.event.workflow_run.run_attempt < 6',
  ]) assert.ok(lines.includes(`      ${cond}`) || lines.includes(`      && ${cond}`), cond)
})

test('only actions: write and contents: read, no checkout, no repo code', () => {
  assert.deepEqual(lines.filter((l) => /^\s*permissions:/.test(l)), ['permissions:'])
  const i = lines.indexOf('permissions:')
  assert.deepEqual(lines.slice(i + 1, i + 3), ['  actions: write', '  contents: read'])
  assert.equal(lines[i + 3], 'jobs:')
  assert.ok(!/^\s*(- )?uses:/m.test(text), 'no action, checkout included')
  assert.ok(!/\b(cargo|pnpm|node|npm|npx|bash \.|sh \.|\.\/)/.test(text.replace(/^#.*$/gm, '')), 'runs repo code')
  assert.ok(lines.includes('    runs-on: ubuntu-24.04'))
  assert.ok(/^ {4}timeout-minutes: \d+$/m.test(text))
})

const DECIDE = (() => {
  const l = lines.find((x) => x.trimStart().startsWith("DECIDE: '"))
  assert.ok(l, 'DECIDE missing')
  return l.trim().slice("DECIDE: '".length, -1)
})()
const decide = (file) =>
  execFileSync('jq', [DECIDE, join(REPO, 'tests/fixtures/rerun', file)], { encoding: 'utf8' }).trim()

// Saved job lists of real runs, per attempt (gh api .../runs/<id>/attempts/<n>/jobs).
for (const [file, want] of [
  ['52267886632-1.json', 'true'], // Release v0.0.30: both Apple builds got no machine
  ['52267886632-2.json', 'true'],
  ['52267886632-3.json', 'true'],
  ['52267886632-4.json', 'true'],
  ['52267886632-5.json', 'false'], // all succeeded
  ['52256342056-1.json', 'true'], // main: all three macOS jobs got no machine
  ['52256342056-2.json', 'true'],
  ['52256342056-3.json', 'true'],
  ['52239438684-1.json', 'true'],
  ['52252113070-1.json', 'false'], // web (ubuntu) really failed, next to a no-machine cancel
]) {
  test(`decision on ${file} is ${want}`, () => assert.equal(decide(file), want))
}

test('the step uses DECIDE on the jobs of the finished attempt and restarts only failed jobs', () => {
  assert.ok(text.includes('actions/runs/$RUN/attempts/$ATTEMPT/jobs?per_page=100'))
  assert.ok(text.includes('if [ "$(jq -s "$DECIDE" jobs.json)" = true ]; then'))
  const posts = lines.filter((l) => l.includes('gh api -X POST'))
  assert.deepEqual(posts.map((l) => l.trim()), ['gh api -X POST "repos/$GITHUB_REPOSITORY/actions/runs/$RUN/rerun-failed-jobs"'])
})
