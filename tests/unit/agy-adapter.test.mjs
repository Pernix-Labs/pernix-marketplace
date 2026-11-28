import { test } from 'node:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { appendFileSync, chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, utimesSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

import { AGY_HOOK_TIMEOUT, AGY_SCRIPT_TIMEOUT, emitWrapAgySh } from '../../scripts/lib/agy-hooks.mjs'

const REPO = dirname(dirname(dirname(fileURLToPath(import.meta.url))))
const FIXTURES = join(REPO, 'tests', 'fixtures', 'agy')
const PLUGIN = 'test-plugin'

// Recorded agy stdin (tests/fixtures/agy/*.json) with shallow overrides;
// `args` replaces toolCall.args.
function fixture(name, { args, ...overrides } = {}) {
  const data = JSON.parse(readFileSync(join(FIXTURES, `${name}.json`), 'utf8'))
  if (args !== undefined) data.toolCall.args = args
  return { ...data, ...overrides }
}

// sh single-quoting, same as jq @sh for a string.
const sq = (v) => `'${v.replaceAll("'", "'\\''")}'`
const exportPrefix = (env) =>
  Object.entries(env).map(([k, v]) => `export ${k}=${sq(v)}; `).join('') + 'export MULTI_HARNESS_ENV=1; '

// A plugin tree with hooks/wrap-agy.sh (0755) and hooks/bin/<id>.sh. Every
// script sees $CAPTURE (a directory) so tests can record canonical stdin.
function makePlugin(t, wired, scripts) {
  const dir = mkdtempSync(join(tmpdir(), 'mh-agy-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const hooks = join(dir, 'plugin', 'hooks')
  mkdirSync(join(hooks, 'bin'), { recursive: true })
  mkdirSync(join(dir, 'capture'))
  mkdirSync(join(dir, 'home'))
  writeFileSync(join(hooks, 'wrap-agy.sh'), emitWrapAgySh(PLUGIN, wired))
  chmodSync(join(hooks, 'wrap-agy.sh'), 0o755)
  for (const [id, body] of Object.entries(scripts)) writeFileSync(join(hooks, 'bin', `${id}.sh`), `#!/bin/sh\n${body}\n`)
  const stateRoot = join(dir, 'state', 'multi-harness', 'agy', PLUGIN)
  const run = (event, id, stdin, env = {}, opts = {}) => {
    const argv = id === undefined ? [event] : [event, id]
    const r = spawnSync('./hooks/wrap-agy.sh', argv, {
      cwd: join(dir, 'plugin'),
      input: typeof stdin === 'string' ? stdin : JSON.stringify(stdin),
      env: {
        PATH: process.env.PATH,
        HOME: join(dir, 'home'),
        XDG_STATE_HOME: join(dir, 'state'),
        TMPDIR: dir,
        CAPTURE: join(dir, 'capture'),
        ...env,
      },
      ...opts,
    })
    const stdout = r.stdout.toString()
    return { code: r.status, stdout, stderr: r.stderr.toString(), json: stdout.trim() === '' || r.status === null ? undefined : JSON.parse(stdout) }
  }
  const captured = (id) => JSON.parse(readFileSync(join(dir, 'capture', `${id}.json`), 'utf8'))
  return { dir, run, captured, stateRoot }
}

const guard = (id = 'guard', extra = {}) => ({ id, intent: 'pre-tool-guard', if: null, ...extra })
const capture = (id) => `cat > "$CAPTURE/${id}.json"`
const respond = (id, json) => `${capture(id)}\nprintf '%s' ${sq(JSON.stringify(json))}`

const CID = 'dcbce3cf-e0cd-47a1-97f7-650da708958c'

// --------------------------- canonical stdin + guard ---------------------------

test('wrap-agy.sh: guard deny per tool with canonical tool/args mapping', (t) => {
  const { run, captured } = makePlugin(t, [guard()], { guard: respond('guard', { decision: 'deny', reason: 'blocked' }) })
  const cases = [
    ['pre-tool-run-command', 'Bash', { command: 'npm test', WaitMsBeforeAsync: 3000, toolSummary: 'run tests' }],
    ['pre-tool-edit-file', 'Edit', { file_path: '/home/user/ws/src/app.js', old_string: 'const a = 1', new_string: 'const b = 2', replace_all: true }],
    ['pre-tool-read-file', 'Read', { file_path: '/home/user/ws/README.md', StartLine: 1, EndLine: 40 }],
  ]
  for (const [name, tool, args] of cases) {
    const out = run('PreToolUse', 'guard', fixture(name))
    assert.equal(out.code, 0)
    assert.deepEqual(out.json, { decision: 'deny', reason: 'blocked' }, name)
    assert.deepEqual(captured('guard'), { event: 'pre-tool-guard', tool, args, cwd: '/home/user/ws' }, name)
  }
  const write = run('PreToolUse', 'guard', fixture('pre-tool-write-file', { args: { Path: '/nowhere/f.txt', Content: 'x', Overwrite: true } }))
  assert.deepEqual(write.json, { decision: 'deny', reason: 'blocked' })
  assert.deepEqual(captured('guard'), {
    event: 'pre-tool-guard',
    tool: 'Write',
    args: { file_path: '/nowhere/f.txt', content: 'x', Overwrite: true },
    cwd: '/home/user/ws',
  })
})

test('wrap-agy.sh: guard allow without patch and empty output -> plain allow', (t) => {
  const { run } = makePlugin(t, [guard('allow'), guard('quiet')], {
    allow: respond('allow', { decision: 'allow', reason: 'fine' }),
    quiet: 'cat >/dev/null',
  })
  assert.deepEqual(run('PreToolUse', 'allow', fixture('pre-tool-run-command')).json, { decision: 'allow' })
  assert.deepEqual(run('PreToolUse', 'quiet', fixture('pre-tool-run-command')).json, { decision: 'allow' })
})

test('wrap-agy.sh: guard patches translate to native keys', (t) => {
  const { run } = makePlugin(t, [guard('edit'), guard('write'), guard('cmd')], {
    edit: respond('edit', { decision: 'allow', patch: { new_string: 'const c = 3', replace_all: false } }),
    write: respond('write', { decision: 'allow', patch: { content: 'full content\n' } }),
    cmd: respond('cmd', { decision: 'allow', patch: { command: 'npm test -- --ci' } }),
  })
  assert.deepEqual(run('PreToolUse', 'edit', fixture('pre-tool-edit-file')).json, {
    decision: 'allow',
    overwrite: { Replacement: 'const c = 3' },
  })
  assert.deepEqual(run('PreToolUse', 'write', fixture('pre-tool-write-file')).json, {
    decision: 'allow',
    overwrite: { Content: 'full content\n', Append: false, Overwrite: true },
  })
  assert.deepEqual(run('PreToolUse', 'cmd', fixture('pre-tool-run-command')).json, {
    decision: 'allow',
    overwrite: { CommandLine: 'npm test -- --ci' },
  })
})

test('wrap-agy.sh: write_file Append content = current file + Content, absent file -> Content, no Append -> Content', (t) => {
  const { dir, run, captured } = makePlugin(t, [guard()], { guard: capture('guard') })
  const file = join(dir, 'notes.txt')
  writeFileSync(file, 'first-line\n')
  run('PreToolUse', 'guard', fixture('pre-tool-write-file', { args: { Path: file, Content: 'appended-line\n', Append: true } }))
  assert.deepEqual(captured('guard').args, { file_path: file, content: 'first-line\nappended-line\n', Append: true })

  const absent = join(dir, 'absent.txt')
  run('PreToolUse', 'guard', fixture('pre-tool-write-file', { args: { Path: absent, Content: 'new\n', Append: true } }))
  assert.equal(captured('guard').args.content, 'new\n')

  run('PreToolUse', 'guard', fixture('pre-tool-write-file', { args: { Path: file, Content: 'replaced\n', Overwrite: true } }))
  assert.deepEqual(captured('guard').args, { file_path: file, content: 'replaced\n', Overwrite: true })
})

test('wrap-agy.sh: if expression gates the script over canonical args', (t) => {
  const { run } = makePlugin(t, [guard('guard', { if: '.command | startswith("rm ")' })], {
    guard: respond('guard', { decision: 'deny', reason: 'no rm' }),
  })
  assert.deepEqual(run('PreToolUse', 'guard', fixture('pre-tool-run-command')).json, { decision: 'allow' })
  const rm = fixture('pre-tool-run-command', { args: { CommandLine: 'rm -rf build' } })
  assert.deepEqual(run('PreToolUse', 'guard', rm).json, { decision: 'deny', reason: 'no rm' })
})

// --------------------------- C6 export prefix strip ---------------------------

const STRIP_MATRIX = [
  ['spaces', exportPrefix({ A: 'a b  c' }) + 'echo x', 'echo x'],
  ["it's", exportPrefix({ A: "it's" }) + 'echo x', 'echo x'],
  ["x'", exportPrefix({ A: "x'" }) + 'echo x', 'echo x'],
  ["'''", exportPrefix({ A: "'''" }) + 'echo x', 'echo x'],
  ['newlines in value', exportPrefix({ A: 'l1\nl2\n' }) + 'echo x', 'echo x'],
  ['empty value', exportPrefix({ A: '' }) + 'echo x', 'echo x'],
  ['sentinel text in value', exportPrefix({ A: 'export MULTI_HARNESS_ENV=1; ' }) + 'echo x', 'echo x'],
  ['two keys', exportPrefix({ A: '1', B_VAR: "q' sp" }) + 'echo x', 'echo x'],
  ['two chained prefixes', exportPrefix({ B_VAR: 'b' }) + exportPrefix({ A: 'a' }) + 'echo x', 'echo x'],
  ['multi-line original', exportPrefix({ A: 'a' }) + 'echo a\necho b', 'echo a\necho b'],
  ['sentinel-only prefix', 'export MULTI_HARNESS_ENV=1; echo x', 'echo x'],
  ["unsentineled export FOO='bar'", "export FOO='bar'; echo x", "export FOO='bar'; echo x"],
  ['user export after prefix', exportPrefix({ A: 'a' }) + "export FOO='bar'; echo x", "export FOO='bar'; echo x"],
  ['prefix-like text after newline', 'echo a\n' + exportPrefix({ A: 'a' }) + 'echo b', 'echo a\n' + exportPrefix({ A: 'a' }) + 'echo b'],
  ['no prefix', 'npm test', 'npm test'],
]

test('wrap-agy.sh: C6 strip matrix at PreToolUse (15 cases)', (t) => {
  assert.equal(STRIP_MATRIX.length, 15)
  const { run, captured } = makePlugin(t, [guard()], { guard: capture('guard') })
  for (const [label, commandLine, expected] of STRIP_MATRIX) {
    const out = run('PreToolUse', 'guard', fixture('pre-tool-run-command', { args: { CommandLine: commandLine } }))
    assert.deepEqual(out.json, { decision: 'allow' }, label)
    assert.equal(captured('guard').args.command, expected, label)
  }
})

test('wrap-agy.sh: C6 strip on PostToolUse args', (t) => {
  const { run, captured } = makePlugin(t, [{ id: 'post', intent: 'post-tool-hint', if: null }], { post: capture('post') })
  const commandLine = exportPrefix({ B_VAR: "q' sp\nnl" }) + 'echo call1'
  const out = run('PostToolUse', 'post', fixture('post-tool-run-command', { args: { CommandLine: commandLine } }))
  assert.deepEqual(out.json, {})
  assert.equal(captured('post').args.command, 'echo call1')
})

test('wrap-agy.sh: guard command patch re-prepends a foreign plugin prefix (V5 B_VAR regression)', (t) => {
  const { run } = makePlugin(t, [guard()], { guard: respond('guard', { decision: 'allow', patch: { command: 'echo A-PATCHED' } }) })
  const foreign = exportPrefix({ B_VAR: "p' q\nr" })
  const out = run('PreToolUse', 'guard', fixture('pre-tool-run-command', { args: { CommandLine: foreign + 'echo A-PATCH-ME' } }))
  assert.deepEqual(out.json, { decision: 'allow', overwrite: { CommandLine: foreign + 'echo A-PATCHED' } })
  const sh = spawnSync('sh', ['-c', out.json.overwrite.CommandLine + '; printf "[%s]" "$B_VAR"'])
  assert.equal(sh.stdout.toString(), "A-PATCHED\n[p' q\nr]")
})

// --------------------------- environment-export ---------------------------

const ENV_HOOK = [{ id: 'env', intent: 'environment-export', if: null }]
const envScript = (json) => `cat >/dev/null\necho run >> "$CAPTURE/env-runs"\nprintf '%s' ${sq(JSON.stringify(json))}`

test('wrap-agy.sh: SessionStart caches env map, PreToolUse prefixes CommandLine; reserved key dropped', (t) => {
  const { dir, run, stateRoot } = makePlugin(t, ENV_HOOK, {
    env: envScript({ ORCA_SPEC_SCRIPTS: "/opt/it's here", MAX: '2', MULTI_HARNESS_ENV: 'evil' }),
  })
  const start = run('SessionStart', 'env', fixture('session-start'))
  assert.deepEqual(start.json, {})
  assert.match(start.stderr, /reserved key MULTI_HARNESS_ENV dropped/)
  assert.deepEqual(JSON.parse(readFileSync(join(stateRoot, CID, 'env.json'), 'utf8')), { ORCA_SPEC_SCRIPTS: "/opt/it's here", MAX: '2' })

  const pre = run('PreToolUse', 'env', fixture('pre-tool-run-command', { args: { CommandLine: 'printf "%s|%s|%s" "$ORCA_SPEC_SCRIPTS" "$MAX" "$MULTI_HARNESS_ENV"' } }))
  const expectedPrefix = `export ORCA_SPEC_SCRIPTS='/opt/it'\\''s here'; export MAX='2'; export MULTI_HARNESS_ENV=1; `
  assert.ok(pre.json.overwrite.CommandLine.startsWith(expectedPrefix))
  assert.deepEqual(Object.keys(pre.json), ['decision', 'overwrite'])
  const sh = spawnSync('sh', ['-c', pre.json.overwrite.CommandLine])
  assert.equal(sh.stdout.toString(), "/opt/it's here|2|1")
  assert.equal(readFileSync(join(dir, 'capture', 'env-runs'), 'utf8'), 'run\n', 'script ran once (cache hit at PreToolUse)')
})

test('wrap-agy.sh: PreToolUse env export computes lazily when cache is missing', (t) => {
  const { dir, run, stateRoot } = makePlugin(t, ENV_HOOK, { env: envScript({ K: 'v' }) })
  const first = run('PreToolUse', 'env', fixture('pre-tool-run-command'))
  assert.deepEqual(first.json, { decision: 'allow', overwrite: { CommandLine: "export K='v'; export MULTI_HARNESS_ENV=1; npm test" } })
  assert.ok(existsSync(join(stateRoot, CID, 'env.json')))
  run('PreToolUse', 'env', fixture('pre-tool-run-command'))
  assert.equal(readFileSync(join(dir, 'capture', 'env-runs'), 'utf8'), 'run\n')
})

test('wrap-agy.sh: empty env map -> plain allow, no overwrite', (t) => {
  const { run } = makePlugin(t, ENV_HOOK, { env: envScript({}) })
  assert.deepEqual(run('SessionStart', 'env', fixture('session-start')).json, {})
  assert.deepEqual(run('PreToolUse', 'env', fixture('pre-tool-run-command')).json, { decision: 'allow' })
})

// --------------------------- fail open ---------------------------

test('wrap-agy.sh: fail open on crash, invalid JSON, {} output, timeout, bad stdin, unknown id/event', (t) => {
  const wired = [guard('crash'), guard('invalid'), guard('empty'), guard('slow'), { id: 'start', intent: 'startup-context', if: null }]
  const { run } = makePlugin(t, wired, {
    crash: 'cat >/dev/null\nexit 3',
    invalid: 'cat >/dev/null\necho "not json"',
    empty: 'cat >/dev/null\necho "{}"',
    slow: 'cat >/dev/null\nsleep 10\necho \'{"decision":"deny"}\'',
    start: 'cat >/dev/null\nexit 1',
  })
  const pre = fixture('pre-tool-run-command')
  for (const id of ['crash', 'invalid', 'empty']) {
    const out = run('PreToolUse', id, pre)
    assert.equal(out.code, 0, id)
    assert.equal(out.stdout, '{"decision":"allow"}\n', id)
    assert.match(out.stderr, new RegExp(`^${PLUGIN} wrap-agy.sh: PreToolUse ${id}: `, 'm'), id)
  }
  const started = Date.now()
  const slow = run('PreToolUse', 'slow', pre, { MULTI_HARNESS_AGY_HOOK_TIMEOUT: '1' })
  assert.ok(Date.now() - started < 5000, 'watchdog killed the script')
  assert.equal(slow.stdout, '{"decision":"allow"}\n')
  assert.match(slow.stderr, /timed out after 1s/)

  assert.equal(run('SessionStart', 'start', fixture('session-start')).stdout, '{}\n')
  assert.equal(run('PreToolUse', 'crash', 'not json').stdout, '{"decision":"allow"}\n')
  assert.equal(run('PreToolUse', 'nope', pre).stdout, '{"decision":"allow"}\n')
  assert.equal(run('PostToolUse', 'crash', pre).stdout, '{}\n')
  assert.equal(run('Bogus', 'crash', pre).stdout, '{}\n')
})

test('wrap-agy.sh: diagnostics carry no stdin, env, or env-derived paths', (t) => {
  const { dir, run } = makePlugin(t, [guard('crash')], { crash: 'cat >/dev/null\necho script-own-diagnostic >&2\nexit 7' })
  const secret = 'sk-SECRET-0123456789'
  const stdin = fixture('pre-tool-run-command', { lastUserInput: `use ${secret}`, args: { CommandLine: `curl -H ${secret}` } })
  const out = run('PreToolUse', 'crash', stdin, { GEMINI_API_KEY: secret, ORCA_AGENT_HOOK_TOKEN: secret })
  assert.equal(out.stdout, '{"decision":"allow"}\n')
  assert.ok(out.stderr.includes('script-own-diagnostic'), 'script stderr passes through')
  assert.match(out.stderr, /hook exited 7/)
  for (const leak of [secret, dir, 'curl', 'gemini-3.1']) assert.ok(!out.stderr.includes(leak), `stderr leaks ${leak}`)
})

// --------------------------- hints ---------------------------

test('wrap-agy.sh: hint markers, one joined PreInvocation entry, claim and delete', (t) => {
  const wired = [
    { id: 'pre', intent: 'pre-tool-hint', if: null },
    { id: 'post', intent: 'post-tool-hint', if: null },
    { id: 'silent', intent: 'post-tool-hint', if: null },
  ]
  const { run, stateRoot } = makePlugin(t, wired, {
    pre: 'cat >/dev/null\necho "pre hint"',
    post: 'cat >/dev/null\nprintf "post hint"',
    silent: 'cat >/dev/null',
  })
  assert.deepEqual(run('PreToolUse', 'pre', fixture('pre-tool-edit-file')).json, { decision: 'allow' })
  assert.deepEqual(run('PostToolUse', 'post', fixture('post-tool-run-command')).json, {})
  assert.deepEqual(run('PostToolUse', 'silent', fixture('post-tool-run-command')).json, {})
  const hints = join(stateRoot, CID, 'hints')
  const markers = readdirSync(hints).sort()
  assert.equal(markers.length, 2)
  assert.match(markers[0], /^0000000002-post-\d+\.txt$/)
  assert.match(markers[1], /^0000000004-pre-\d+\.txt$/)

  // Another conversation sees nothing.
  assert.deepEqual(run('PreInvocation', undefined, fixture('pre-invocation', { conversationId: 'other-cid' })).json, {})

  // A marker already claimed by a concurrent PreInvocation is skipped.
  writeFileSync(join(hints, '0000000001-pre-1.txt'), 'raced')
  renameSync(join(hints, '0000000001-pre-1.txt'), join(hints, '0000000001-pre-1.txt.claimed'))

  const inv = run('PreInvocation', undefined, fixture('pre-invocation'))
  assert.deepEqual(inv.json, { injectSteps: [{ systemMessage: { systemMessage: 'post hint\npre hint\n' } }] })
  assert.deepEqual(readdirSync(hints), ['0000000001-pre-1.txt.claimed'])
  assert.deepEqual(run('PreInvocation', undefined, fixture('pre-invocation')).json, {})
})

test('wrap-agy.sh: post-tool result = output.txt, else error, else "null"', (t) => {
  const { dir, run, captured } = makePlugin(t, [{ id: 'post', intent: 'post-tool-hint', if: null }], { post: capture('post') })
  const adp = join(dir, 'brain', CID)
  mkdirSync(join(adp, '.system_generated', 'steps', '2'), { recursive: true })
  const output = 'Command exited with code 0.\n\nCommand output:\nok\r\n'
  writeFileSync(join(adp, '.system_generated', 'steps', '2', 'output.txt'), output)

  run('PostToolUse', 'post', fixture('post-tool-run-command', { artifactDirectoryPath: adp }))
  assert.deepEqual(captured('post'), {
    event: 'post-tool-hint',
    tool: 'Bash',
    args: { command: 'npm test', WaitMsBeforeAsync: 3000, toolSummary: 'run tests' },
    cwd: '/home/user/ws',
    result: output,
  })
  run('PostToolUse', 'post', fixture('post-tool-read-file', { artifactDirectoryPath: adp }))
  assert.equal(captured('post').result, 'file does not exist')
  run('PostToolUse', 'post', fixture('post-tool-read-file', { artifactDirectoryPath: adp, error: '' }))
  assert.equal(captured('post').result, 'null')
})

test('wrap-agy.sh: post-tool write_file Append content = written file, unreadable -> Content', (t) => {
  const { dir, run, captured } = makePlugin(t, [{ id: 'post', intent: 'post-tool-hint', if: null }], { post: capture('post') })
  const file = join(dir, 'notes.txt')
  writeFileSync(file, 'first-line\nappended-line\n')
  const toolCall = (Path) => ({ name: 'write_file', args: { Path, Content: 'appended-line\n', Append: true } })
  run('PostToolUse', 'post', fixture('post-tool-run-command', { toolCall: toolCall(file) }))
  assert.equal(captured('post').tool, 'Write')
  assert.deepEqual(captured('post').args, { file_path: file, content: 'first-line\nappended-line\n', Append: true })

  run('PostToolUse', 'post', fixture('post-tool-run-command', { toolCall: toolCall(join(dir, 'absent.txt')) }))
  assert.equal(captured('post').args.content, 'appended-line\n')
})

// --------------------------- startup-context ---------------------------

test('wrap-agy.sh: startup context passthrough, empty -> {}, truncation at UTF-8 boundary', (t) => {
  const wired = [
    { id: 'small', intent: 'startup-context', if: null },
    { id: 'none', intent: 'startup-context', if: null },
    { id: 'big', intent: 'startup-context', if: null },
  ]
  const { run } = makePlugin(t, wired, {
    small: 'cat >/dev/null\necho "in-progress specs"',
    none: 'cat >/dev/null',
    // 44999 ASCII bytes, then a 3-byte '€' split by the 45000-byte cut.
    big: "cat >/dev/null\nawk 'BEGIN { for (i = 0; i < 44999; i++) printf \"a\"; printf \"\\342\\202\\254tail\" }'",
  })
  const start = fixture('session-start')
  assert.deepEqual(run('SessionStart', 'small', start).json, { injectSteps: [{ systemMessage: { systemMessage: 'in-progress specs\n' } }] })
  assert.deepEqual(run('SessionStart', 'none', start).json, {})
  const big = run('SessionStart', 'big', start)
  const text = big.json.injectSteps[0].systemMessage.systemMessage
  assert.equal(text, 'a'.repeat(44999) + `\n[startup context truncated by ${PLUGIN} adapter]\n`)
  assert.match(big.stderr, /startup context truncated to 45000 bytes/)
})

test('wrap-agy.sh: startup-context canonical carries sessionId and source startup when declared', (t) => {
  const { run, captured } = makePlugin(t, [{ id: 'start', intent: 'startup-context', if: null }], { start: capture('start') })
  run('SessionStart', 'start', fixture('session-start'))
  assert.equal(captured('start').source, 'startup')
  assert.equal(typeof captured('start').sessionId, 'string')
  assert.ok(!emitWrapAgySh(PLUGIN, []).includes('sessionId'))
})

// --------------------------- state ---------------------------

test('wrap-agy.sh: invalid conversationId -> neutral output, no state access', (t) => {
  const { dir, run } = makePlugin(t, [{ id: 'pre', intent: 'pre-tool-hint', if: null }, ...ENV_HOOK], {
    pre: 'cat >/dev/null\necho hint',
    env: envScript({ K: 'v' }),
  })
  for (const conversationId of ['../escape', '', 'a'.repeat(129), 'a\nb', 42]) {
    assert.deepEqual(run('PreToolUse', 'pre', fixture('pre-tool-edit-file', { conversationId })).json, { decision: 'allow' })
    assert.deepEqual(run('SessionStart', 'env', fixture('session-start', { conversationId })).json, {})
    assert.deepEqual(run('PreInvocation', undefined, fixture('pre-invocation', { conversationId })).json, {})
  }
  assert.ok(!existsSync(join(dir, 'state')))
  assert.ok(!existsSync(join(dir, 'capture', 'env-runs')))
})

test('wrap-agy.sh: invalid conversationId still runs guards and startup context', (t) => {
  const { dir, run } = makePlugin(t, [guard(), { id: 'start', intent: 'startup-context', if: null }], {
    guard: respond('guard', { decision: 'deny', reason: 'blocked' }),
    start: 'cat >/dev/null\necho ctx',
  })
  for (const conversationId of ['a.b', 'a'.repeat(129), undefined]) {
    assert.deepEqual(run('PreToolUse', 'guard', fixture('pre-tool-run-command', { conversationId })).json, { decision: 'deny', reason: 'blocked' })
    assert.deepEqual(run('SessionStart', 'start', fixture('session-start', { conversationId })).json, { injectSteps: [{ systemMessage: { systemMessage: 'ctx\n' } }] })
  }
  assert.ok(!existsSync(join(dir, 'state')))
})

test('wrap-agy.sh: guard and startup context run without XDG_STATE_HOME or HOME', (t) => {
  const { run } = makePlugin(t, [guard(), { id: 'start', intent: 'startup-context', if: null }], {
    guard: respond('guard', { decision: 'deny', reason: 'blocked' }),
    start: 'cat >/dev/null\necho ctx',
  })
  const empty = { HOME: undefined, XDG_STATE_HOME: undefined, TMPDIR: undefined }
  assert.deepEqual(run('PreToolUse', 'guard', fixture('pre-tool-run-command'), empty).json, { decision: 'deny', reason: 'blocked' })
  assert.deepEqual(run('SessionStart', 'start', fixture('session-start'), empty).json, { injectSteps: [{ systemMessage: { systemMessage: 'ctx\n' } }] })
})

test('wrap-agy.sh: SessionStart prunes conversation state older than 24 h', (t) => {
  const { run, stateRoot } = makePlugin(t, [{ id: 'start', intent: 'startup-context', if: null }], { start: 'cat >/dev/null' })
  const old = join(stateRoot, 'old-cid')
  const fresh = join(stateRoot, 'fresh-cid')
  mkdirSync(join(old, 'hints'), { recursive: true })
  mkdirSync(join(fresh, 'hints'), { recursive: true })
  const twoDaysAgo = new Date(Date.now() - 48 * 3600 * 1000)
  utimesSync(old, twoDaysAgo, twoDaysAgo)
  assert.deepEqual(run('SessionStart', 'start', fixture('session-start')).json, {})
  assert.ok(!existsSync(old))
  assert.ok(existsSync(fresh))
})

// --------------------------- context pressure, compact, re-hydration ---------------------------

const TRANSCRIPTS = join(FIXTURES, 'transcripts')
const ESTIMATE = join(FIXTURES, 'estimate.sh')
const transcript = (...names) => names.map((n) => readFileSync(join(TRANSCRIPTS, `${n}.jsonl`), 'utf8')).join('')
const pressure = (id, remaining) => ({ id, intent: 'context-pressure-hint', if: null, remaining })
// A threshold every measurement crosses.
const ALWAYS = 999999999
const startup = (id) => ({ id, intent: 'startup-context', if: null })
const compact = (id) => ({ id, intent: 'compact-instructions', if: null })
const sysText = (out) => out.json?.injectSteps?.[0]?.systemMessage?.systemMessage
const remainingScript = (id) => `tee "$CAPTURE/${id}.json" | jq -r '"${id} \\(.remainingTokens)"'`

// PreInvocation over a transcript file at <dir>/<name>.
function invoker(dir, run) {
  return (name, { env = {}, ...overrides } = {}) =>
    run('PreInvocation', undefined, fixture('pre-invocation', { transcriptPath: join(dir, name), ...overrides }), env)
}

test('wrap-agy.sh: pressure usedTokens = max(estReported, estBytes) of findings estimate.sh', (t) => {
  const { dir, run, captured } = makePlugin(t, [pressure('p', ALWAYS)], { p: capture('p') })
  const prefixes = [['cycle1'], ['cycle1', 'cycle2'], ['cycle1', 'cycle2', 'cycle2-planner']]
  prefixes.forEach((names, i) => {
    const file = join(dir, `t${i}.jsonl`)
    writeFileSync(file, transcript(...names))
    const est = JSON.parse(spawnSync('sh', [ESTIMATE, file], { env: { PATH: process.env.PATH, TMPDIR: dir } }).stdout.toString())
    const used = Math.max(est.estReported, est.estBytes)
    const out = invoker(dir, run)(`t${i}.jsonl`, { conversationId: `cid-${i}`, env: { MULTI_HARNESS_CONTEXT_LIMIT: '1000' } })
    assert.deepEqual(out.json, {}, names.join('+'))
    assert.deepEqual(captured('p'), {
      event: 'context-pressure-hint',
      cwd: '/home/user/ws',
      sessionId: `cid-${i}`,
      usedTokens: used,
      limitTokens: 1000,
      remainingTokens: 1000 - used,
    }, names.join('+'))
  })
  // cycle1: reported tokens + tail win; after CHECKPOINT without PLANNER_RESPONSE: bytes / 4.
  assert.equal(captured('p').usedTokens, 2200 + Math.floor(Buffer.byteLength(transcript('cycle2-planner').split('\n')[1] + '\n') / 4))
})

test('wrap-agy.sh: scan is incremental, skips a partial last line, rescans when the file shrinks', (t) => {
  const { dir, run, stateRoot } = makePlugin(t, [pressure('p', 1)], { p: 'cat >/dev/null' })
  const invoke = invoker(dir, run)
  const file = join(dir, 't.jsonl')
  const state = (cid = CID) => readFileSync(join(stateRoot, cid, 'transcript'), 'utf8')
  const c1 = transcript('cycle1')
  const c2 = transcript('cycle2')
  const prEnd1 = c1.length - c1.split('\n')[4].length - 1
  writeFileSync(file, c1)
  assert.deepEqual(invoke('t.jsonl').json, {})
  assert.equal(state(), `${c1.length} 0 0 ${prEnd1} 37297\n`)

  // Bytes before the saved offset are not read again: a tampered prefix keeps the stored tokens.
  writeFileSync(file, c1.replaceAll('"PLANNER_RESPONSE"', '"PLANNER_RESPONSX"'))
  invoke('t.jsonl')
  assert.equal(state(), `${c1.length} 0 0 ${prEnd1} 37297\n`)
  writeFileSync(file, c1)

  // A line without its newline yet is left for the next scan.
  appendFileSync(file, c2.slice(0, 40))
  invoke('t.jsonl')
  assert.equal(state(), `${c1.length} 0 0 ${prEnd1} 37297\n`)
  appendFileSync(file, c2.slice(40))
  invoke('t.jsonl')
  const since = c1.length + c2.split('\n').slice(0, 2).join('\n').length + 1
  assert.equal(state(), `${c1.length + c2.length} ${since} 1 0 -\n`)
  appendFileSync(file, transcript('cycle2-planner'))
  invoke('t.jsonl')
  const incremental = state()

  // Same result as one full scan of a fresh conversation.
  invoke('t.jsonl', { conversationId: 'fresh-cid' })
  assert.equal(state('fresh-cid'), incremental)

  // Replaced by a smaller file: rescan from byte 0.
  writeFileSync(file, c1)
  invoke('t.jsonl')
  assert.equal(state(), `${c1.length} 0 0 ${prEnd1} 37297\n`)
})

test('wrap-agy.sh: pressure once per cycle; new CHECKPOINT resets fired and re-runs startup context', (t) => {
  const { dir, run, stateRoot } = makePlugin(t, [startup('s'), pressure('p', 20000)], {
    s: 'cat >/dev/null\necho ctx',
    p: remainingScript('p'),
  })
  const invoke = invoker(dir, run)
  const file = join(dir, 't.jsonl')
  const env = { MULTI_HARNESS_CONTEXT_LIMIT: '40000' }
  writeFileSync(file, transcript('cycle1'))
  assert.equal(sysText(invoke('t.jsonl', { env })), 'p 2668\n')
  assert.ok(existsSync(join(stateRoot, CID, 'fired', 'p')))
  assert.deepEqual(invoke('t.jsonl', { env }).json, {})

  appendFileSync(file, transcript('cycle2'))
  assert.equal(sysText(invoke('t.jsonl', { env })), 'ctx\n')
  assert.ok(!existsSync(join(stateRoot, CID, 'fired')))
  assert.deepEqual(invoke('t.jsonl', { env }).json, {})

  appendFileSync(file, transcript('cycle2-planner'))
  const small = { MULTI_HARNESS_CONTEXT_LIMIT: '2000' }
  assert.match(sysText(invoke('t.jsonl', { env: small })), /^p -236\n$/)
  assert.deepEqual(invoke('t.jsonl', { env: small }).json, {})

  // The first scan of a conversation records an existing CHECKPOINT without reset.
  writeFileSync(join(dir, 'u.jsonl'), transcript('cycle1', 'cycle2'))
  assert.deepEqual(invoke('u.jsonl', { conversationId: 'other-cid', env }).json, {})
})

test('wrap-agy.sh: a handler killed during re-hydration re-hydrates once its claim is over 60 s old', (t) => {
  const { dir, run, stateRoot } = makePlugin(t, [startup('s')], {
    // First reset run hangs until the handler is killed; later runs answer.
    s: 'cat >/dev/null\nif [ -e "$CAPTURE/hung" ]; then echo ctx; else : > "$CAPTURE/hung"; sleep 3; fi',
  })
  const invoke = invoker(dir, run)
  const file = join(dir, 't.jsonl')
  writeFileSync(file, transcript('cycle1'))
  assert.deepEqual(invoke('t.jsonl').json, {})
  appendFileSync(file, transcript('cycle2'))
  const stdin = fixture('pre-invocation', { transcriptPath: file })
  const killed = run('PreInvocation', undefined, stdin, {}, { timeout: 1000, killSignal: 'SIGKILL' })
  assert.equal(killed.code, null, 'handler killed')
  assert.ok(existsSync(join(dir, 'capture', 'hung')))
  assert.deepEqual(invoke('t.jsonl').json, {}, 'claim younger than 60 s is not taken over')
  const old = new Date(Date.now() - 120_000)
  utimesSync(join(stateRoot, CID, 'reset-1.d'), old, old)
  assert.equal(sysText(invoke('t.jsonl')), 'ctx\n', 'new CHECKPOINT not persisted by the killed handler')
  assert.deepEqual(invoke('t.jsonl').json, {}, 'persisted after a completed re-hydration')
})

test('wrap-agy.sh: overlapping handlers after a new CHECKPOINT re-hydrate once; old claims pruned; no probe files left', (t) => {
  const { dir, run, stateRoot } = makePlugin(t, [startup('s')], {
    // The winner's startup waits until the other handler has answered (cap 5 s).
    s: 'cat >/dev/null\necho x >> "$CAPTURE/s.runs"\nn=0\nwhile [ ! -s "$CAPTURE/o1" ] && [ ! -s "$CAPTURE/o2" ] && [ $n -lt 100 ]; do sleep 0.05; n=$((n+1)); done\necho ctx',
  })
  const invoke = invoker(dir, run)
  const file = join(dir, 't.jsonl')
  const cap = join(dir, 'capture')
  const state = join(stateRoot, CID)
  writeFileSync(file, transcript('cycle1'))
  assert.deepEqual(invoke('t.jsonl').json, {})
  const overlap = () => {
    for (const o of ['o1', 'o2', 's.runs']) rmSync(join(cap, o), { force: true })
    writeFileSync(join(dir, 'in.json'), JSON.stringify(fixture('pre-invocation', { transcriptPath: file })))
    const r = spawnSync('sh', ['-c', './hooks/wrap-agy.sh PreInvocation < ../in.json > "$CAPTURE/o1" & ./hooks/wrap-agy.sh PreInvocation < ../in.json > "$CAPTURE/o2" & wait'], {
      cwd: join(dir, 'plugin'),
      env: { PATH: process.env.PATH, HOME: join(dir, 'home'), XDG_STATE_HOME: join(dir, 'state'), TMPDIR: dir, CAPTURE: cap },
    })
    assert.equal(r.status, 0)
    const outs = ['o1', 'o2'].map((o) => JSON.parse(readFileSync(join(cap, o), 'utf8')))
    assert.equal(readFileSync(join(cap, 's.runs'), 'utf8'), 'x\n', 'startup re-run once')
    assert.deepEqual(outs.map((json) => sysText({ json })).sort(), ['ctx\n', undefined])
    assert.deepEqual(invoke('t.jsonl').json, {}, 'reset persisted')
  }
  appendFileSync(file, transcript('cycle2'))
  overlap()
  assert.deepEqual(readdirSync(state).filter((f) => f.startsWith('reset-')), ['reset-1.d'])
  appendFileSync(file, transcript('cycle2'))
  overlap()
  assert.deepEqual(readdirSync(state).filter((f) => f.startsWith('reset-')), ['reset-2.d'])
  assert.deepEqual(readdirSync(state).filter((f) => f.startsWith('.')), [], 'no .transcript.* probe or temp files')
})

test('wrap-agy.sh: a dead claim (no done, over 60 s old, empty pid) has exactly one taker among 4 concurrent dash handlers', (t) => {
  const { dir, run, stateRoot } = makePlugin(t, [startup('s')], { s: 'cat >/dev/null\necho x >> "$CAPTURE/s.runs"\necho ctx' })
  const invoke = invoker(dir, run)
  const cap = join(dir, 'capture')
  const old = new Date(Date.now() - 120_000)
  for (let i = 0; i < 20; i++) {
    const cid = `dead-${i}`
    const file = join(dir, `t${i}.jsonl`)
    writeFileSync(file, transcript('cycle1'))
    assert.deepEqual(invoke(`t${i}.jsonl`, { conversationId: cid }).json, {})
    appendFileSync(file, transcript('cycle2'))
    const claim = join(stateRoot, cid, 'reset-1.d')
    mkdirSync(claim)
    writeFileSync(join(claim, 'pid'), '')
    utimesSync(claim, old, old)
    rmSync(join(cap, 's.runs'), { force: true })
    writeFileSync(join(dir, 'in.json'), JSON.stringify(fixture('pre-invocation', { transcriptPath: file, conversationId: cid })))
    const one = 'dash ./hooks/wrap-agy.sh PreInvocation < ../in.json'
    const r = spawnSync('sh', ['-c', [1, 2, 3, 4].map((k) => `${one} > "$CAPTURE/o${k}" &`).join(' ') + ' wait'], {
      cwd: join(dir, 'plugin'),
      env: { PATH: process.env.PATH, HOME: join(dir, 'home'), XDG_STATE_HOME: join(dir, 'state'), TMPDIR: dir, CAPTURE: cap },
    })
    assert.equal(r.status, 0)
    assert.equal(readFileSync(join(cap, 's.runs'), 'utf8'), 'x\n', `trial ${i}: startup re-run once`)
    const texts = [1, 2, 3, 4].map((k) => sysText({ json: JSON.parse(readFileSync(join(cap, `o${k}`), 'utf8')) }))
    assert.deepEqual(texts.filter(Boolean), ['ctx\n'], `trial ${i}: one winner`)
    assert.deepEqual(invoke(`t${i}.jsonl`, { conversationId: cid }).json, {}, `trial ${i}: reset persisted`)
  }
})

test('wrap-agy.sh: a claim without done younger than 60 s is not taken over', (t) => {
  const { dir, stateRoot, run } = makePlugin(t, [startup('s')], { s: 'cat >/dev/null\necho ctx' })
  const invoke = invoker(dir, run)
  const file = join(dir, 't.jsonl')
  writeFileSync(file, transcript('cycle1'))
  assert.deepEqual(invoke('t.jsonl').json, {})
  appendFileSync(file, transcript('cycle2'))
  const claim = join(stateRoot, CID, 'reset-1.d')
  mkdirSync(claim)
  writeFileSync(join(claim, 'pid'), '')
  assert.deepEqual(invoke('t.jsonl').json, {})
  assert.deepEqual(invoke('t.jsonl').json, {}, 'scan not saved while the claim is held')
  const old = new Date(Date.now() - 120_000)
  utimesSync(claim, old, old)
  assert.equal(sysText(invoke('t.jsonl')), 'ctx\n')
  assert.deepEqual(invoke('t.jsonl').json, {})
})

test('wrap-agy.sh: crossing both thresholds runs only the smaller; re-hydration gets source compact', (t) => {
  const { dir, run, captured, stateRoot } = makePlugin(t, [startup('s'), pressure('hi', 20000), pressure('lo', 5000)], {
    s: capture('s'),
    hi: remainingScript('hi'),
    lo: remainingScript('lo'),
  })
  const invoke = invoker(dir, run)
  const file = join(dir, 't.jsonl')
  writeFileSync(file, transcript('cycle1'))
  // 40000 - used = 2668 left: both crossed, only lo runs, hi consumed.
  assert.equal(sysText(invoke('t.jsonl', { env: { MULTI_HARNESS_CONTEXT_LIMIT: '40000' } })), 'lo 2668\n')
  assert.ok(existsSync(join(stateRoot, CID, 'fired', 'hi')))
  assert.equal(captured('lo').sessionId, CID)
  assert.deepEqual(invoke('t.jsonl', { env: { MULTI_HARNESS_CONTEXT_LIMIT: '40000' } }).json, {})
  appendFileSync(file, transcript('cycle2'))
  invoke('t.jsonl')
  assert.deepEqual([captured('s').source, captured('s').sessionId], ['compact', CID])
  // Gradual in a new conversation: hi alone first, then lo.
  writeFileSync(join(dir, 'g.jsonl'), transcript('cycle1'))
  assert.equal(sysText(invoke('g.jsonl', { conversationId: 'g', env: { MULTI_HARNESS_CONTEXT_LIMIT: '50000' } })), 'hi 12668\n')
  assert.equal(sysText(invoke('g.jsonl', { conversationId: 'g', env: { MULTI_HARNESS_CONTEXT_LIMIT: '40000' } })), 'lo 2668\n')
})

test('wrap-agy.sh: PLANNER_RESPONSE content is never written to the temp directory', (t) => {
  const { dir, run } = makePlugin(t, [pressure('p', ALWAYS)], { p: 'cat >/dev/null\nls -A "$TMPDIR"/wrap-agy.*/ | tr "\\n" " "' })
  writeFileSync(join(dir, 't.jsonl'), transcript('cycle1', 'cycle2', 'cycle2-planner'))
  const text = sysText(invoker(dir, run)('t.jsonl', { env: { MULTI_HARNESS_CONTEXT_LIMIT: '1000' } }))
  assert.equal(typeof text, 'string')
  assert.doesNotMatch(text, /(^| )pr( |$)/)
})

test('wrap-agy.sh: /compact injects compact-instructions (trigger manual) and skips pressure', (t) => {
  const { dir, run, captured, stateRoot } = makePlugin(t, [compact('c'), pressure('p', ALWAYS)], {
    c: `tee "$CAPTURE/c.json" | jq -r '"compact \\(.trigger)"'`,
    p: remainingScript('p'),
  })
  const invoke = invoker(dir, run)
  writeFileSync(join(dir, 't.jsonl'), transcript('cycle1'))
  const env = { MULTI_HARNESS_CONTEXT_LIMIT: '1000' }
  for (const [i, input] of ['/compact', '/compact keep the test list'].entries()) {
    const out = invoke('t.jsonl', { conversationId: `cid-${i}`, lastUserInput: input, env })
    assert.equal(sysText(out), 'compact manual\n', input)
    assert.deepEqual(captured('c'), { event: 'compact-instructions', cwd: '/home/user/ws', trigger: 'manual' })
    assert.ok(!existsSync(join(stateRoot, `cid-${i}`, 'fired')), input)
  }
  for (const [i, input] of ['/compactify', 'please /compact'].entries()) {
    const out = invoke('t.jsonl', { conversationId: `nc-${i}`, lastUserInput: input, env })
    assert.equal(sysText(out), 'p -36332\n', input)
  }
})

test('wrap-agy.sh: limit defaults to 200000; MULTI_HARNESS_CONTEXT_LIMIT overrides; invalid ignored once', (t) => {
  const { dir, run, captured } = makePlugin(t, [pressure('p', ALWAYS)], { p: capture('p') })
  const invoke = invoker(dir, run)
  writeFileSync(join(dir, 't.jsonl'), transcript('cycle1'))
  invoke('t.jsonl', { conversationId: 'a' })
  assert.deepEqual([captured('p').limitTokens, captured('p').remainingTokens], [200000, 200000 - captured('p').usedTokens])
  invoke('t.jsonl', { conversationId: 'b', env: { MULTI_HARNESS_CONTEXT_LIMIT: '50000' } })
  assert.deepEqual([captured('p').limitTokens, captured('p').remainingTokens], [50000, 50000 - captured('p').usedTokens])
  for (const [i, bad] of ['abc', '0', '-5', '12345678901', '', '1e5'].entries()) {
    const env = { MULTI_HARNESS_CONTEXT_LIMIT: bad }
    const first = invoke('t.jsonl', { conversationId: `bad-${i}`, env })
    assert.equal(captured('p').limitTokens, 200000, bad)
    assert.match(first.stderr, new RegExp(`^${PLUGIN}: MULTI_HARNESS_CONTEXT_LIMIT ignored \\(not a positive integer\\)$`, 'm'), bad)
    assert.equal(invoke('t.jsonl', { conversationId: `bad-${i}`, env }).stderr, '', bad)
  }
})

// A `date` shim printing the n-th word of $DATE_SEQ on its n-th call (last word repeats).
function dateShim(dir, seq) {
  const bin = join(dir, `shim-${seq.replaceAll(' ', '-')}`)
  mkdirSync(bin)
  writeFileSync(
    join(bin, 'date'),
    `#!/bin/sh\nn=$(cat "${bin}/count" 2>/dev/null || echo 0); n=$((n + 1)); echo "$n" > "${bin}/count"\n` +
      `set -- ${seq}; v=$1; i=1; for x; do [ "$i" -le "$n" ] && v=$x; i=$((i + 1)); done; echo "$v"\n`,
  )
  chmodSync(join(bin, 'date'), 0o755)
  return { PATH: `${bin}:${process.env.PATH}` }
}

test('wrap-agy.sh: handler deadline skips remaining hooks and caps the script limit', (t) => {
  const { dir, run, stateRoot } = makePlugin(t, [pressure('p1', ALWAYS), pressure('p2', ALWAYS), pressure('slow', ALWAYS)], {
    p1: 'cat >/dev/null\necho one',
    p2: 'cat >/dev/null\necho two',
    slow: 'cat >/dev/null\nsleep 10\necho late',
  })
  const invoke = invoker(dir, run)
  writeFileSync(join(dir, 't.jsonl'), transcript('cycle1'))
  const env = { MULTI_HARNESS_CONTEXT_LIMIT: '1000' }

  // Calls: deadline, p1 marker budget, p1 run budget, then 30 s later.
  const late = invoke('t.jsonl', { conversationId: 'a', env: { ...env, ...dateShim(dir, '1000 1000 1000 1030') } })
  assert.equal(sysText(late), 'one\n')
  assert.match(late.stderr, /handler deadline reached, remaining hooks skipped/)
  assert.equal(late.stderr.match(/deadline/g).length, 1)
  assert.deepEqual(readdirSync(join(stateRoot, 'a', 'fired')), ['p1'])

  // 3 s left: the slow script is killed after 3 s, not the 25 s default.
  const started = Date.now()
  const capped = invoke('t.jsonl', { conversationId: 'b', env: { ...env, ...dateShim(dir, '1000 1000 1000 1000 1000 1000 1022') } })
  assert.ok(Date.now() - started < 8000)
  assert.equal(sysText(capped), 'one\n\ntwo\n')
  assert.match(capped.stderr, /PreInvocation slow: hook timed out after 3s/)
  assert.deepEqual(readdirSync(join(stateRoot, 'b', 'fired')).sort(), ['p1', 'p2', 'slow'])
})

test('wrap-agy.sh: state files are written atomically; corrupt state is rebuilt without reset', (t) => {
  const { dir, run, stateRoot } = makePlugin(t, [startup('s'), pressure('p', ALWAYS)], {
    s: 'cat >/dev/null\necho ctx',
    p: 'cat >/dev/null\necho hot',
  })
  const invoke = invoker(dir, run)
  writeFileSync(join(dir, 't.jsonl'), transcript('cycle1', 'cycle2', 'cycle2-planner'))
  const env = { MULTI_HARNESS_CONTEXT_LIMIT: '1000' }
  invoke('t.jsonl', { env })
  const cdir = join(stateRoot, CID)
  assert.deepEqual(readdirSync(cdir).sort(), ['fired', 'transcript'])
  assert.deepEqual(readdirSync(join(cdir, 'fired')), ['p'])
  assert.match(readFileSync(join(cdir, 'transcript'), 'utf8'), /^\d+ \d+ 1 \d+ 2200\n$/)

  writeFileSync(join(cdir, 'transcript'), 'garbage 1 2\n')
  assert.deepEqual(invoke('t.jsonl', { env }).json, {})
  assert.match(readFileSync(join(cdir, 'transcript'), 'utf8'), /^\d+ \d+ 1 \d+ 2200\n$/)
  assert.ok(!readdirSync(dir).some((f) => f.startsWith('wrap-agy.')), 'temp directory removed')
})

test('wrap-agy.sh: PreInvocation fails open per step; texts and hints join into one systemMessage', (t) => {
  const { dir, run, stateRoot } = makePlugin(t, [
    startup('s'),
    compact('c'),
    pressure('crash', ALWAYS),
    pressure('ok', ALWAYS),
    { id: 'hint', intent: 'pre-tool-hint', if: null },
  ], {
    s: 'cat >/dev/null\necho ctx',
    c: 'cat >/dev/null\necho compact',
    crash: 'cat >/dev/null\nexit 4',
    ok: 'cat >/dev/null\necho pressure',
    hint: 'cat >/dev/null\necho hinted',
  })
  const invoke = invoker(dir, run)
  const env = { MULTI_HARNESS_CONTEXT_LIMIT: '1000' }

  // Transcript not written yet: silent, the diagnostic marker stays unused.
  const missing = invoke('none.jsonl', { env })
  assert.equal(missing.stdout, '{}\n')
  assert.equal(missing.stderr, '')
  assert.ok(!existsSync(join(stateRoot, CID, 'diag-usage')))
  // Unreadable transcript: no pressure, one neutral diagnostic per conversation; nothing else to send.
  mkdirSync(join(dir, 'dir.jsonl'))
  const unreadable = invoke('dir.jsonl', { env })
  assert.equal(unreadable.stdout, '{}\n')
  assert.match(unreadable.stderr, /wrap-agy.sh: transcript\/state unavailable; re-hydration and pressure skipped/)
  assert.equal(invoke('dir.jsonl', { env }).stderr, '')
  assert.equal(sysText(invoke('dir.jsonl', { env, lastUserInput: '/compact' })), 'compact\n')

  // Crashing pressure script: diagnostic, fired anyway, the next one still delivered with the hint.
  writeFileSync(join(dir, 't.jsonl'), transcript('cycle1'))
  run('PreToolUse', 'hint', fixture('pre-tool-edit-file'))
  const out = invoke('t.jsonl', { env })
  assert.equal(sysText(out), 'pressure\n\nhinted\n')
  assert.equal(out.json.injectSteps.length, 1)
  assert.match(out.stderr, /PreInvocation crash: hook exited 4/)
  assert.deepEqual(readdirSync(join(stateRoot, CID, 'fired')).sort(), ['crash', 'ok'])

  // Reset: startup first, then pressure again.
  appendFileSync(join(dir, 't.jsonl'), transcript('cycle2', 'cycle2-planner'))
  assert.equal(sysText(invoke('t.jsonl', { env })), 'ctx\n\npressure\n')

  // Bad stdin and invalid conversation id stay neutral.
  assert.equal(run('PreInvocation', undefined, 'not json').stdout, '{}\n')
  assert.equal(invoke('t.jsonl', { env, conversationId: 'a.b' }).stdout, '{}\n')
})

test('agy script limit at least 2 s below the handler timeout', () => {
  assert.ok(AGY_SCRIPT_TIMEOUT >= 1 && AGY_SCRIPT_TIMEOUT <= AGY_HOOK_TIMEOUT - 2, `${AGY_SCRIPT_TIMEOUT} vs ${AGY_HOOK_TIMEOUT}`)
})
