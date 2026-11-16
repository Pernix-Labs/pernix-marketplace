import { test } from 'node:test'
import assert from 'node:assert/strict'
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

import {
  emitWrapClaudeSh,
  emitOpenCodePluginTs,
  FAIL_OPEN_SH,
  IF_APPLIES_SH,
  RUN_SCRIPT_CAPTURE_SH,
  RUN_SCRIPT_RESULT_SH,
  GUARD_RESPONSE_JQ,
  ENVIRONMENT_MAP_JQ,
} from '../../scripts/lib/hooks.mjs'

const REPO = dirname(dirname(fileURLToPath(import.meta.url)))

// Build a temp plugin tree (hooks/wrap-claude.sh + hooks/bin/*.sh) and run the
// wrapper with a Claude-shaped stdin payload.
function makeWrapper(hooks, binScripts) {
  const dir = mkdtempSync(join(tmpdir(), 'mh-wrap-'))
  mkdirSync(join(dir, 'bin'), { recursive: true })
  writeFileSync(join(dir, 'wrap-claude.sh'), emitWrapClaudeSh('test-plugin', hooks))
  for (const [id, body] of Object.entries(binScripts)) {
    writeFileSync(join(dir, 'bin', `${id}.sh`), body)
  }
  const run = (hookId, payload) => {
    try {
      return {
        code: 0,
        stdout: execFileSync('sh', [join(dir, 'wrap-claude.sh'), hookId], { input: payload }).toString(),
      }
    } catch (err) {
      return { code: err.status ?? -1, stdout: (err.stdout ?? '').toString() }
    }
  }
  return { dir, run }
}

const GUARD = [{ id: 'guard', intent: 'pre-tool-guard', matcher: 'Bash', if: null }]

test('hooks.mjs: shared sh fragments are exported and emitted verbatim by wrap-claude.sh', () => {
  const fragments = { FAIL_OPEN_SH, IF_APPLIES_SH, RUN_SCRIPT_CAPTURE_SH, RUN_SCRIPT_RESULT_SH, GUARD_RESPONSE_JQ, ENVIRONMENT_MAP_JQ }
  const script = emitWrapClaudeSh('test-plugin', [
    ...GUARD,
    { id: 'env', intent: 'environment-export', matcher: null, if: null },
  ])
  for (const [name, fragment] of Object.entries(fragments)) {
    assert.equal(typeof fragment, 'string', name)
    assert.ok(fragment.length > 0, name)
    assert.ok(!fragment.includes('test-plugin'), `${name} is plugin-independent`)
    assert.ok(script.includes(fragment), `${name} appears verbatim`)
  }
})

test('wrap-claude.sh: deny -> permissionDecision deny + reason', () => {
  const { dir, run } = makeWrapper(GUARD, {
    guard: `#!/bin/sh\nprintf '{"decision":"deny","reason":"no rm -rf"}\\n'\n`,
  })
  const out = run('guard', JSON.stringify({ tool_name: 'Bash', tool_input: { command: 'rm -rf x' }, cwd: '/p' }))
  assert.equal(out.code, 0)
  assert.deepEqual(JSON.parse(out.stdout), {
    hookSpecificOutput: {
      hookEventName: 'PreToolUse',
      permissionDecision: 'deny',
      permissionDecisionReason: 'no rm -rf',
    },
  })
  rmSync(dir, { recursive: true, force: true })
})

test('wrap-claude.sh: allow + patch -> updatedInput without granting reminder permissions', () => {
  const { dir, run } = makeWrapper(GUARD, {
    guard: `#!/bin/sh\nprintf '{"decision":"allow","patch":{"command":"ls -la"}}\\n'\n`,
  })
  const out = run('guard', JSON.stringify({ tool_name: 'Bash', tool_input: { command: 'ls' }, cwd: '/p' }))
  const parsed = JSON.parse(out.stdout)
  assert.equal(parsed.hookSpecificOutput.permissionDecision, 'allow')
  assert.deepEqual(parsed.hookSpecificOutput.updatedInput, { command: 'ls -la' })
  assert.equal(parsed.hookSpecificOutput.additionalContext, undefined)
  rmSync(dir, { recursive: true, force: true })
})

test('wrap-claude.sh: bare allow -> no additionalContext/updatedInput keys', () => {
  const { dir, run } = makeWrapper(GUARD, {
    guard: `#!/bin/sh\nprintf '{"decision":"allow"}\\n'\n`,
  })
  const out = run('guard', JSON.stringify({ tool_name: 'Bash', tool_input: {}, cwd: '/p' }))
  const parsed = JSON.parse(out.stdout)
  assert.equal(parsed.hookSpecificOutput.permissionDecision, 'allow')
  assert.equal(parsed.hookSpecificOutput.additionalContext, undefined)
  assert.equal(parsed.hookSpecificOutput.updatedInput, undefined)
  rmSync(dir, { recursive: true, force: true })
})

test('wrap-claude.sh: empty output -> no decision; crash/invalid JSON -> fail open', () => {
  const { dir, run } = makeWrapper(GUARD, {
    guard: '#!/bin/sh\nexit 0\n',
    crashy: '#!/bin/sh\nexit 7\n',
    badjson: `#!/bin/sh\nprintf 'not json\\n'\n`,
    weird: `#!/bin/sh\nprintf '{"decision":"explode"}\\n'\n`,
  })
  const hooks = GUARD.concat([
    { id: 'crashy', intent: 'pre-tool-guard', matcher: null, if: null },
    { id: 'badjson', intent: 'pre-tool-guard', matcher: null, if: null },
    { id: 'weird', intent: 'pre-tool-guard', matcher: null, if: null },
  ])
  rmSync(dir, { recursive: true, force: true })
  const w = makeWrapper(hooks, {
    guard: '#!/bin/sh\nexit 0\n',
    crashy: '#!/bin/sh\nexit 7\n',
    badjson: `#!/bin/sh\nprintf 'not json\\n'\n`,
    weird: `#!/bin/sh\nprintf '{"decision":"explode"}\\n'\n`,
  })
  const payload = JSON.stringify({ tool_name: 'Bash', tool_input: {}, cwd: '/p' })
  for (const id of ['guard', 'crashy', 'badjson', 'weird']) {
    const out = w.run(id, payload)
    assert.equal(out.code, 0, `${id} must fail open`)
    assert.equal(out.stdout, '', `${id} must emit nothing`)
  }
  rmSync(w.dir, { recursive: true, force: true })
})

test('wrap-claude.sh: post-tool-hint result serialization (string verbatim, object compact JSON, absent null)', () => {
  const echo = `#!/bin/sh\ninput=$(cat)\nprintf '%s' "$input" | jq -c '{tool, args, cwd, result}'\n`
  const hooks = [{ id: 'echo', intent: 'post-tool-hint', matcher: 'Edit', if: null }]
  const { dir, run } = makeWrapper(hooks, { echo })

  const unwrap = (out) => JSON.parse(JSON.parse(out.stdout).hookSpecificOutput.additionalContext)

  const obj = run('echo', JSON.stringify({ tool_name: 'Edit', tool_input: { file_path: 'x' }, cwd: '/p', tool_response: { success: true, items: [1, 2] } }))
  assert.equal(unwrap(obj).result, '{"success":true,"items":[1,2]}')

  const str = run('echo', JSON.stringify({ tool_name: 'Edit', tool_input: {}, cwd: '/p', tool_response: 'plain output' }))
  assert.equal(unwrap(str).result, 'plain output')

  const absent = run('echo', JSON.stringify({ tool_name: 'Edit', tool_input: {}, cwd: '/p' }))
  assert.equal(unwrap(absent).result, 'null')
  rmSync(dir, { recursive: true, force: true })
})

test('wrap-claude.sh: startup-context passthrough and hint additionalContext', () => {
  const hooks = [
    { id: 'ctx', intent: 'startup-context', matcher: null, if: null },
    { id: 'hint', intent: 'post-tool-hint', matcher: 'Edit', if: null },
  ]
  const { dir, run } = makeWrapper(hooks, {
    ctx: '#!/bin/sh\nprintf "IN-PROGRESS: one spec\\n"\n',
    hint: '#!/bin/sh\nprintf "[hint] run typecheck\\n"\n',
  })
  const ctx = run('ctx', JSON.stringify({ cwd: '/p', hook_event_name: 'SessionStart' }))
  assert.deepEqual(JSON.parse(ctx.stdout), {
    hookSpecificOutput: { hookEventName: 'SessionStart', additionalContext: 'IN-PROGRESS: one spec\n' },
  })
  const hint = run('hint', JSON.stringify({ tool_name: 'Edit', tool_input: {}, cwd: '/p', tool_response: 'ok' }))
  assert.deepEqual(JSON.parse(hint.stdout), {
    hookSpecificOutput: { hookEventName: 'PostToolUse', additionalContext: '[hint] run typecheck\n' },
  })
  // empty startup output injects nothing
  const { dir: d2, run: r2 } = makeWrapper(hooks, { ctx: '#!/bin/sh\nexit 0\n', hint: '#!/bin/sh\nexit 0\n' })
  assert.equal(r2('ctx', JSON.stringify({ cwd: '/p' })).stdout, '')
  assert.equal(r2('hint', JSON.stringify({ tool_name: 'Edit', tool_input: {}, cwd: '/p', tool_response: 'x' })).stdout, '')
  rmSync(dir, { recursive: true, force: true })
  rmSync(d2, { recursive: true, force: true })
})

test('wrap-claude.sh: if-expression gates the spawn (jq over canonical args)', () => {
  const hooks = [{ id: 'guarded', intent: 'pre-tool-guard', matcher: null, if: '.file_path | endswith(".ts")' }]
  const { dir, run } = makeWrapper(hooks, {
    guarded: `#!/bin/sh\nprintf '{"decision":"deny","reason":"no"}\\n'\n`,
  })
  const base = JSON.stringify({ cwd: '/p' })
  const ts = run('guarded', JSON.stringify({ tool_name: 'Edit', tool_input: { file_path: '/p/a.ts' }, cwd: '/p' }))
  assert.match(ts.stdout, /permissionDecision/)
  const js = run('guarded', JSON.stringify({ tool_name: 'Edit', tool_input: { file_path: '/p/a.js' }, cwd: '/p' }))
  assert.equal(js.stdout, '', 'if-expression must skip non-matching args')
  rmSync(dir, { recursive: true, force: true })
})

// --------------------------- plugin.ts (OpenCode) ---------------------------

const STRIP_TYPES_OK = (() => {
  const [major, minor] = process.versions.node.split('.').map(Number)
  return major > 22 || (major === 22 && minor >= 6)
})()

const tick = () => new Promise((resolve) => setImmediate(resolve))

// Fake OpenCode V2 plugin context: records every registration and feeds
// ctx.event.subscribe from emit().
// histories: sessionID -> message array (or Error to throw) served by
// ctx.session.context; models: ctx.model.list().data.
function fakeCtx(directory = '/proj') {
  const registrations = []
  const handlers = {}
  const subscriptions = []
  const histories = new Map()
  const models = []
  const calls = { context: 0, modelList: 0 }
  const register = (target) => async (point, fn) => {
    registrations.push(`${target}:${point}`)
    handlers[point] = fn
  }
  const ctx = {
    location: { directory, project: { directory } },
    tool: { hook: register('tool'), transform: async () => { registrations.push('tool:transform') } },
    session: {
      hook: register('session'),
      synthetic: async () => ({}),
      context: async ({ sessionID }) => {
        calls.context++
        const h = histories.get(sessionID) ?? []
        if (h instanceof Error) throw h
        return structuredClone(h)
      },
    },
    model: { list: async () => { calls.modelList++; return { location: {}, data: models } } },
    shell: { hook: register('shell') },
    permission: { assert: async () => {} },
    event: {
      subscribe({ signal }) {
        registrations.push('event:subscribe')
        const sub = { queue: [], wake: null, signal }
        subscriptions.push(sub)
        return (async function* () {
          while (!signal.aborted) {
            if (sub.queue.length) { yield sub.queue.shift(); continue }
            await new Promise((resolve) => { sub.wake = resolve; signal.addEventListener('abort', resolve, { once: true }) })
          }
        })()
      },
    },
  }
  const emit = async (event) => {
    for (const sub of subscriptions) { sub.queue.push(event); sub.wake?.() }
    await tick()
    await tick()
  }
  return { ctx, registrations, handlers, subscriptions, emit, histories, models, calls }
}

async function loadPluginTs(t, hooks, binBodies = {}, directory = '/proj') {
  const dir = mkdtempSync(join(tmpdir(), 'mh-oc-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const pluginDir = join(dir, 'p', 'opencode')
  const binDir = join(dir, 'p', 'hooks', 'bin')
  mkdirSync(pluginDir, { recursive: true })
  mkdirSync(binDir, { recursive: true })
  writeFileSync(join(pluginDir, 'plugin.ts'), emitOpenCodePluginTs('p', hooks))
  for (const h of hooks) {
    writeFileSync(join(binDir, `${h.id}.sh`), binBodies[h.id] ?? '')
  }
  const mod = await import(`file://${join(pluginDir, 'plugin.ts')}`)
  const fake = fakeCtx(directory)
  const cleanup = await mod.default.setup(fake.ctx)
  t.after(() => cleanup())
  return { dir, mod, cleanup, ...fake }
}

const before = (tool, input, id = 'c', sessionID = 's') => ({ tool, sessionID, agent: 'build', messageID: 'm', id, input })
const completed = (tool, input, result, id = 'c', sessionID = 's') => ({ ...before(tool, input, id, sessionID), status: 'completed', result })

test('plugin.ts: V2 module shape and only the hook points its intents need', { skip: !STRIP_TYPES_OK }, async (t) => {
  const guard = await loadPluginTs(t, [{ id: 'g', intent: 'pre-tool-guard', matcher: null, if: null }])
  assert.deepEqual(Object.keys(guard.mod.default).sort(), ['id', 'setup'])
  assert.equal(guard.mod.default.id, 'p-hooks')
  assert.equal(typeof guard.cleanup, 'function')
  assert.deepEqual(guard.registrations, ['tool:execute.before'])

  const startup = await loadPluginTs(t, [{ id: 's', intent: 'startup-context', matcher: null, if: null }])
  assert.deepEqual(startup.registrations, ['session:context', 'event:subscribe'])

  const env = await loadPluginTs(t, [{ id: 'e', intent: 'environment-export', matcher: null, if: null }])
  assert.deepEqual(env.registrations, ['shell:create.before'])

  const all = await loadPluginTs(t, [
    { id: 'g', intent: 'pre-tool-guard', matcher: null, if: null },
    { id: 'pre', intent: 'pre-tool-hint', matcher: null, if: null },
    { id: 'post', intent: 'post-tool-hint', matcher: null, if: null },
    { id: 's', intent: 'startup-context', matcher: null, if: null },
    { id: 'e', intent: 'environment-export', matcher: null, if: null },
  ])
  assert.deepEqual(all.registrations, ['tool:execute.before', 'tool:execute.after', 'session:context', 'shell:create.before', 'event:subscribe'])
})

test('plugin.ts: guard deny + matcher pre-check + tool-name normalization', { skip: !STRIP_TYPES_OK }, async (t) => {
  const guardBody = [
    '#!/bin/sh',
    'input=$(cat)',
    'tool=$(printf "%s" "$input" | jq -r ".tool")',
    'cmd=$(printf "%s" "$input" | jq -r ".args.command // empty")',
    'if [ "$tool" = "Bash" ] && printf "%s" "$cmd" | grep -q "rm -rf"; then',
    `  printf '{"decision":"deny","reason":"rm -rf blocked"}\\n'`,
    'fi',
    'exit 0',
  ].join('\n')
  const { handlers } = await loadPluginTs(t, [{ id: 'guard', intent: 'pre-tool-guard', matcher: 'Bash', if: null }], { guard: guardBody })

  // deny on V2 `shell`; canonical stdin carries `Bash`
  await assert.rejects(handlers['execute.before'](before('shell', { command: 'rm -rf x' })), /rm -rf blocked/)
  // matcher pre-check: non-matching tool must not spawn
  await handlers['execute.before'](before('read', { command: 'rm -rf x' }))
  // non-matching command content passes
  await handlers['execute.before'](before('shell', { command: 'ls' }))
})

test('plugin.ts: deny without reason names the hook', { skip: !STRIP_TYPES_OK }, async (t) => {
  const { handlers } = await loadPluginTs(t, [{ id: 'guard', intent: 'pre-tool-guard', matcher: null, if: null }], {
    guard: `#!/bin/sh\nprintf '{"decision":"deny"}'\n`,
  })
  await assert.rejects(handlers['execute.before'](before('shell', {})), /blocked by hook guard/)
})

test('plugin.ts: V2 tool names map to canonical names and Claude matchers', { skip: !STRIP_TYPES_OK }, async (t) => {
  const captureDir = mkdtempSync(join(tmpdir(), 'mh-alias-'))
  t.after(() => rmSync(captureDir, { recursive: true, force: true }))
  const capture = (id) => `#!/bin/sh\njq -r '.tool' >> '${join(captureDir, id)}'\n`
  const hooks = [
    { id: 'bash', intent: 'pre-tool-guard', matcher: 'Bash', if: null },
    { id: 'edit', intent: 'pre-tool-guard', matcher: 'Edit|MultiEdit', if: null },
    { id: 'multi', intent: 'pre-tool-guard', matcher: 'MultiEdit', if: null },
    { id: 'agent', intent: 'pre-tool-guard', matcher: 'Agent', if: null },
    { id: 'task', intent: 'pre-tool-guard', matcher: 'Task', if: null },
    { id: 'question', intent: 'pre-tool-guard', matcher: 'AskUserQuestion', if: null },
    { id: 'list', intent: 'pre-tool-guard', matcher: 'LS', if: null },
    { id: 'all', intent: 'pre-tool-guard', matcher: null, if: null },
  ]
  const { handlers } = await loadPluginTs(t, hooks, Object.fromEntries(hooks.map((h) => [h.id, capture(h.id)])))
  for (const tool of ['shell', 'edit', 'subagent', 'question', 'patch', 'list', 'write', 'read', 'glob', 'grep', 'todowrite', 'webfetch', 'websearch', 'skill']) {
    await handlers['execute.before'](before(tool, {}))
  }
  const seen = (id) => existsSync(join(captureDir, id)) ? readFileSync(join(captureDir, id), 'utf8').trim().split('\n') : []
  assert.deepEqual(seen('bash'), ['Bash'])
  assert.deepEqual(seen('edit'), ['Edit'])
  assert.deepEqual(seen('multi'), ['Edit'])
  assert.deepEqual(seen('agent'), ['Task'])
  assert.deepEqual(seen('task'), ['Task'])
  assert.deepEqual(seen('question'), ['AskUserQuestion'])
  assert.deepEqual(seen('list'), [], 'no List/LS alias on V2')
  assert.deepEqual(seen('all'), ['Bash', 'Edit', 'Task', 'AskUserQuestion', 'patch', 'list', 'Write', 'Read', 'Glob', 'Grep', 'TodoWrite', 'WebFetch', 'WebSearch', 'skill'])
})

test('plugin.ts: native file arguments are canonicalized; patch mutates the original event.input', { skip: !STRIP_TYPES_OK }, async (t) => {
  const { handlers } = await loadPluginTs(t,
    [{ id: 'guard', intent: 'pre-tool-guard', matcher: 'Edit', if: '.file_path | endswith(".ts")' }],
    { guard: '#!/bin/sh\njq -c \'if .tool == "Edit" and .args.old_string == "old" and .args.replace_all == true then {decision:"allow",patch:{new_string:"patched",file_path:"/p/b.ts"}} else error("bad canonical input") end\'\n' },
  )
  const input = { path: '/p/a.ts', oldString: 'old', newString: 'new', replaceAll: true }
  const event = before('edit', input)
  await handlers['execute.before'](event)
  assert.strictEqual(event.input, input)
  assert.deepEqual(input, { path: '/p/b.ts', oldString: 'old', newString: 'patched', replaceAll: true })

  // if-expression skips non-matching args
  const js = { path: '/p/a.js', oldString: 'old', newString: 'new', replaceAll: true }
  await handlers['execute.before'](before('edit', js))
  assert.equal(js.newString, 'new')

  // shell command passes through as command
  const shell = await loadPluginTs(t, [{ id: 'g', intent: 'pre-tool-guard', matcher: 'Bash', if: null }], {
    g: '#!/bin/sh\njq -c \'if .args.command == "ls" then {decision:"allow",patch:{command:"ls -la"}} else empty end\'\n',
  })
  const shellEvent = before('shell', { command: 'ls' })
  await shell.handlers['execute.before'](shellEvent)
  assert.deepEqual(shellEvent.input, { command: 'ls -la' })
})

test('both adapters give every post-tool hint the raw result before pre/post hint injection', { skip: !STRIP_TYPES_OK }, async (t) => {
  const hooks = [
    { id: 'pre', intent: 'pre-tool-hint', matcher: 'Edit', if: null },
    { id: 'post-one', intent: 'post-tool-hint', matcher: 'Edit', if: null },
    { id: 'post-two', intent: 'post-tool-hint', matcher: 'Edit', if: null },
  ]
  const post = (id) => `#!/bin/sh\nresult=$(jq -r '.result')\nprintf '[${id} saw: %s]' "$result"\n`
  const plugin = await loadPluginTs(t, hooks, {
    pre: '#!/bin/sh\nprintf "[PRE]"\n',
    'post-one': post('POST1'),
    'post-two': post('POST2'),
  })

  await plugin.handlers['execute.before'](before('edit', { path: '/p/a.ts' }))
  const event = completed('edit', { path: '/p/a.ts' }, { output: 'RAW' })
  await plugin.handlers['execute.after'](event)
  assert.deepEqual(event.result.content, [
    { type: 'text', text: 'RAW' },
    { type: 'text', text: '[PRE]' },
    { type: 'text', text: '[POST1 saw: RAW]' },
    { type: 'text', text: '[POST2 saw: RAW]' },
  ])
  assert.equal(event.result.output, 'RAW')

  for (const id of ['post-one', 'post-two']) {
    const wrapper = makeWrapper([hooks.find((hook) => hook.id === id)], { [id]: post(id === 'post-one' ? 'POST1' : 'POST2') })
    t.after(() => rmSync(wrapper.dir, { recursive: true, force: true }))
    const result = wrapper.run(id, JSON.stringify({ tool_name: 'Edit', tool_input: { file_path: '/p/a.ts' }, cwd: '/proj', tool_response: 'RAW' }))
    assert.equal(JSON.parse(result.stdout).hookSpecificOutput.additionalContext, `[${id === 'post-one' ? 'POST1' : 'POST2'} saw: RAW]`)
  }
})

test('plugin.ts: hint append for array, string, and absent content; snapshot per V2 result shape', { skip: !STRIP_TYPES_OK }, async (t) => {
  const captureDir = mkdtempSync(join(tmpdir(), 'mh-result-capture-'))
  t.after(() => rmSync(captureDir, { recursive: true, force: true }))
  const hooks = [
    { id: 'pre', intent: 'pre-tool-hint', matcher: null, if: null },
    { id: 'post', intent: 'post-tool-hint', matcher: null, if: null },
  ]
  const plugin = await loadPluginTs(t, hooks, {
    pre: '#!/bin/sh\nprintf "[PRE]"\n',
    post: `#!/bin/sh\njq -r '.result' >> '${join(captureDir, 'post')}'\nprintf '[POST]'\n`,
  })
  const cases = [
    ['array', { content: [{ type: 'text', text: 'one' }, { type: 'file', uri: 'f' }, { type: 'text', text: 'two' }], output: { exit: 0 } }, 'one\ntwo',
      [{ type: 'text', text: 'one' }, { type: 'file', uri: 'f' }, { type: 'text', text: 'two' }, { type: 'text', text: '[PRE]' }, { type: 'text', text: '[POST]' }]],
    ['string', { content: 'plain', output: 'ignored' }, 'plain', 'plain[PRE][POST]'],
    ['absent-string', { output: 'out' }, 'out', [{ type: 'text', text: 'out' }, { type: 'text', text: '[PRE]' }, { type: 'text', text: '[POST]' }]],
    ['absent-object', { output: { ok: true } }, '{"ok":true}', [{ type: 'text', text: '{"ok":true}' }, { type: 'text', text: '[PRE]' }, { type: 'text', text: '[POST]' }]],
    ['absent-null', {}, 'null', [{ type: 'text', text: 'null' }, { type: 'text', text: '[PRE]' }, { type: 'text', text: '[POST]' }]],
  ]
  for (const [id, result, snapshot, content] of cases) {
    await plugin.handlers['execute.before'](before('edit', {}, id))
    const event = completed('edit', {}, result, id)
    await plugin.handlers['execute.after'](event)
    assert.deepEqual(event.result.content, content, id)
    assert.equal(readFileSync(join(captureDir, 'post'), 'utf8').trimEnd().split('\n').at(-1), snapshot.split('\n').at(-1), id)
  }
  const lines = readFileSync(join(captureDir, 'post'), 'utf8')
  assert.equal(lines, 'one\ntwo\nplain\nout\n{"ok":true}\nnull\n')
})

test('plugin.ts: error path appends pre-hints to error text, skips post-hints, clears pending', { skip: !STRIP_TYPES_OK }, async (t) => {
  const captureDir = mkdtempSync(join(tmpdir(), 'mh-error-capture-'))
  t.after(() => rmSync(captureDir, { recursive: true, force: true }))
  const plugin = await loadPluginTs(t, [
    { id: 'pre', intent: 'pre-tool-hint', matcher: null, if: null },
    { id: 'post', intent: 'post-tool-hint', matcher: null, if: null },
  ], {
    pre: '#!/bin/sh\nprintf "[PRE]"\n',
    post: `#!/bin/sh\ntouch '${join(captureDir, 'post-ran')}'\nprintf '[POST]'\n`,
  })
  await plugin.handlers['execute.before'](before('read', { path: '/missing' }))
  const failed = { ...before('read', { path: '/missing' }), status: 'error', error: new Error('File not found') }
  await plugin.handlers['execute.after'](failed)
  assert.equal(failed.error.message, 'File not found\n[PRE]')
  assert.equal(existsSync(join(captureDir, 'post-ran')), false, 'post-tool hint must not run on failed calls')

  // pending entry removed: a later completed call with the same id gets no pre-hint
  const later = completed('read', {}, { content: [] })
  await plugin.handlers['execute.after'](later)
  assert.deepEqual(later.result.content, [{ type: 'text', text: '[POST]' }])

  // non-writable error: hint dropped, no throw, pending still removed
  await plugin.handlers['execute.before'](before('read', {}, 'frozen'))
  const frozen = { ...before('read', {}, 'frozen'), status: 'error', error: Object.freeze({ message: 'boom' }) }
  await plugin.handlers['execute.after'](frozen)
  assert.equal(frozen.error.message, 'boom')
  const again = completed('read', {}, { content: [] }, 'frozen')
  await plugin.handlers['execute.after'](again)
  assert.deepEqual(again.result.content, [{ type: 'text', text: '[POST]' }])
})

test('plugin.ts: pending pre-hints are pruned on session.deleted', { skip: !STRIP_TYPES_OK }, async (t) => {
  const plugin = await loadPluginTs(t, [{ id: 'pre', intent: 'pre-tool-hint', matcher: null, if: null }], {
    pre: '#!/bin/sh\nprintf "[PRE]"\n',
  })
  await plugin.handlers['execute.before'](before('edit', {}, 'c', 'gone'))
  await plugin.handlers['execute.before'](before('edit', {}, 'c', 'kept'))
  await plugin.emit({ type: 'session.deleted', data: { sessionID: 'gone' } })
  const gone = completed('edit', {}, { content: 'x' }, 'c', 'gone')
  await plugin.handlers['execute.after'](gone)
  assert.equal(gone.result.content, 'x')
  const kept = completed('edit', {}, { content: 'x' }, 'c', 'kept')
  await plugin.handlers['execute.after'](kept)
  assert.equal(kept.result.content, 'x[PRE]')
})

test('plugin.ts: startup cached per session, subagent sessions get context, pruned on session.deleted', { skip: !STRIP_TYPES_OK }, async (t) => {
  const plugin = await loadPluginTs(t, [{ id: 'ctx', intent: 'startup-context', matcher: null, if: null }], {
    ctx: `#!/bin/sh\nprintf "CTX LINE\\n"\n`,
  })
  const context = plugin.handlers.context

  const s1 = { sessionID: 'sess1', system: [{ type: 'text', text: 'base' }] }
  await context(s1)
  assert.deepEqual(s1.system, [{ type: 'text', text: 'base' }, { type: 'text', text: 'CTX LINE\n' }])
  writeFileSync(join(plugin.dir, 'p/hooks/bin/ctx.sh'), '#!/bin/sh\nprintf "CHANGED CONTEXT\\n"\n')

  const s1again = { sessionID: 'sess1', system: [] }
  await context(s1again)
  assert.deepEqual(s1again.system, [{ type: 'text', text: 'CTX LINE\n' }], 'cached context must remain in each request')

  const child = { sessionID: 'subagent', system: [] }
  await context(child)
  assert.deepEqual(child.system, [{ type: 'text', text: 'CHANGED CONTEXT\n' }], 'subagent session runs startup scripts too')

  await plugin.emit({ type: 'session.updated', data: { sessionID: 'sess1' } })
  await plugin.emit({ type: 'session.deleted', data: { sessionID: 'sess1' } })
  const s1after = { sessionID: 'sess1', system: [] }
  await context(s1after)
  assert.deepEqual(s1after.system, [{ type: 'text', text: 'CHANGED CONTEXT\n' }], 'cache pruned on session.deleted')

  writeFileSync(join(plugin.dir, 'p/hooks/bin/ctx.sh'), '#!/bin/sh\nexit 0\n')
  const empty = { sessionID: 'empty', system: [] }
  await context(empty)
  assert.deepEqual(empty.system, [], 'empty output pushes nothing')
})

test('plugin.ts: environment export merges valid maps and skips invalid ones', { skip: !STRIP_TYPES_OK }, async (t) => {
  const plugin = await loadPluginTs(t, [
    { id: 'good', intent: 'environment-export', matcher: null, if: null },
    { id: 'badkey', intent: 'environment-export', matcher: null, if: null },
    { id: 'badvalue', intent: 'environment-export', matcher: null, if: null },
    { id: 'crash', intent: 'environment-export', matcher: null, if: null },
  ], {
    good: `#!/bin/sh\njq -c '{GOOD: .cwd, EVENT: .event}'\n`,
    badkey: `#!/bin/sh\nprintf '{"BAD-KEY":"x"}'\n`,
    badvalue: `#!/bin/sh\nprintf '{"NUM":1}'\n`,
    crash: '#!/bin/sh\nexit 3\n',
  })
  const event = { cwd: '/work', command: 'ls', env: { EXISTING: 'keep' } }
  await plugin.handlers['create.before'](event)
  assert.deepEqual(event.env, { EXISTING: 'keep', GOOD: '/work', EVENT: 'environment-export' })
})

test('plugin.ts: guard fail-open on script crash, invalid JSON, and invalid guard shape', { skip: !STRIP_TYPES_OK }, async (t) => {
  const { handlers } = await loadPluginTs(t, [
    { id: 'crashy', intent: 'pre-tool-guard', matcher: null, if: null },
    { id: 'badjson', intent: 'pre-tool-guard', matcher: null, if: null },
    { id: 'weird', intent: 'pre-tool-guard', matcher: null, if: null },
  ], {
    crashy: '#!/bin/sh\nexit 9\n',
    badjson: `#!/bin/sh\nprintf 'garbage\\n'\n`,
    weird: `#!/bin/sh\nprintf '{"decision":"explode"}'\n`,
  })
  await handlers['execute.before'](before('shell', {}))
})

test('plugin.ts: pre-hint failure fails open while guard deny still throws', { skip: !STRIP_TYPES_OK }, async (t) => {
  const { handlers } = await loadPluginTs(t, [
    { id: 'guard', intent: 'pre-tool-guard', matcher: 'Bash', if: null },
    { id: 'pre', intent: 'pre-tool-hint', matcher: null, if: null },
  ], {
    guard: `#!/bin/sh\nprintf '{"decision":"deny","reason":"denied by guard"}'\n`,
    pre: '#!/bin/sh\nprintf "[PRE]"\n',
  })
  const errors = t.mock.method(console, 'error', () => {})
  const hostile = new Proxy({}, { ownKeys() { throw new Error('hostile input') } })
  await handlers['execute.before'](before('edit', hostile))
  assert.ok(errors.mock.calls.some(({ arguments: args }) => String(args[0]).includes('pre-tool-hint failed; failing open') && String(args[1]).includes('hostile input')))
  await assert.rejects(handlers['execute.before'](before('shell', { command: 'ls' })), /denied by guard/)
})

test('both adapters reject malformed guard responses and preserve nested patch replacement', { skip: !STRIP_TYPES_OK }, async (t) => {
  for (const value of [{ decision: 'deny', reason: {} }, { decision: 'allow', patch: [] }, { decision: 'allow', patch: null }, ['deny']]) {
    const script = `#!/bin/sh\nprintf '%s' '${JSON.stringify(value)}'\n`
    const wrapper = makeWrapper(GUARD, { guard: script })
    t.after(() => rmSync(wrapper.dir, { recursive: true, force: true }))
    assert.equal(wrapper.run('guard', JSON.stringify({ tool_name: 'Bash', tool_input: {} })).stdout, '')
    const plugin = await loadPluginTs(t, GUARD, { guard: script })
    const event = before('shell', {})
    await plugin.handlers['execute.before'](event)
    assert.deepEqual(event.input, {})
  }
  const wrapper = makeWrapper(GUARD, { guard: '#!/bin/sh\nprintf \'{"decision":"allow","patch":{"nested":{"replace":true}}}\'\n' })
  t.after(() => rmSync(wrapper.dir, { recursive: true, force: true }))
  const output = wrapper.run('guard', JSON.stringify({ tool_name: 'Bash', tool_input: { nested: { old: true }, keep: 1 } }))
  assert.deepEqual(JSON.parse(output.stdout).hookSpecificOutput.updatedInput, { nested: { replace: true }, keep: 1 })
})

test('Claude if expressions containing shell syntax remain literal data', (t) => {
  const wrapper = makeWrapper([{ id: 'guard', intent: 'pre-tool-guard', matcher: null, if: '.text == "$(false)"' }], {
    guard: '#!/bin/sh\nprintf \'{"decision":"deny","reason":"literal match"}\'\n',
  })
  t.after(() => rmSync(wrapper.dir, { recursive: true, force: true }))
  const out = wrapper.run('guard', JSON.stringify({ tool_name: 'Bash', tool_input: { text: '$(false)' } }))
  assert.equal(JSON.parse(out.stdout).hookSpecificOutput.permissionDecision, 'deny')
})

test('plugin.ts: cleanup aborts the event subscription', { skip: !STRIP_TYPES_OK }, async (t) => {
  const plugin = await loadPluginTs(t, [{ id: 'ctx', intent: 'startup-context', matcher: null, if: null }], {
    ctx: '#!/bin/sh\nprintf "CTX"\n',
  })
  assert.equal(plugin.subscriptions.length, 1)
  assert.equal(plugin.subscriptions[0].signal.aborted, false)
  await plugin.cleanup()
  assert.equal(plugin.subscriptions[0].signal.aborted, true)
})

test('plugin.ts: relative file paths resolve against location.directory like OpenCode before hooks see file_path', { skip: !STRIP_TYPES_OK }, async (t) => {
  const project = mkdtempSync(join(tmpdir(), 'mh-oc-loc-'))
  t.after(() => rmSync(project, { recursive: true, force: true }))
  const { handlers } = await loadPluginTs(t,
    [{ id: 'echo', intent: 'pre-tool-guard', matcher: null, if: null }],
    { echo: '#!/bin/sh\njq -c \'{decision:"deny",reason:(.args|tojson)}\'\n' },
    project,
  )
  const canonical = async (tool, input) => {
    try {
      await handlers['execute.before'](before(tool, input))
    } catch (error) {
      return JSON.parse(error.message)
    }
    assert.fail('echo guard must deny')
  }
  const target = join(project, 'docs/specs/x/requirements.md')
  for (const tool of ['edit', 'write', 'read']) {
    const args = await canonical(tool, { path: 'docs/specs/x/requirements.md' })
    assert.equal(args.file_path, target, tool)
    assert.equal(args.path, undefined, `${tool}: no second field carries the model-supplied path`)
  }
  for (const input of ['./docs/specs/x/requirements.md', 'src/../docs/specs/x/requirements.md', 'docs//specs/x/requirements.md']) {
    assert.equal((await canonical('edit', { path: input })).file_path, target, input)
  }
  assert.equal((await canonical('edit', { path: '../outside/file.md' })).file_path, join(dirname(project), 'outside/file.md'))
  assert.equal((await canonical('edit', { path: target })).file_path, target)
  assert.equal((await canonical('edit', { path: '/a/b/../c' })).file_path, '/a/c')

  const saved = { HOME: process.env.HOME, OPENCODE_TEST_HOME: process.env.OPENCODE_TEST_HOME }
  t.after(() => {
    for (const [k, v] of Object.entries(saved)) { if (v === undefined) delete process.env[k]; else process.env[k] = v }
  })
  delete process.env.OPENCODE_TEST_HOME
  process.env.HOME = '/home/fake'
  assert.equal((await canonical('read', { path: '~' })).file_path, '/home/fake')
  assert.equal((await canonical('read', { path: '~/notes.md' })).file_path, '/home/fake/notes.md')
  process.env.OPENCODE_TEST_HOME = '/home/test'
  assert.equal((await canonical('write', { path: '~/notes.md' })).file_path, '/home/test/notes.md')

  assert.equal((await canonical('edit', { path: '' })).file_path, '')
  assert.equal((await canonical('edit', { oldString: 'a' })).file_path, undefined)
  assert.equal((await canonical('edit', { path: 42 })).file_path, 42)
  assert.equal((await canonical('shell', { command: 'cat docs/a.md', path: 'rel' })).path, 'rel')
  assert.deepEqual(await canonical('grep', { pattern: 'x', path: 'docs' }), { pattern: 'x', path: 'docs' })
  assert.deepEqual(await canonical('glob', { pattern: '*.md', path: 'docs' }), { pattern: '*.md', path: 'docs' })
})

test('plugin.ts: guard patch file_path maps back to an absolute native path', { skip: !STRIP_TYPES_OK }, async (t) => {
  const project = mkdtempSync(join(tmpdir(), 'mh-oc-loc-'))
  t.after(() => rmSync(project, { recursive: true, force: true }))
  const { handlers } = await loadPluginTs(t,
    [{ id: 'g', intent: 'pre-tool-guard', matcher: 'Edit', if: null }],
    { g: '#!/bin/sh\njq -c \'{decision:"allow",patch:{file_path:(.args.file_path + ".bak")}}\'\n' },
    project,
  )
  const input = { path: 'src/a.ts', oldString: 'a', newString: 'b' }
  await handlers['execute.before'](before('edit', input))
  assert.deepEqual(input, { path: join(project, 'src/a.ts.bak'), oldString: 'a', newString: 'b' })
})

// --------------------------- Claude: context pressure ---------------------------

const CLAUDE_FIXTURES = join(REPO, 'fixtures', 'claude')
const PRESSURE_HOOKS = [
  { id: 'pressure', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 999999999 },
  { id: 'compact', intent: 'compact-instructions', matcher: null, if: null },
]
// Echo canonical stdin and count runs.
const PRESSURE_SCRIPT = `#!/bin/sh\nstdin=$(cat)\nprintf 'x' >> "$COUNT_FILE"\nprintf '%s' "$stdin"\n`

// A plugin with both new intents in a sandbox: isolated HOME, state, config and
// project dirs; no inherited CLAUDE_* / ANTHROPIC_* variables.
function pressureSandbox({ hooks = PRESSURE_HOOKS, scripts = {} } = {}) {
  const root = mkdtempSync(join(tmpdir(), 'mh-pressure-'))
  const plugin = join(root, 'plugin')
  mkdirSync(join(plugin, 'bin'), { recursive: true })
  writeFileSync(join(plugin, 'wrap-claude.sh'), emitWrapClaudeSh('test-plugin', hooks))
  for (const [id, body] of Object.entries({ pressure: PRESSURE_SCRIPT, compact: PRESSURE_SCRIPT, ...scripts })) {
    writeFileSync(join(plugin, 'bin', `${id}.sh`), body)
  }
  const dirs = { home: join(root, 'home'), state: join(root, 'state'), config: join(root, 'config'), project: join(root, 'project') }
  for (const d of Object.values(dirs)) mkdirSync(d, { recursive: true })
  const countFile = join(root, 'count')
  const baseEnv = {
    PATH: process.env.PATH,
    HOME: dirs.home,
    XDG_STATE_HOME: dirs.state,
    CLAUDE_CONFIG_DIR: dirs.config,
    CLAUDE_PROJECT_DIR: dirs.project,
    COUNT_FILE: countFile,
  }
  const run = (hookId, payload, env = {}, opts = {}) => {
    const r = spawnSync('sh', [join(plugin, 'wrap-claude.sh'), hookId], {
      input: JSON.stringify(payload),
      env: { ...baseEnv, ...env },
      ...opts,
    })
    return { code: r.status, stdout: r.stdout.toString(), stderr: r.stderr.toString() }
  }
  const runs = () => (existsSync(countFile) ? readFileSync(countFile, 'utf8').length : 0)
  const sessionDir = (sid) => join(dirs.state, 'multi-harness', 'claude', 'test-plugin', sid)
  const cleanup = () => rmSync(root, { recursive: true, force: true })
  return { root, dirs, run, runs, sessionDir, cleanup }
}

function writeTranscript(dir, name, model, used) {
  const file = join(dir, name)
  const line = {
    type: 'assistant',
    isSidechain: false,
    message: { id: 'msg_x', model, usage: { input_tokens: used, cache_read_input_tokens: 0, cache_creation_input_tokens: 0, output_tokens: 0 } },
  }
  writeFileSync(file, JSON.stringify({ type: 'user', message: { content: 'hi' } }) + '\n' + JSON.stringify(line) + '\n')
  return file
}

const ptu = (transcript, extra = {}) => ({
  session_id: 'sess-1',
  transcript_path: transcript,
  cwd: '/proj',
  hook_event_name: 'PostToolUse',
  tool_name: 'Bash',
  tool_input: {},
  tool_response: 'ok',
  ...extra,
})

function context(out) {
  const parsed = JSON.parse(out.stdout)
  return { event: parsed.hookSpecificOutput.hookEventName, canonical: JSON.parse(parsed.hookSpecificOutput.additionalContext) }
}

test('wrap-claude.sh pressure: usage after last compact_boundary, iterations rule, model from requestedModel', () => {
  const sb = pressureSandbox()
  try {
    const out = sb.run('pressure', ptu(join(CLAUDE_FIXTURES, 'transcript-cycle.jsonl')))
    assert.equal(out.code, 0)
    const { event, canonical } = context(out)
    assert.equal(event, 'PostToolUse')
    // 43000 from msg_2's last message iteration; sidechain, <synthetic>, quoted
    // tool-result text and pre-boundary lines ignored. claude-opus-5[1m] -> 1M window.
    assert.deepEqual(canonical, { event: 'context-pressure-hint', cwd: '/proj', sessionId: 'sess-1', usedTokens: 43000, limitTokens: 967000, remainingTokens: 924000 })

    const top = sb.run('pressure', ptu(join(CLAUDE_FIXTURES, 'transcript-iterations-top.jsonl'), { session_id: 'sess-2' }))
    assert.equal(context(top).canonical.usedTokens, 60000)
    assert.equal(context(top).canonical.limitTokens, 167000)
    assert.equal(context(top).canonical.remainingTokens, 107000)
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh pressure: boundary without assistant line is a silent skip', () => {
  const sb = pressureSandbox()
  try {
    const out = sb.run('pressure', ptu(join(CLAUDE_FIXTURES, 'transcript-boundary-only.jsonl')))
    assert.deepEqual(out, { code: 0, stdout: '', stderr: '' })
    assert.equal(sb.runs(), 0)
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh pressure: oversized leading line is dropped by the tail window; no usage in a large file -> one diagnostic', () => {
  const sb = pressureSandbox()
  try {
    const big = 'x'.repeat(5 * 1024 * 1024)
    const lead = join(sb.root, 'lead.jsonl')
    writeFileSync(lead, JSON.stringify({ type: 'user', message: { content: big } }) + '\n' + readFileSync(join(CLAUDE_FIXTURES, 'transcript-cycle.jsonl'), 'utf8'))
    assert.equal(context(sb.run('pressure', ptu(lead))).canonical.usedTokens, 43000)

    const tailOnly = join(sb.root, 'tail.jsonl')
    writeFileSync(tailOnly, readFileSync(join(CLAUDE_FIXTURES, 'transcript-cycle.jsonl'), 'utf8') + JSON.stringify({ type: 'user', message: { content: big } }) + '\n')
    const first = sb.run('pressure', ptu(tailOnly, { session_id: 'sess-big' }))
    assert.equal(first.stdout, '')
    assert.match(first.stderr, /context usage unavailable/)
    const second = sb.run('pressure', ptu(tailOnly, { session_id: 'sess-big' }))
    assert.deepEqual(second, { code: 0, stdout: '', stderr: '' })
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh pressure: empty or unreadable transcript_path -> one diagnostic per session, no run', () => {
  const sb = pressureSandbox()
  try {
    const a = sb.run('pressure', ptu(''))
    assert.equal(a.stdout, '')
    assert.match(a.stderr, /context usage unavailable/)
    assert.equal(sb.run('pressure', ptu(join(sb.root, 'missing.jsonl'))).stderr, '')
    assert.match(sb.run('pressure', ptu('', { session_id: 'other' })).stderr, /context usage unavailable/)
    assert.equal(sb.runs(), 0)
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh pressure: limit precedence (env, settings files, model table, PCT)', () => {
  const sb = pressureSandbox()
  const settings = (name) => readFileSync(join(CLAUDE_FIXTURES, 'settings', name), 'utf8')
  const place = ({ user, project, local } = {}) => {
    for (const [file, name] of [
      [join(sb.dirs.config, 'settings.json'), user],
      [join(sb.dirs.project, '.claude', 'settings.json'), project],
      [join(sb.dirs.project, '.claude', 'settings.local.json'), local],
    ]) {
      rmSync(file, { force: true })
      if (name) {
        mkdirSync(dirname(file), { recursive: true })
        writeFileSync(file, settings(name))
      }
    }
  }
  let n = 0
  const limit = (model, env = {}, files = {}) => {
    place(files)
    const sid = `limit-${n++}`
    const t = writeTranscript(sb.root, `${sid}.jsonl`, model, 50000)
    const out = sb.run('pressure', ptu(t, { session_id: sid }), env)
    return context(out).canonical.limitTokens
  }
  const opus = 'claude-opus-5-20261001'
  const custom = { ANTHROPIC_BASE_URL: 'http://127.0.0.1:9' }
  try {
    // Model table.
    assert.equal(limit('claude-haiku-4-5-20251001'), 167000)
    assert.equal(limit(opus), 967000)
    assert.equal(limit(opus, { ANTHROPIC_BASE_URL: 'https://api.anthropic.com/v1' }), 967000)
    assert.equal(limit(opus, custom), 167000)
    assert.equal(limit(opus, { ...custom, CLAUDE_CODE_USE_BEDROCK: '1' }), 967000)
    assert.equal(limit('claude-sonnet-4-6[1m]', custom), 967000)
    assert.equal(limit('claude-sonnet-4-6[1m]', { CLAUDE_CODE_DISABLE_1M_CONTEXT: '1' }), 167000)
    assert.equal(limit('claude-unknown-9'), 167000)
    // CLAUDE_CODE_AUTO_COMPACT_WINDOW: suffix, clamp, min with model window, unparsable ignored.
    assert.equal(limit(opus, { CLAUDE_CODE_AUTO_COMPACT_WINDOW: '300k' }), 267000)
    assert.equal(limit(opus, { CLAUDE_CODE_AUTO_COMPACT_WINDOW: '2M' }), 967000)
    assert.equal(limit(opus, { CLAUDE_CODE_AUTO_COMPACT_WINDOW: '50000' }), 67000)
    assert.equal(limit('claude-haiku-4-5', { CLAUDE_CODE_AUTO_COMPACT_WINDOW: '300000' }), 167000)
    assert.equal(limit(opus, { CLAUDE_CODE_AUTO_COMPACT_WINDOW: '30x' }), 967000)
    // Settings: per-model beats top-level in one file; last defining file wins; "auto" = none; invalid skipped.
    assert.equal(limit(opus, {}, { user: 'user-permodel.json' }), 667000)
    assert.equal(limit('claude-opus-4-8', {}, { user: 'user-permodel.json' }), 367000)
    assert.equal(limit(opus, {}, { user: 'user-permodel.json', project: 'project-top.json' }), 467000)
    assert.equal(limit(opus, {}, { user: 'project-top.json', project: 'project-permodel.json' }), 567000)
    assert.equal(limit(opus, {}, { user: 'user-permodel.json', project: 'project-top.json', local: 'local-auto.json' }), 967000)
    assert.equal(limit(opus, {}, { project: 'project-top.json', local: 'invalid.json' }), 467000)
    assert.equal(limit(opus, { CLAUDE_CODE_AUTO_COMPACT_WINDOW: '200000' }, { user: 'user-permodel.json' }), 167000)
    // PCT override only lowers.
    assert.equal(limit(opus, { CLAUDE_CODE_AUTO_COMPACT_WINDOW: '100000', CLAUDE_AUTOCOMPACT_PCT_OVERRIDE: '50' }), 40000)
    assert.equal(limit(opus, { CLAUDE_CODE_AUTO_COMPACT_WINDOW: '100000', CLAUDE_AUTOCOMPACT_PCT_OVERRIDE: '99' }), 67000)
    assert.equal(limit(opus, { CLAUDE_CODE_AUTO_COMPACT_WINDOW: '100000', CLAUDE_AUTOCOMPACT_PCT_OVERRIDE: '0' }), 67000)
    // MULTI_HARNESS_CONTEXT_LIMIT beats everything.
    assert.equal(limit(opus, { MULTI_HARNESS_CONTEXT_LIMIT: '60000', CLAUDE_CODE_AUTO_COMPACT_WINDOW: '100000' }, { user: 'user-permodel.json' }), 60000)
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh pressure: settings window too small for a positive limit -> undeterminable, one diagnostic', () => {
  const sb = pressureSandbox()
  try {
    writeFileSync(join(sb.dirs.config, 'settings.json'), '{"autoCompactWindow":20000}')
    const t = writeTranscript(sb.root, 't.jsonl', 'claude-haiku-4-5', 50000)
    const first = sb.run('pressure', ptu(t))
    assert.equal(first.code, 0)
    assert.equal(first.stdout, '')
    assert.match(first.stderr, /context limit unavailable/)
    assert.deepEqual(sb.run('pressure', ptu(t)), { code: 0, stdout: '', stderr: '' })
    assert.equal(sb.runs(), 0)
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh: unset HOME never aborts; pressure fails open, PreCompact passthrough still prints', () => {
  const sb = pressureSandbox({ scripts: { compact: `#!/bin/sh\nstdin=$(cat)\nprintf 'KEEP %s' "$stdin"\n` } })
  try {
    const t = writeTranscript(sb.root, 't.jsonl', 'claude-haiku-4-5', 160000)
    const bare = { PATH: process.env.PATH }
    const wrapper = join(sb.root, 'plugin', 'wrap-claude.sh')
    const run = (id, payload, env) => {
      const r = spawnSync('env', ['-i', ...Object.entries(env).map(([k, v]) => `${k}=${v}`), 'sh', wrapper, id], { input: JSON.stringify(payload) })
      return { code: r.status, stdout: r.stdout.toString(), stderr: r.stderr.toString() }
    }
    const ups = { session_id: 'sess-1', transcript_path: t, cwd: '/proj', hook_event_name: 'UserPromptSubmit', prompt: 'go' }
    const pressure = run('pressure', ups, bare)
    assert.equal(pressure.code, 0)
    assert.equal(pressure.stdout, '')
    assert.match(pressure.stderr, /neither XDG_STATE_HOME nor HOME set; context-pressure-hint skipped/)
    const pre = { session_id: 's', transcript_path: '', cwd: '/proj', hook_event_name: 'PreCompact', trigger: 'auto', custom_instructions: null }
    assert.deepEqual(run('compact', pre, bare), { code: 0, stdout: 'KEEP {"event":"compact-instructions","cwd":"/proj","trigger":"auto"}', stderr: '' })
    // XDG_STATE_HOME alone is enough; user settings are skipped without HOME.
    const fired = run('pressure', ups, { ...bare, XDG_STATE_HOME: sb.dirs.state, COUNT_FILE: join(sb.root, 'count') })
    assert.equal(fired.code, 0)
    assert.equal(context(fired).canonical.limitTokens, 167000)
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh pressure: invalid MULTI_HARNESS_CONTEXT_LIMIT ignored with one diagnostic per session', () => {
  const sb = pressureSandbox({ hooks: [{ id: 'pressure', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 1 }] })
  try {
    const t = writeTranscript(sb.root, 't.jsonl', 'claude-haiku-4-5', 1000)
    const env = { MULTI_HARNESS_CONTEXT_LIMIT: '12abc' }
    const first = sb.run('pressure', ptu(t), env)
    assert.equal(first.stdout, '')
    assert.match(first.stderr, /^test-plugin: MULTI_HARNESS_CONTEXT_LIMIT ignored \(not a positive integer\)\n$/)
    assert.equal(sb.run('pressure', ptu(t), env).stderr, '')
    for (const bad of ['0', '-5', '12345678901']) {
      assert.match(sb.run('pressure', ptu(t, { session_id: `s${bad}` }), { MULTI_HARNESS_CONTEXT_LIMIT: bad }).stderr, /ignored/)
    }
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh pressure: fires once per cycle, again after SessionStart compact; threshold respected', () => {
  const hooks = [{ id: 'pressure', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 50000 }]
  const sb = pressureSandbox({ hooks })
  try {
    const t = writeTranscript(sb.root, 't.jsonl', 'claude-haiku-4-5', 60000)
    const env = { MULTI_HARNESS_CONTEXT_LIMIT: '100000' }
    const below = writeTranscript(sb.root, 'below.jsonl', 'claude-haiku-4-5', 49999)
    assert.equal(sb.run('pressure', ptu(below), env).stdout, '')
    assert.equal(sb.runs(), 0)

    const ups = { session_id: 'sess-1', transcript_path: t, cwd: '/proj', hook_event_name: 'UserPromptSubmit', prompt: 'go' }
    const first = sb.run('pressure', ups, env)
    assert.equal(context(first).event, 'UserPromptSubmit')
    assert.equal(context(first).canonical.remainingTokens, 40000)
    assert.ok(existsSync(join(sb.sessionDir('sess-1'), 'fired-pressure.d')))
    assert.equal(sb.run('pressure', ptu(t), env).stdout, '')
    assert.equal(sb.run('pressure', ups, env).stdout, '')

    const start = (source) => sb.run('pressure', { session_id: 'sess-1', transcript_path: t, cwd: '/proj', hook_event_name: 'SessionStart', source }, env)
    assert.deepEqual(start('resume'), { code: 0, stdout: '', stderr: '' })
    assert.equal(sb.run('pressure', ptu(t), env).stdout, '')
    assert.deepEqual(start('compact'), { code: 0, stdout: '', stderr: '' })
    assert.equal(context(sb.run('pressure', ptu(t), env)).event, 'PostToolUse')
    assert.equal(sb.runs(), 2)
    // Other sessions keep their own state.
    assert.notEqual(sb.run('pressure', ptu(t, { session_id: 'sess-2' }), env).stdout, '')
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh pressure: concurrent invocations on one session fire once', async () => {
  const sb = pressureSandbox({ hooks: [{ id: 'pressure', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 50000 }] })
  const wrapper = join(sb.root, 'plugin', 'wrap-claude.sh')
  const env = {
    PATH: process.env.PATH,
    HOME: sb.dirs.home,
    XDG_STATE_HOME: sb.dirs.state,
    CLAUDE_CONFIG_DIR: sb.dirs.config,
    CLAUDE_PROJECT_DIR: sb.dirs.project,
    COUNT_FILE: join(sb.root, 'count'),
    MULTI_HARNESS_CONTEXT_LIMIT: '100000',
  }
  const runAsync = (payload) =>
    new Promise((resolve, reject) => {
      const child = spawn('sh', [wrapper, 'pressure'], { env })
      let stdout = ''
      child.stdout.on('data', (d) => (stdout += d))
      child.on('error', reject)
      child.on('close', (code) => resolve({ code, stdout }))
      child.stdin.end(JSON.stringify(payload))
    })
  try {
    const t = writeTranscript(sb.root, 't.jsonl', 'claude-haiku-4-5', 60000)
    for (let trial = 0; trial < 5; trial++) {
      const sid = `conc-${trial}`
      const results = await Promise.all(Array.from({ length: 6 }, () => runAsync(ptu(t, { session_id: sid }))))
      assert.ok(results.every((r) => r.code === 0))
      assert.equal(results.filter((r) => r.stdout !== '').length, 1, `trial ${trial}`)
      assert.equal(sb.runs(), trial + 1, `trial ${trial}`)
    }
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh pressure: SessionStart prunes session dirs untouched for over 24 h', () => {
  const sb = pressureSandbox()
  try {
    const old = sb.sessionDir('old-session')
    mkdirSync(old, { recursive: true })
    const past = new Date(Date.now() - 25 * 3600 * 1000)
    utimesSync(old, past, past)
    sb.run('pressure', { session_id: 'sess-1', cwd: '/proj', hook_event_name: 'SessionStart', source: 'startup' })
    assert.equal(existsSync(old), false)
    assert.equal(existsSync(sb.sessionDir('sess-1')), true)
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh pressure: subagent events and invalid session ids never measure or fire', () => {
  const sb = pressureSandbox()
  try {
    const t = writeTranscript(sb.root, 't.jsonl', 'claude-haiku-4-5', 160000)
    const sub = sb.run('pressure', ptu(t, { agent_id: 'a123', agent_type: 'general-purpose' }))
    assert.deepEqual(sub, { code: 0, stdout: '', stderr: '' })
    assert.equal(existsSync(sb.sessionDir('sess-1')), false)
    // agent_type alone is not a subagent marker.
    assert.notEqual(sb.run('pressure', ptu(t, { agent_type: 'general-purpose' })).stdout, '')
    for (const sid of ['../x', '', 'a'.repeat(129)]) {
      const out = sb.run('pressure', ptu(t, { session_id: sid }))
      assert.equal(out.code, 0)
      assert.equal(out.stdout, '')
      assert.match(out.stderr, /invalid session_id/)
    }
    assert.equal(sb.runs(), 1)
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh pressure: script crash, empty output, and timeout fail open and consume the cycle', () => {
  const t = (sb) => writeTranscript(sb.root, 't.jsonl', 'claude-haiku-4-5', 160000)
  for (const [name, body] of [
    ['crash', `#!/bin/sh\nprintf 'x' >> "$COUNT_FILE"\nexit 3\n`],
    ['empty', `#!/bin/sh\nprintf 'x' >> "$COUNT_FILE"\n`],
  ]) {
    const sb = pressureSandbox({ scripts: { pressure: body } })
    try {
      const out = sb.run('pressure', ptu(t(sb)))
      assert.equal(out.code, 0, name)
      assert.equal(out.stdout, '', name)
      if (name === 'crash') assert.match(out.stderr, /exited 3/)
      assert.equal(sb.run('pressure', ptu(t(sb))).stdout, '', name)
      assert.equal(sb.runs(), 1, name)
    } finally {
      sb.cleanup()
    }
  }
  const sb = pressureSandbox({ scripts: { pressure: `#!/bin/sh\nprintf 'x' >> "$COUNT_FILE"\nsleep 1\necho late\n` } })
  try {
    const killed = sb.run('pressure', ptu(t(sb)), {}, { timeout: 300 })
    assert.equal(killed.stdout, '')
    assert.equal(sb.run('pressure', ptu(t(sb))).stdout, '')
    assert.equal(sb.runs(), 1)
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh compact-instructions: raw stdout passthrough, trigger mapping, empty output, never blocks', () => {
  const sb = pressureSandbox({
    scripts: {
      compact: `#!/bin/sh\nstdin=$(cat)\nprintf 'KEEP %s\\n\\n' "$stdin"\n`,
      quiet: '#!/bin/sh\nexit 0\n',
      boom: '#!/bin/sh\necho partial\nexit 2\n',
    },
    hooks: [
      { id: 'compact', intent: 'compact-instructions', matcher: null, if: null },
      { id: 'quiet', intent: 'compact-instructions', matcher: null, if: null },
      { id: 'boom', intent: 'compact-instructions', matcher: null, if: null },
    ],
  })
  try {
    const pre = (trigger) => ({ session_id: 's', transcript_path: '', cwd: '/proj', hook_event_name: 'PreCompact', trigger, custom_instructions: null })
    for (const [trigger, expected] of [['manual', 'manual'], ['auto', 'auto'], ['other', 'unknown'], [undefined, 'unknown']]) {
      const out = sb.run('compact', pre(trigger))
      assert.equal(out.code, 0)
      assert.equal(out.stdout, `KEEP {"event":"compact-instructions","cwd":"/proj","trigger":"${expected}"}\n\n`)
    }
    assert.deepEqual(sb.run('quiet', pre('auto')), { code: 0, stdout: '', stderr: '' })
    const boom = sb.run('boom', pre('auto'))
    assert.equal(boom.code, 0)
    assert.equal(boom.stdout, '')
    assert.match(boom.stderr, /exited 2/)
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh pressure: tokens-left thresholds; a step crossing both runs only the smaller one', () => {
  const hooks = [
    { id: 'hi', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 50000 },
    { id: 'lo', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 33000 },
  ]
  const sb = pressureSandbox({ hooks, scripts: { hi: PRESSURE_SCRIPT, lo: PRESSURE_SCRIPT } })
  try {
    const env = { MULTI_HARNESS_CONTEXT_LIMIT: '100000' }
    const at = (used) => writeTranscript(sb.root, `u${used}.jsonl`, 'claude-haiku-4-5', used)
    const step = (used, sid) => ['hi', 'lo'].map((id) => sb.run(id, ptu(at(used), { session_id: sid }), env).stdout)

    // Gradual: 50001 left fires nothing, 50000 left fires hi, 33000 left fires lo.
    assert.deepEqual(step(49999, 'g'), ['', ''])
    const [hi] = step(50000, 'g')
    assert.equal(context({ stdout: hi }).canonical.remainingTokens, 50000)
    assert.deepEqual(step(60000, 'g'), ['', ''])
    const [, lo] = step(67000, 'g')
    assert.deepEqual(context({ stdout: lo }).canonical, {
      event: 'context-pressure-hint', cwd: '/proj', sessionId: 'g', usedTokens: 67000, limitTokens: 100000, remainingTokens: 33000,
    })
    assert.equal(sb.runs(), 2)

    // One step crossing both: only lo runs; hi is consumed for the cycle.
    const [skipped, final] = step(70000, 'j')
    assert.equal(skipped, '')
    assert.equal(context({ stdout: final }).canonical.remainingTokens, 30000)
    assert.ok(existsSync(join(sb.sessionDir('j'), 'fired-hi.d')))
    assert.deepEqual(step(70000, 'j'), ['', ''])
    assert.equal(sb.runs(), 3)
  } finally {
    sb.cleanup()
  }
})

test('wrap-claude.sh startup-context: sessionId and source compact only after compaction', () => {
  const hooks = [{ id: 'ctx', intent: 'startup-context', matcher: null, if: null }]
  const sb = pressureSandbox({ hooks, scripts: { ctx: '#!/bin/sh\ncat\n' } })
  try {
    const start = (source) => {
      const out = JSON.parse(sb.run('ctx', { session_id: 'sess-1', cwd: '/proj', hook_event_name: 'SessionStart', source }).stdout)
      return JSON.parse(out.hookSpecificOutput.additionalContext)
    }
    for (const source of ['startup', 'resume', 'clear']) {
      assert.deepEqual(start(source), { event: 'startup-context', cwd: '/proj', sessionId: 'sess-1', source: 'startup' }, source)
    }
    assert.deepEqual(start('compact'), { event: 'startup-context', cwd: '/proj', sessionId: 'sess-1', source: 'compact' })
    // Plugins without startup-context keep the old canonical form byte for byte.
    assert.ok(!emitWrapClaudeSh('p', []).includes('sessionId'))
  } finally {
    sb.cleanup()
  }
})

// --------------------------- plugin.ts: context pressure ---------------------------

const OC_MODEL = { providerID: 'fx', id: 'small' }
const ocAssistant = (id, input, { read = 0, write = 0, output = 0, reasoning = 0 } = {}) =>
  ({ type: 'assistant', id, tokens: { input, output, reasoning, cache: { read, write } } })
const ocCompaction = (id, status, reason = 'auto') => ({ type: 'compaction', id, status, reason })
const ocUser = (id) => ({ type: 'user', id, text: 'hi' })
const ocRequest = (sessionID = 's', model = OC_MODEL) => ({ sessionID, model, system: [] })
const texts = (event) => event.system.map((p) => p.text)

// Isolate OpenCode config discovery and the limit override for one test.
function ocEnv(t, vars = {}) {
  const home = mkdtempSync(join(tmpdir(), 'mh-oc-cfg-'))
  t.after(() => rmSync(home, { recursive: true, force: true }))
  const all = {
    OPENCODE_CONFIG_DIR: join(home, 'global'),
    OPENCODE_CONFIG: undefined,
    OPENCODE_CONFIG_CONTENT: undefined,
    OPENCODE_DISABLE_PROJECT_CONFIG: undefined,
    OPENCODE_CONFIG_PROJECT_DISABLE: undefined,
    MULTI_HARNESS_CONTEXT_LIMIT: undefined,
    ...vars,
  }
  const saved = Object.fromEntries(Object.keys(all).map((k) => [k, process.env[k]]))
  for (const [k, v] of Object.entries(all)) {
    if (v === undefined) delete process.env[k]
    else process.env[k] = v
  }
  t.after(() => {
    for (const [k, v] of Object.entries(saved)) {
      if (v === undefined) delete process.env[k]
      else process.env[k] = v
    }
  })
  return home
}

function captureErrors(t) {
  const lines = []
  const original = console.error
  console.error = (...args) => { lines.push(args.map(String).join(' ')) }
  t.after(() => { console.error = original })
  return lines
}

function writeJson(path, text) {
  mkdirSync(dirname(path), { recursive: true })
  writeFileSync(path, text)
}

// Script that counts its runs in <bin>/<name>.runs and prints a tag plus stdin.
const countingScript = (name, tag) =>
  `#!/bin/sh\nd=$(dirname "$0")\necho x >> "$d/${name}.runs"\nn=$(wc -l < "$d/${name}.runs" | tr -d ' ')\nprintf '${tag} %s ' "$n"; cat\n`
const runs = (plugin, name) => {
  const f = join(plugin.dir, 'p/hooks/bin', `${name}.runs`)
  return existsSync(f) ? readFileSync(f, 'utf8').split('\n').filter(Boolean).length : 0
}

const PRESSURE_PLUGIN = [
  { id: 'ctx', intent: 'startup-context', matcher: null, if: null },
  { id: 'pr', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 12000 },
]

async function pressurePlugin(t, hooks = PRESSURE_PLUGIN, bodies = {}, directory = '/proj') {
  const plugin = await loadPluginTs(t, hooks, {
    ctx: countingScript('ctx', 'CTX'),
    pr: countingScript('pr', 'PRESSURE'),
    ...bodies,
  }, directory)
  plugin.models.push({ providerID: 'fx', id: 'small', limit: { context: 40000, output: 4096 } })
  return plugin
}

test('plugin.ts pressure: registrations per intent; compaction only with compact-instructions', { skip: !STRIP_TYPES_OK }, async (t) => {
  ocEnv(t)
  const pressure = await loadPluginTs(t, [{ id: 'pr', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 4800 }])
  assert.deepEqual(pressure.registrations, ['session:context', 'event:subscribe'])
  const compact = await loadPluginTs(t, [{ id: 'k', intent: 'compact-instructions', matcher: null, if: null }])
  assert.deepEqual(compact.registrations, ['session:compaction'])
  const startup = await loadPluginTs(t, [{ id: 's', intent: 'startup-context', matcher: null, if: null }])
  assert.ok(!startup.registrations.includes('session:compaction'))
})

test('plugin.ts pressure: once per cycle, re-pushed every request, reset and startup re-run on new completed compaction only', { skip: !STRIP_TYPES_OK }, async (t) => {
  ocEnv(t)
  const plugin = await pressurePlugin(t)
  const context = plugin.handlers.context
  const history = [ocUser('u1'), ocAssistant('a1', 7000, { read: 3000, output: 50 })]
  plugin.histories.set('s', history)

  let req = ocRequest()
  await context(req)
  assert.equal(plugin.calls.context, 1, 'one history read shared by startup and pressure')
  assert.deepEqual(texts(req), ['CTX 1 {"event":"startup-context","cwd":"/proj","sessionId":"s","source":"startup"}'], '24000 - 10050 = 13950 left: above remaining')
  assert.equal(runs(plugin, 'pr'), 0)

  history.push(ocAssistant('a2', 10000, { read: 2000, write: 1000, output: 40, reasoning: 10 }))
  req = ocRequest()
  await context(req)
  const fired = 'PRESSURE 1 {"event":"context-pressure-hint","cwd":"/proj","sessionId":"s","usedTokens":13050,"limitTokens":24000,"remainingTokens":10950}'
  assert.deepEqual(texts(req), ['CTX 1 {"event":"startup-context","cwd":"/proj","sessionId":"s","source":"startup"}', fired], 'startup first, then pressure')

  history.push(ocAssistant('a3', 20000))
  for (let i = 0; i < 2; i++) {
    req = ocRequest()
    await context(req)
    assert.deepEqual(texts(req).slice(1), [fired], 're-pushed every request of the cycle')
  }
  assert.equal(runs(plugin, 'pr'), 1, 'script runs once per cycle')

  history.push(ocCompaction('c1', 'failed'))
  req = ocRequest()
  await context(req)
  assert.deepEqual(texts(req), ['CTX 1 {"event":"startup-context","cwd":"/proj","sessionId":"s","source":"startup"}', fired], 'failed compaction does not reset')

  history.push(ocCompaction('c2', 'running'))
  req = ocRequest()
  await context(req)
  assert.equal(runs(plugin, 'ctx'), 1, 'running compaction does not reset')

  history[history.length - 1] = ocCompaction('c2', 'completed')
  req = ocRequest()
  await context(req)
  assert.deepEqual(texts(req), ['CTX 2 {"event":"startup-context","cwd":"/proj","sessionId":"s","source":"compact"}'], 'new cycle: texts dropped, startup re-run, no usage yet')

  history.push(ocAssistant('a4', 5000))
  req = ocRequest()
  await context(req)
  assert.equal(runs(plugin, 'pr'), 1, 'usage after compaction only: 19000 left, above remaining')
  assert.equal(runs(plugin, 'ctx'), 2, 'startup cached within the cycle')

  history.push(ocAssistant('a5', 14000, { output: 100 }))
  req = ocRequest()
  await context(req)
  assert.deepEqual(texts(req), [
    'CTX 2 {"event":"startup-context","cwd":"/proj","sessionId":"s","source":"compact"}',
    'PRESSURE 2 {"event":"context-pressure-hint","cwd":"/proj","sessionId":"s","usedTokens":14100,"limitTokens":24000,"remainingTokens":9900}',
  ], 'fires again in the new cycle')
})

test('plugin.ts pressure: subagent sessions isolated; state pruned on session.deleted', { skip: !STRIP_TYPES_OK }, async (t) => {
  ocEnv(t)
  const plugin = await pressurePlugin(t, [PRESSURE_PLUGIN[1]])
  const context = plugin.handlers.context
  plugin.histories.set('parent', [ocAssistant('a1', 20000)])
  plugin.histories.set('child', [ocAssistant('b1', 1000)])

  let parent = ocRequest('parent')
  await context(parent)
  assert.equal(texts(parent).length, 1)
  const child = ocRequest('child')
  await context(child)
  assert.deepEqual(texts(child), [], 'child below threshold, parent text never leaks')

  plugin.histories.get('child').push(ocAssistant('b2', 15000))
  const child2 = ocRequest('child')
  await context(child2)
  assert.match(texts(child2)[0], /^PRESSURE 2 .*"sessionId":"child".*"remainingTokens":9000\}$/, 'child fires on its own state')

  await plugin.emit({ type: 'session.deleted', data: { sessionID: 'parent' } })
  parent = ocRequest('parent')
  await context(parent)
  assert.match(texts(parent)[0], /^PRESSURE 3 /, 'pruned parent fires again')
  const child3 = ocRequest('child')
  await context(child3)
  assert.equal(texts(child3).length, 1)
  assert.equal(runs(plugin, 'pr'), 3)
})

test('plugin.ts pressure: undeterminable usage/limit and script failure fail open with one diagnostic per session', { skip: !STRIP_TYPES_OK }, async (t) => {
  ocEnv(t, { MULTI_HARNESS_CONTEXT_LIMIT: '12x' })
  const errors = captureErrors(t)
  const plugin = await pressurePlugin(t, [PRESSURE_PLUGIN[1]], { pr: '#!/bin/sh\nexit 3\n' })
  const context = plugin.handlers.context
  plugin.histories.set('s', new Error('boom'))
  for (let i = 0; i < 2; i++) await context(ocRequest())
  assert.equal(errors.filter((l) => l.includes('context usage unavailable')).length, 1)

  plugin.histories.set('s', [ocAssistant('a1', 20000)])
  for (let i = 0; i < 2; i++) await context(ocRequest('s', { providerID: 'fx', id: 'missing' }))
  assert.equal(errors.filter((l) => l.includes('context limit unavailable')).length, 1)
  assert.equal(errors.filter((l) => l === 'p: MULTI_HARNESS_CONTEXT_LIMIT ignored (not a positive integer)').length, 1)

  const req = ocRequest()
  await context(req)
  assert.deepEqual(texts(req), [], 'failing script pushes nothing')
  plugin.histories.get('s').push(ocAssistant('a2', 22000))
  await context(ocRequest())
  assert.ok(!existsSync(join(plugin.dir, 'p/hooks/bin/pr.runs')))

  // Script failure consumed the cycle: swap in a working script, no re-run.
  writeFileSync(join(plugin.dir, 'p/hooks/bin/pr.sh'), countingScript('pr', 'PRESSURE'))
  const after = ocRequest()
  await context(after)
  assert.deepEqual(texts(after), [])
  assert.equal(runs(plugin, 'pr'), 0)
})

test('plugin.ts pressure: a request crossing both thresholds runs only the smaller one', { skip: !STRIP_TYPES_OK }, async (t) => {
  ocEnv(t)
  const hooks = [
    { id: 'hi', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 12000 },
    { id: 'lo', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 8000 },
  ]
  const plugin = await pressurePlugin(t, hooks, { hi: countingScript('hi', 'HI'), lo: countingScript('lo', 'LO') })
  const context = plugin.handlers.context
  // Gradual: hi at 12000 left, then lo at 8000 left.
  plugin.histories.set('g', [ocAssistant('a1', 12000)])
  let req = ocRequest('g')
  await context(req)
  assert.deepEqual(texts(req).map((x) => x.split(' ')[0]), ['HI'])
  plugin.histories.get('g').push(ocAssistant('a2', 16000))
  req = ocRequest('g')
  await context(req)
  assert.deepEqual(texts(req).map((x) => x.split(' ')[0]), ['HI', 'LO'])
  // Both crossed at once: only lo runs, hi stays consumed.
  plugin.histories.set('j', [ocAssistant('b1', 20000)])
  for (let i = 0; i < 2; i++) {
    req = ocRequest('j')
    await context(req)
    assert.deepEqual(texts(req).map((x) => x.split(' ')[0]), ['LO'])
  }
  assert.match(texts(req)[0], /"sessionId":"j","usedTokens":20000,"limitTokens":24000,"remainingTokens":4000\}$/)
  assert.equal(runs(plugin, 'hi'), 1)
  assert.equal(runs(plugin, 'lo'), 2)
})

// limitTokens seen by an always-crossed pressure script for a 40000-token window.
async function ocLimit(t, { env = {}, files = {}, directory, model } = {}) {
  const home = ocEnv(t, env)
  for (const [rel, text] of Object.entries(files)) writeJson(join(home, rel), text)
  const plugin = await loadPluginTs(t, [{ id: 'pr', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 999999999 }], {
    pr: '#!/bin/sh\ncat\n',
  }, directory ? join(home, directory) : '/proj')
  plugin.models.push(model ?? { providerID: 'fx', id: 'small', limit: { context: 40000, output: 4096 } })
  plugin.histories.set('s', [ocAssistant('a1', 1000)])
  const req = ocRequest()
  await plugin.handlers.context(req)
  return req.system.length ? JSON.parse(req.system[0].text).limitTokens : null
}

test('plugin.ts pressure: limit from env override, model window, and default ceiling', { skip: !STRIP_TYPES_OK }, async (t) => {
  assert.equal(await ocLimit(t), 24000, '40000 - max(6000, 16000)')
  assert.equal(await ocLimit(t, { env: { MULTI_HARNESS_CONTEXT_LIMIT: '5000' }, files: { 'global/opencode.json': '{"compaction":{"buffer":1000}}' } }), 5000, 'env wins over buffer')
  assert.equal(await ocLimit(t, { model: { providerID: 'fx', id: 'small', limit: { context: 200000, input: 100000 } } }), 84000, 'limit.input preferred: 100000 - max(15000, 16000)')
  assert.equal(await ocLimit(t, { model: { providerID: 'fx', id: 'small', limit: { context: 20000 } } }), 17000, 'below 32000: 15% reserve only')
  assert.equal(await ocLimit(t, { model: { providerID: 'other', id: 'small', limit: { context: 20000 } } }), null, 'model matched on providerID and id')
})

test('plugin.ts pressure: compaction.buffer layering, reserved, JSONC, disable flag', { skip: !STRIP_TYPES_OK }, async (t) => {
  const project = { directory: 'repo/sub' }
  assert.equal(await ocLimit(t, { files: { 'global/opencode.json': '{"compaction":{"buffer":10000}}' } }), 30000, 'global opencode.json')
  assert.equal(await ocLimit(t, { files: {
    'global/opencode.json': '{"compaction":{"buffer":10000}}',
    'global/opencode.jsonc': '{"compaction":{"reserved":11000}}',
  } }), 29000, 'jsonc after json; reserved maps to buffer')
  assert.equal(await ocLimit(t, { files: { 'global/opencode.json': '{"compaction":{"buffer":9000,"reserved":3000}}' } }), 31000, 'buffer wins over reserved in one document')
  assert.equal(await ocLimit(t, {
    env: { OPENCODE_CONFIG: 'PLACEHOLDER' },
    files: { 'global/opencode.json': '{"compaction":{"buffer":10000}}' },
  }), 30000, 'missing OPENCODE_CONFIG file is skipped')

  // OPENCODE_CONFIG beats global; project files beat OPENCODE_CONFIG; nearer
  // ancestor beats farther; .opencode beats plain project files; content beats .opencode.
  const layered = {
    'global/opencode.json': '{"compaction":{"buffer":10000}}',
    'explicit.json': '{"compaction":{"buffer":12000}}',
    'repo/opencode.json': '{"compaction":{"buffer":5000}}',
    'repo/sub/opencode.jsonc': '{\n  // comment, "buffer": 1\n  "compaction": { /* inline */ "buffer": 8000, },\n  "url": "http://x//y,}",\n}\n',
    'repo/.opencode/opencode.json': '{"compaction":{"buffer":25000}}',
  }
  const withExplicit = async (extra = {}, files = layered) => {
    const home = mkdtempSync(join(tmpdir(), 'mh-oc-explicit-'))
    t.after(() => rmSync(home, { recursive: true, force: true }))
    writeJson(join(home, 'explicit.json'), layered['explicit.json'])
    return ocLimit(t, { ...project, files, env: { OPENCODE_CONFIG: join(home, 'explicit.json'), ...extra } })
  }
  const noProject = { 'global/opencode.json': layered['global/opencode.json'] }
  assert.equal(await withExplicit({}, noProject), 28000, 'OPENCODE_CONFIG over global')
  assert.equal(await ocLimit(t, { ...project, files: Object.fromEntries(Object.entries(layered).filter(([k]) => !k.includes('.opencode'))) }), 32000, 'nearer ancestor (JSONC) over farther')
  assert.equal(await withExplicit(), 15000, '.opencode dir over project files')
  assert.equal(await withExplicit({ OPENCODE_CONFIG_CONTENT: '{"compaction":{"buffer":30000}}' }), 10000, 'OPENCODE_CONFIG_CONTENT over .opencode')
  assert.equal(await withExplicit({ OPENCODE_DISABLE_PROJECT_CONFIG: 'true' }), 28000, 'OPENCODE_DISABLE_PROJECT_CONFIG skips project layers')
  assert.equal(await withExplicit({ OPENCODE_CONFIG_PROJECT_DISABLE: '1' }), 28000, 'OPENCODE_CONFIG_PROJECT_DISABLE skips project layers')
  assert.equal(await withExplicit({ OPENCODE_DISABLE_PROJECT_CONFIG: 'no' }), 15000, 'non-truthy flag keeps project layers')
})

test('plugin.ts pressure: buffer >= window, non-number, and unparsable documents fall back with diagnostics', { skip: !STRIP_TYPES_OK }, async (t) => {
  assert.equal(await ocLimit(t, { files: { 'global/opencode.json': '{"compaction":{"buffer":40000}}' } }), 24000, 'buffer >= window: default ceiling')
  const errors = captureErrors(t)
  assert.equal(await ocLimit(t, { files: {
    'global/opencode.json': '{"compaction":{"buffer":10000}}',
    'global/opencode.jsonc': '{"compaction":{"buffer":"{env:B}"}}',
  } }), 30000, 'string buffer ignored')
  assert.equal(errors.filter((l) => l.includes('is not a number')).length, 1)
  assert.equal(await ocLimit(t, { files: {
    'global/opencode.json': '{"compaction":{"buffer":10000}}',
    'global/opencode.jsonc': '{"compaction": {',
  } }), 30000, 'unparsable document skipped')
  assert.equal(errors.filter((l) => l.includes('cannot parse') && l.includes('opencode.jsonc')).length, 1)
})

test('plugin.ts compact-instructions: trigger from running compaction, stdout to system, result untouched', { skip: !STRIP_TYPES_OK }, async (t) => {
  ocEnv(t)
  const plugin = await loadPluginTs(t, [
    { id: 'k1', intent: 'compact-instructions', matcher: null, if: null },
    { id: 'k2', intent: 'compact-instructions', matcher: null, if: null },
  ], { k1: '#!/bin/sh\nprintf "KEEP "; cat\n', k2: '#!/bin/sh\nexit 0\n' })
  const compaction = plugin.handlers.compaction
  const cases = [
    [[ocCompaction('c0', 'completed', 'manual'), ocCompaction('c1', 'running', 'auto')], 'auto'],
    [[ocCompaction('c1', 'running', 'manual')], 'manual'],
    [[ocCompaction('c1', 'running', 'overflow')], 'unknown'],
    [[ocCompaction('c1', 'completed', 'auto')], 'unknown'],
    [new Error('boom'), 'unknown'],
  ]
  for (const [history, trigger] of cases) {
    plugin.histories.set('s', history)
    const event = { sessionID: 's', model: OC_MODEL, system: ['base'], messages: [] }
    await compaction(event)
    assert.deepEqual(event.system, ['base', { type: 'text', text: `KEEP {"event":"compact-instructions","cwd":"/proj","trigger":"${trigger}"}` }], trigger)
    assert.ok(!('result' in event), 'never sets event.result')
  }
})

test('plugin.ts pressure: concurrent requests on one session run the script once and all get its text', { skip: !STRIP_TYPES_OK }, async (t) => {
  ocEnv(t)
  const plugin = await pressurePlugin(t, [PRESSURE_PLUGIN[1]])
  plugin.histories.set('s', [ocAssistant('a1', 20000)])
  const reqs = [ocRequest(), ocRequest(), ocRequest()]
  await Promise.all(reqs.map((r) => plugin.handlers.context(r)))
  assert.equal(runs(plugin, 'pr'), 1)
  for (const r of reqs) assert.match(texts(r).join(''), /^PRESSURE 1 /, 'waits for the in-flight run')
  const later = ocRequest()
  await plugin.handlers.context(later)
  assert.equal(texts(later).length, 1)
})

test('plugin.ts pressure: a hung script bounds requests at 30 s, later requests skip the wait; fired state kept, late text pushed later', { skip: !STRIP_TYPES_OK }, async (t) => {
  ocEnv(t)
  // Blocks until <bin>/release exists (or <bin> is removed), then prints its tag.
  const hung = '#!/bin/sh\nd=$(dirname "$0")\necho x >> "$d/pr.runs"\nwhile [ -d "$d" ] && [ ! -e "$d/release" ]; do sleep 0.05; done\nprintf "PRESSURE LATE"\n'
  const plugin = await pressurePlugin(t, [PRESSURE_PLUGIN[1]], { pr: hung })
  const bin = join(plugin.dir, 'p/hooks/bin')
  plugin.histories.set('s', [ocAssistant('a1', 20000)])
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const reqs = [ocRequest(), ocRequest(), ocRequest()]
  let settled = 0
  const all = reqs.map((r) => plugin.handlers.context(r).then(() => { settled++ }))
  const spin = () => new Promise((resolve) => setImmediate(resolve))
  for (let i = 0; i < 2000 && runs(plugin, 'pr') === 0; i++) await spin()
  assert.equal(runs(plugin, 'pr'), 1)
  // Real time for every request to reach its bounded wait (config reads are async I/O).
  const until = Date.now() + 300
  while (Date.now() < until) await spin()
  assert.equal(settled, 0, 'requests wait while under the bound')
  t.mock.timers.tick(29999)
  for (let i = 0; i < 50; i++) await spin()
  assert.equal(settled, 0)
  t.mock.timers.tick(1)
  await Promise.all(all)
  for (const r of reqs) assert.deepEqual(texts(r), [], 'nothing pushed for the timed-out hook')
  // The timed-out run left pending: a later request settles with no timer tick.
  const next = ocRequest()
  let nextSettled = false
  const nextDone = plugin.handlers.context(next).then(() => { nextSettled = true })
  const until2 = Date.now() + 300
  while (Date.now() < until2 && !nextSettled) await spin()
  assert.ok(nextSettled, 'second request does not wait on the hung run')
  await nextDone
  assert.deepEqual(texts(next), [], 'hook stays fired; no second run')
  assert.equal(runs(plugin, 'pr'), 1)
  writeFileSync(join(bin, 'release'), '')
  t.mock.timers.reset()
  const late = ocRequest()
  for (let i = 0; i < 2000 && texts(late).length === 0; i++) {
    late.system.length = 0
    await plugin.handlers.context(late)
    if (texts(late).length === 0) await new Promise((resolve) => setTimeout(resolve, 10))
  }
  assert.deepEqual(texts(late), ['PRESSURE LATE'])
  assert.equal(runs(plugin, 'pr'), 1)
})

test('plugin.ts pressure: unreadable history still pushes the cycle texts', { skip: !STRIP_TYPES_OK }, async (t) => {
  ocEnv(t)
  const errors = captureErrors(t)
  const plugin = await pressurePlugin(t, [PRESSURE_PLUGIN[1]])
  plugin.histories.set('s', [ocAssistant('a1', 20000)])
  await plugin.handlers.context(ocRequest())
  plugin.histories.set('s', new Error('boom'))
  for (let i = 0; i < 2; i++) {
    const req = ocRequest()
    await plugin.handlers.context(req)
    assert.match(texts(req).join(''), /^PRESSURE 1 /)
  }
  assert.equal(errors.filter((l) => l.includes('context usage unavailable')).length, 1)
  assert.equal(runs(plugin, 'pr'), 1)
})

test('plugin.ts pressure: model window memoized per providerID:id', { skip: !STRIP_TYPES_OK }, async (t) => {
  ocEnv(t)
  const plugin = await pressurePlugin(t, [{ ...PRESSURE_PLUGIN[1], remaining: 1 }])
  plugin.models.push({ providerID: 'fx', id: 'big', limit: { context: 400000 } })
  plugin.histories.set('s', [ocAssistant('a1', 1000)])
  for (let i = 0; i < 3; i++) await plugin.handlers.context(ocRequest())
  assert.equal(plugin.calls.modelList, 1)
  await plugin.handlers.context(ocRequest('s', { providerID: 'fx', id: 'big' }))
  await plugin.handlers.context(ocRequest('s', { providerID: 'fx', id: 'big' }))
  assert.equal(plugin.calls.modelList, 2)
})

test('plugin.ts pressure: a throwing compaction.buffer read falls back to the default reserve once', { skip: !STRIP_TYPES_OK }, async (t) => {
  ocEnv(t)
  const errors = captureErrors(t)
  // A non-string directory makes path.resolve throw inside the buffer read.
  const plugin = await pressurePlugin(t, [{ ...PRESSURE_PLUGIN[1], remaining: 999999999 }], { pr: '#!/bin/sh\ncat\n' }, 7)
  plugin.histories.set('s', [ocAssistant('a1', 1000)])
  for (let i = 0; i < 2; i++) {
    const req = ocRequest('s')
    await plugin.handlers.context(req)
    assert.equal(JSON.parse(req.system[0].text).limitTokens, 24000)
  }
  assert.equal(errors.filter((l) => l.includes('cannot resolve compaction.buffer')).length, 1)
})
