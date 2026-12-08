import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { spawnSync } from 'node:child_process'
import { cpSync, readFileSync, writeFileSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

import { isolatedEnv, scratchDir } from '../helpers/isolated-env.mjs'
import { parseListDocument } from '../../scripts/lib/yaml.mjs'

const REPO = dirname(dirname(dirname(fileURLToPath(import.meta.url))))
const PERNIX = join(REPO, 'pernix')
const FIXTURES = join(REPO, 'tests', 'fixtures', 'agy')
const WS = '/w'
const GUARDED = `${WS}/.pernix/items/a.md`
const FREE = `${WS}/src/a.js`
const DENY_CMD = 'rm .pernix/items/a.md'
const ALLOW_CMD = 'cat .pernix/items/a.md'
const fileReason = (p) => `pernix: ${p} is under .pernix/, which only the Pernix daemon writes. Use pernix commands instead: pernix doc upload, pernix item edit, pernix thread reply.`
const BASH_REASON = 'pernix: this command names .pernix/, which only the Pernix daemon writes. Only cat, head, tail, ls, wc, grep, rg and git log/show/diff/status/blame may name it; change items with pernix commands.'
const PUSH_CMD = 'git push origin HEAD:pernix'
const PUSH_REASON = 'pernix: pushes to the pernix branch go through pernixd.'
const CRASH = '#!/bin/sh\nexit 7\n'
const HANG = '#!/bin/sh\nexec sleep 5\n'

const STRIP_TYPES_OK = (() => {
  const [major, minor] = process.versions.node.split('.').map(Number)
  return major > 22 || (major === 22 && minor >= 6)
})()

const stderrLines = (s) => s.split('\n').filter((l) => l.trim() !== '')

// Scratch copy of one adapter tree; `guard` replaces bin/no-hand-edits.sh.
function scratchTree(t, pairs, binDir, guard) {
  const dir = scratchDir(t, 'pernix-guard-adapters-')
  for (const [from, to] of pairs) cpSync(join(PERNIX, from), join(dir, to), { recursive: true })
  if (guard !== undefined) writeFileSync(join(dir, binDir, 'no-hand-edits.sh'), guard)
  return dir
}

// ------------------------------ Claude ------------------------------

function claude(t, guard) {
  const dir = scratchTree(t, [['hooks', 'hooks']], 'hooks/bin', guard)
  return (tool_name, tool_input) => {
    const r = spawnSync('sh', [join(dir, 'hooks', 'wrap-claude.sh'), 'no-hand-edits'], {
      input: JSON.stringify({ tool_name, tool_input, cwd: WS }),
      env: isolatedEnv(dir),
      cwd: dir,
      encoding: 'utf8',
      timeout: 30000,
    })
    assert.equal(r.status, 0, r.stderr)
    return r
  }
}
const claudeDeny = (r, reason) => assert.deepEqual(JSON.parse(r.stdout), {
  hookSpecificOutput: { hookEventName: 'PreToolUse', permissionDecision: 'deny', permissionDecisionReason: reason },
})

test('claude adapter denies guarded edits and bash', (t) => {
  const run = claude(t)
  for (const [tool, input] of [
    ['Edit', { file_path: GUARDED, old_string: 'a', new_string: 'b' }],
    ['Write', { file_path: GUARDED, content: 'x' }],
    ['MultiEdit', { file_path: GUARDED, edits: [{ old_string: 'a', new_string: 'b' }] }],
  ]) {
    const r = run(tool, input)
    claudeDeny(r, fileReason(GUARDED))
    assert.equal(r.stderr, '', tool)
  }
  claudeDeny(run('Bash', { command: DENY_CMD }), BASH_REASON)
  claudeDeny(run('Bash', { command: PUSH_CMD }), PUSH_REASON)
})

test('claude adapter passes unguarded calls', (t) => {
  const run = claude(t)
  for (const [tool, input] of [
    ['Edit', { file_path: FREE, old_string: 'a', new_string: 'b' }],
    ['Write', { file_path: FREE, content: 'x' }],
    ['MultiEdit', { file_path: FREE, edits: [{ old_string: 'a', new_string: 'b' }] }],
    ['Bash', { command: ALLOW_CMD }],
    ['Bash', { command: 'ls src' }],
    ['Bash', { command: 'git push origin main' }],
  ]) {
    const r = run(tool, input)
    assert.equal(r.stdout, '', tool)
    assert.equal(r.stderr, '', tool)
  }
})

for (const [name, guard] of [['crash', CRASH], ['timeout', "#!/bin/sh\nprintf 'not json\\n'\n"]]) {
  test(`claude guard ${name} fails open with one stderr line`, (t) => {
    const r = claude(t, guard)('Edit', { file_path: GUARDED, old_string: 'a', new_string: 'b' })
    assert.equal(r.stdout, '')
    assert.equal(stderrLines(r.stderr).length, 1, r.stderr)
  })
}

// ------------------------------ OpenCode ------------------------------

// Runs plugin.ts in a child node so stderr is captured and env is isolated.
const OC_DRIVER = `
const { pathToFileURL } = await import('node:url')
const [, plugin, tool, input] = process.argv
const mod = await import(pathToFileURL(plugin).href)
const reg = {}
const hook = async (point, fn) => { reg[point] = fn }
const ctx = {
  location: { directory: ${JSON.stringify(WS)} },
  tool: { hook }, session: { hook }, shell: { hook },
  event: { subscribe: ({ signal }) => (async function* () { await new Promise((r) => signal.addEventListener('abort', r)) })() },
}
const stop = await mod.default.setup(ctx)
let out
try { await reg['execute.before']({ tool, sessionID: 's', input: JSON.parse(input) }); out = { ok: true } } catch (e) { out = { error: e.message } }
await stop()
process.stdout.write(JSON.stringify(out))
process.exit(0)
`

function opencode(t, guard, env = {}) {
  const dir = scratchTree(t, [['opencode', 'p/opencode'], ['hooks/bin', 'p/hooks/bin']], 'p/hooks/bin', guard)
  return (tool, input) => {
    const r = spawnSync(process.execPath, ['--no-warnings', '--input-type=module', '-e', OC_DRIVER, join(dir, 'p', 'opencode', 'plugin.ts'), tool, JSON.stringify(input)], {
      env: isolatedEnv(dir, env),
      cwd: dir,
      encoding: 'utf8',
      timeout: 30000,
    })
    assert.equal(r.status, 0, r.stderr)
    return { ...JSON.parse(r.stdout), stderr: r.stderr }
  }
}

test('opencode adapter denies guarded edits and bash', { skip: !STRIP_TYPES_OK }, (t) => {
  const run = opencode(t)
  for (const [tool, input] of [
    ['edit', { path: '.pernix/items/a.md', oldString: 'a', newString: 'b' }],
    ['write', { path: GUARDED, content: 'x' }],
  ]) {
    const r = run(tool, input)
    assert.equal(r.error, fileReason(GUARDED), tool)
    assert.equal(r.stderr, '', tool)
  }
  assert.equal(run('shell', { command: DENY_CMD }).error, BASH_REASON)
  assert.equal(run('shell', { command: PUSH_CMD }).error, PUSH_REASON)
})

test('opencode adapter passes unguarded calls', { skip: !STRIP_TYPES_OK }, (t) => {
  const run = opencode(t)
  for (const [tool, input] of [
    ['edit', { path: 'src/a.js', oldString: 'a', newString: 'b' }],
    ['write', { path: FREE, content: 'x' }],
    ['shell', { command: ALLOW_CMD }],
    ['shell', { command: 'ls src' }],
    ['shell', { command: 'git push origin main' }],
  ]) {
    assert.deepEqual(run(tool, input), { ok: true, stderr: '' }, tool)
  }
})

for (const [name, guard, env] of [['crash', CRASH, {}], ['timeout', HANG, { MULTI_HARNESS_OPENCODE_GUARD_TIMEOUT_MS: '200' }]]) {
  test(`opencode guard ${name} fails open with one stderr line`, { skip: !STRIP_TYPES_OK }, (t) => {
    const r = opencode(t, guard, env)('edit', { path: GUARDED, oldString: 'a', newString: 'b' })
    assert.equal(r.ok, true, r.error)
    assert.equal(stderrLines(r.stderr).length, 1, r.stderr)
  })
}

test('opencode guard timeout above 2147483647 ms falls back to the default', { skip: !STRIP_TYPES_OK }, (t) => {
  const r = opencode(t, undefined, { MULTI_HARNESS_OPENCODE_GUARD_TIMEOUT_MS: '9999999999' })('edit', { path: GUARDED, oldString: 'a', newString: 'b' })
  assert.equal(r.error, fileReason(GUARDED))
})

// ------------------------------ agy ------------------------------

function agyPayload(name, args) {
  const f = JSON.parse(readFileSync(join(FIXTURES, `${name}.json`), 'utf8'))
  return { ...f, workspacePaths: [WS], toolCall: { ...f.toolCall, args: { ...f.toolCall.args, ...args } } }
}
const agyEdit = (Path) => agyPayload('pre-tool-edit-file', { Path })
const agyWrite = (Path) => agyPayload('pre-tool-write-file', { Path })
const agyRun = (CommandLine) => agyPayload('pre-tool-run-command', { CommandLine })

function agy(t, guard, env = {}) {
  const dir = scratchTree(t, [['agy/hooks', 'plugin/hooks']], 'plugin/hooks/bin', guard)
  return (payload) => {
    const r = spawnSync('./hooks/wrap-agy.sh', ['PreToolUse', 'no-hand-edits'], {
      input: JSON.stringify(payload),
      env: isolatedEnv(dir, { XDG_STATE_HOME: join(dir, 'state'), TMPDIR: dir, ...env }),
      cwd: join(dir, 'plugin'),
      encoding: 'utf8',
      timeout: 30000,
    })
    assert.equal(r.status, 0, r.stderr)
    return { json: JSON.parse(r.stdout), stderr: r.stderr }
  }
}

test('agy adapter denies guarded edits and bash', (t) => {
  const run = agy(t)
  for (const payload of [agyEdit(GUARDED), agyWrite(GUARDED)]) {
    assert.deepEqual(run(payload), { json: { decision: 'deny', reason: fileReason(GUARDED) }, stderr: '' }, payload.toolCall.name)
  }
  assert.deepEqual(run(agyRun(DENY_CMD)).json, { decision: 'deny', reason: BASH_REASON })
  assert.deepEqual(run(agyRun(PUSH_CMD)).json, { decision: 'deny', reason: PUSH_REASON })
})

test('agy adapter passes unguarded calls', (t) => {
  const run = agy(t)
  for (const payload of [agyEdit(FREE), agyWrite(FREE), agyRun(ALLOW_CMD), agyRun('ls src'), agyRun('git push origin main')]) {
    assert.deepEqual(run(payload), { json: { decision: 'allow' }, stderr: '' }, payload.toolCall.name)
  }
})

for (const [name, guard, env] of [['crash', CRASH, {}], ['timeout', HANG, { MULTI_HARNESS_AGY_HOOK_TIMEOUT: '1' }]]) {
  test(`agy guard ${name} fails open with one stderr line`, (t) => {
    const r = agy(t, guard, env)(agyEdit(GUARDED))
    assert.deepEqual(r.json, { decision: 'allow' })
    assert.equal(stderrLines(r.stderr).length, 1, r.stderr)
  })
}

// ------------------------------ wiring and bootstrap ------------------------------

test('wiring present in all three trees', () => {
  const claudeHooks = JSON.parse(readFileSync(join(PERNIX, 'hooks', 'hooks.json'), 'utf8')).hooks.PreToolUse
  assert.ok(claudeHooks.some((g) => g.matcher === 'Edit|Write|MultiEdit|Bash'
    && g.hooks.some((h) => h.command === 'sh "${CLAUDE_PLUGIN_ROOT}/hooks/wrap-claude.sh" no-hand-edits')))

  const plugin = readFileSync(join(PERNIX, 'opencode', 'plugin.ts'), 'utf8')
  assert.ok(plugin.includes('{ id: "no-hand-edits", intent: "pre-tool-guard", matcher: "Edit|Write|MultiEdit|Bash", ifExpr: null },'))

  const agyHooks = JSON.parse(readFileSync(join(PERNIX, 'agy', 'hooks.json'), 'utf8')).pernix.PreToolUse
  const groupOf = (cmd) => agyHooks.findIndex((g) => g.hooks.some((h) => h.command === cmd))
  const guardIx = groupOf('./hooks/wrap-agy.sh PreToolUse no-hand-edits')
  assert.ok(guardIx >= 0)
  for (const tool of ['edit_file', 'write_file', 'run_command']) assert.ok(agyHooks[guardIx].matcher.split('|').includes(tool), tool)
  assert.ok(guardIx < groupOf('./hooks/wrap-agy.sh PreToolUse pernix-bin'), 'guard group before pernix-bin group')
})

const BOOTSTRAP_PINS = {
  'src/pernix/hooks/bin/bootstrap.sh': 'abfdfffef552a84bbdd6caaafe5923d24a60a5f9c28b26746eaa1b60569c83df',
  'src/pernix/hooks/bin/pernix-bin.sh': 'afaeb080095d7c76556dc385349c7f4526b67d7b42378d576b544de2035afa70',
  'src/pernix/bin/manifest.txt': 'f6a58c7e47e69e2cf746e6e91801b1adc96863c33ea078ee8f1afc546ce8ca6a',
  'src/pernix/bin/pernix-bootstrap': '02f0af969fef0c85a5598f73083369374c1b5e3238e3f63e5b4abef8da66e7f4',
  'src/pernix/bin/pernix-bootstrap.ps1': '61abc67e86c0c3bd5824de10ff7e859b46c5b4c501300ba37657b5217840c2c7',
}
const HOOKS_SRC = join(REPO, 'src', 'pernix', 'hooks', 'hooks.src.yaml')
const hookEntries = () => parseListDocument(readFileSync(HOOKS_SRC, 'utf8'), HOOKS_SRC)
  .map((item) => Object.fromEntries(item.map((e) => [e.key, e.raw])))

test('bootstrap sources unchanged', () => {
  for (const [file, sha] of Object.entries(BOOTSTRAP_PINS)) {
    assert.equal(createHash('sha256').update(readFileSync(join(REPO, file))).digest('hex'), sha, file)
  }
  assert.deepEqual(hookEntries().slice(0, 2).map((h) => [h.id, h.intent]), [['bootstrap', 'startup-context'], ['pernix-bin', 'environment-export']])
})

test('one startup-context hook', () => {
  assert.deepEqual(hookEntries().filter((h) => h.intent === 'startup-context').map((h) => h.id), ['bootstrap'])
})
