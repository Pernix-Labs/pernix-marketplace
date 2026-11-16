import { test } from 'node:test'
import assert from 'node:assert/strict'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'

import { emitOpenCodePluginTs } from '../../scripts/lib/hooks.mjs'

const STRIP_TYPES_OK = (() => {
  const [major, minor] = process.versions.node.split('.').map(Number)
  return major > 22 || (major === 22 && minor >= 6)
})()

// Fake OpenCode V2 ctx: ctx.tool.transform hands an editor stub to the plugin,
// ctx.session.synthetic receives notifications, ctx.permission.assert records
// permission checks through the per-test `assert` stub.
async function monitorFixture(t, synthetic, options = {}) {
  const root = mkdtempSync(join(tmpdir(), 'mh-monitor-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  const dir = join(root, 'plugin', 'opencode')
  mkdirSync(dir, { recursive: true })
  const file = join(dir, 'plugin.ts')
  writeFileSync(file, emitOpenCodePluginTs('monitor-fixture', [], ['monitor']))
  const mod = await import(pathToFileURL(file))
  const tools = []
  const permissions = []
  let assertImpl = options.assert ?? (async () => {})
  const ctx = {
    location: { directory: options.directory ?? root, project: { directory: options.project ?? root } },
    tool: {
      hook: async () => { throw new Error('monitor-only plugin must not register tool hooks') },
      transform: async (fn) => fn({ add: (definition) => tools.push(definition) }),
    },
    session: { hook: async () => {}, synthetic },
    shell: { hook: async () => {} },
    permission: { assert: async (request) => { permissions.push(request); return assertImpl(request) } },
    event: { subscribe: () => { throw new Error('monitor-only plugin must not subscribe') } },
  }
  const cleanup = await mod.default.setup(ctx)
  t.after(() => cleanup())
  assert.equal(tools.length, 1)
  return { root, cleanup, permissions, definition: tools[0], monitor: tools[0] }
}

const context = (sessionID, extra = {}) => ({ sessionID, agent: 'build', messageID: 'msg', id: 'call', ...extra })

async function waitFor(predicate, timeout = 2_000) {
  const deadline = Date.now() + timeout
  while (!predicate()) {
    if (Date.now() >= deadline) throw new Error('timed out waiting for monitor continuation')
    await new Promise((resolve) => setTimeout(resolve, 20))
  }
}

test('monitor registers as a direct V2 tool with the public JSON Schema', { skip: !STRIP_TYPES_OK }, async (t) => {
  const { definition } = await monitorFixture(t, async () => ({}))
  assert.equal(definition.name, 'monitor')
  assert.match(definition.description, /background/)
  assert.deepEqual(definition.options, { codemode: false })
  assert.equal(typeof definition.execute, 'function')
  assert.deepEqual(definition.input, {
    type: 'object',
    properties: {
      command: { type: 'string', minLength: 1 },
      description: { type: 'string', minLength: 1 },
      workdir: { type: 'string', minLength: 1 },
      timeout_ms: { type: 'number', minimum: 1000, maximum: 3600000, default: 300000 },
    },
    required: ['command', 'description'],
    additionalProperties: false,
  })
})

test('monitor rejects blank, malformed, and aborted calls before permission or spawn', { skip: !STRIP_TYPES_OK }, async (t) => {
  const { root, monitor, permissions } = await monitorFixture(t, async () => ({}))
  const marker = join(root, 'must-not-exist')
  await assert.rejects(monitor.execute({ command: '   ', description: 'd' }, context('s')), /command must be a non-empty string/)
  await assert.rejects(monitor.execute({ command: 'true', description: ' ' }, context('s')), /description must be a non-empty string/)
  await assert.rejects(monitor.execute({ command: 'true', description: 'd', timeout_ms: 10 }, context('s')), /timeout_ms/)
  await assert.rejects(monitor.execute({ command: 'true', description: 'd', workdir: join(root, 'missing') }, context('s')), /workdir is missing or inaccessible/)
  const controller = new AbortController()
  controller.abort()
  await assert.rejects(monitor.execute({ command: `touch '${marker}'`, description: 'd' }, context('s', { signal: controller.signal })), /aborted before start/)
  assert.deepEqual(permissions, [])
  assert.equal(existsSync(marker), false)
})

test('monitor returns before notifications, batches lines, escapes XML, and reports exact exit state', { skip: !STRIP_TYPES_OK }, async (t) => {
  const notes = []
  const { root, monitor, permissions } = await monitorFixture(t, async (request) => { notes.push(request); return {} })
  const command = `printf '<one>\\n&two\\n'; sleep 0.3; printf 'three'; exit 7`
  const result = await monitor.execute(
    { command: `  ${command}  `, description: `watch <xml> & "quotes"`, timeout_ms: 5_000 },
    context('origin-session'),
  )
  assert.match(result.content, /^Background monitor started: task_id=[A-Za-z0-9_-]{8}$/)
  assert.equal(notes.length, 0, 'tool result must arrive before the first background notification')
  assert.deepEqual(permissions, [{
    sessionID: 'origin-session',
    agent: 'build',
    source: { type: 'tool', messageID: 'msg', id: 'call' },
    action: 'shell',
    resources: ["printf '<one>\\n&two\\n'", 'sleep 0.3', "printf 'three'", 'exit 7'],
    save: [],
    metadata: { command, workdir: root },
  }])

  await waitFor(() => notes.length === 3)
  for (const request of notes) assert.deepEqual(Object.keys(request).sort(), ['sessionID', 'text'])
  assert.ok(notes.every((request) => request.sessionID === 'origin-session'))
  const texts = notes.map((request) => request.text)
  assert.match(texts[0], /^<system-reminder>\n\[SYSTEM NOTIFICATION - NOT USER INPUT\]/)
  assert.match(texts[0], /<event>&lt;one&gt;\n&amp;two<\/event>/)
  assert.match(texts[0], /<summary>Monitor event: "watch &lt;xml&gt; &amp; &quot;quotes&quot;"<\/summary>/)
  assert.match(texts[1], /<event>three<\/event>/)
  assert.match(texts[2], /<event>Process exited with code 7 after 3 stdout events\.<\/event>/)
  const ids = texts.map((text) => text.match(/<task-id>([^<]+)<\/task-id>/)[1])
  assert.equal(new Set(ids).size, 1)
})

test('monitor timeout emits one terminal notification and delivery rejection does not break cleanup', { skip: !STRIP_TYPES_OK }, async (t) => {
  const notes = []
  let rejectFirst = true
  const { root, monitor } = await monitorFixture(t, async (request) => {
    notes.push(request)
    if (rejectFirst) {
      rejectFirst = false
      throw new Error('injected delivery failure')
    }
    return {}
  })
  const result = await monitor.execute(
    { command: `printf '%s' $$ > '${join(root, 'timeout.pid')}'; trap '' TERM; printf 'tick\\n'; while :; do sleep 1; done`, description: 'timeout', timeout_ms: 1_000 },
    context('timeout-session'),
  )
  assert.match(result.content, /task_id=/)
  await waitFor(() => notes.length >= 2, 2_000)
  await new Promise((resolve) => setTimeout(resolve, 100))
  const texts = notes.map((request) => request.text)
  assert.equal(texts.filter((text) => text.includes('Monitor timed out after 1000 ms with 1 stdout events.')).length, 1)
  assert.equal(texts.filter((text) => text.includes('Process exited with code')).length, 0)
  assert.match(texts.at(-1), /Re-run the monitor to re-arm observation\./)
  const pid = Number(readFileSync(join(root, 'timeout.pid'), 'utf8'))
  await waitFor(() => {
    try { process.kill(pid, 0); return false }
    catch { return true }
  }, 2_000)
})

test('monitor asserts external_directory then shell permissions before spawn', { skip: !STRIP_TYPES_OK }, async (t) => {
  const { root, monitor, permissions } = await monitorFixture(t, async () => ({}), {
    assert: async (request) => { if (request.action === 'shell') throw new Error('denied') },
  })
  const external = mkdtempSync(join(tmpdir(), 'mh-monitor-external-'))
  t.after(() => rmSync(external, { recursive: true, force: true }))
  const marker = join(root, 'must-not-exist')
  const target = join(external, 'target')
  const command = `printf '%s' "$(rm '${target}')"; touch '${marker}'`

  await assert.rejects(monitor.execute({ command, description: 'denied' }, context('permission-session')), /denied/)

  assert.equal(existsSync(marker), false)
  assert.deepEqual(permissions.map((request) => request.action), ['external_directory', 'shell'])
  assert.deepEqual(permissions[0].resources, [`${external}/*`])
  assert.deepEqual(permissions[0].save, permissions[0].resources)
  assert.deepEqual(permissions[0].metadata.directories, [external])
  assert.deepEqual(permissions[0].source, { type: 'tool', messageID: 'msg', id: 'call' })
  assert.equal(permissions[0].sessionID, 'permission-session')
  assert.equal(permissions[0].agent, 'build')
  assert.ok(permissions[1].resources.includes(`rm '${target}'`))
  assert.ok(permissions[1].resources.includes(`touch '${marker}'`))
  assert.deepEqual(permissions[1].save, [])
})

test('monitor uses the project directory boundary and falls back to the location directory for root projects', { skip: !STRIP_TYPES_OK }, async (t) => {
  const notes = []
  const fixtureRoot = mkdtempSync(join(tmpdir(), 'mh-monitor-worktree-'))
  t.after(() => rmSync(fixtureRoot, { recursive: true, force: true }))
  const subdir = join(fixtureRoot, 'subdir')
  mkdirSync(subdir)
  writeFileSync(join(fixtureRoot, 'inside.txt'), 'inside\n')
  const { monitor, permissions } = await monitorFixture(t, async (request) => { notes.push(request); return {} }, {
    directory: subdir,
    project: fixtureRoot,
  })
  await monitor.execute({ command: `cat ../inside.txt`, description: 'inside project', timeout_ms: 5_000 }, context('worktree-session'))
  await waitFor(() => notes.some((request) => request.text.includes('Process exited with code')), 2_000)
  assert.deepEqual(permissions.map((request) => request.action), ['shell'])

  const external = mkdtempSync(join(tmpdir(), 'mh-monitor-nongit-'))
  t.after(() => rmSync(external, { recursive: true, force: true }))
  const nongit = await monitorFixture(t, async () => ({}), { project: '/', assert: async () => { throw new Error('denied') } })
  await assert.rejects(nongit.monitor.execute(
    { command: `cat '${join(external, 'outside.txt')}'`, description: 'outside non-git' },
    context('nongit-session'),
  ), /denied/)
  assert.equal(nongit.permissions[0].action, 'external_directory')
})

test('plugin cleanup fences monitor calls waiting for permission', { skip: !STRIP_TYPES_OK }, async (t) => {
  let approve
  let asked = false
  const { root, cleanup, monitor } = await monitorFixture(t, async () => ({}), {
    assert: async () => {
      asked = true
      await new Promise((resolve) => { approve = resolve })
    },
  })
  const marker = join(root, 'must-not-start')
  const execution = monitor.execute({ command: `touch '${marker}'`, description: 'pending permission' }, context('dispose-permission-session'))
  await waitFor(() => asked, 1_000)
  await cleanup()
  approve()
  await assert.rejects(execution, /disposed during permission approval/)
  assert.equal(existsSync(marker), false)
})

test('monitor stops a command whose call aborts while it is starting', { skip: !STRIP_TYPES_OK }, async (t) => {
  const notes = []
  const { root, monitor } = await monitorFixture(t, async (request) => { notes.push(request); return {} })
  const marker = join(root, 'must-not-finish')
  // Reads: before start, after shell permission, after start. Abort lands on the third.
  let reads = 0
  const signal = { get aborted() { reads += 1; return reads > 2 } }
  await assert.rejects(
    monitor.execute({ command: `sleep 0.3; touch '${marker}'`, description: 'abort during start' }, context('abort-start-session', { signal })),
    /aborted after start/,
  )
  await new Promise((resolve) => setTimeout(resolve, 700))
  assert.equal(existsSync(marker), false)
  assert.deepEqual(notes, [])
})

test('monitor bounds oversized lines without changing their event count or order', { skip: !STRIP_TYPES_OK }, async (t) => {
  const notes = []
  const { monitor } = await monitorFixture(t, async (request) => { notes.push(request); return {} })
  await monitor.execute(
    { command: `printf 'first\\n'; node -e "process.stdout.write('&'.repeat(30000) + '\\n')"`, description: 'large line', timeout_ms: 5_000 },
    context('large-session'),
  )
  await waitFor(() => notes.some((request) => request.text.includes('Process exited with code')), 5_000)
  const texts = notes.map((request) => request.text)
  const output = texts
    .filter((text) => !text.includes('Process exited with code'))
    .map((text) => text.match(/<event>([\s\S]*?)<\/event>/)?.[1] ?? '')
    .join('')
  assert.equal(output, `first${'&amp;'.repeat(30_000)}`)
  assert.ok(texts.slice(0, -1).every((text) => Buffer.byteLength(text, 'utf8') < 67_000))
  assert.match(texts.at(-1), /after 2 stdout events\./)
})

test('plugin cleanup force-terminates active monitor process groups and cancels queued notifications', { skip: !STRIP_TYPES_OK }, async (t) => {
  const notes = []
  const { root, cleanup, monitor } = await monitorFixture(t, async (request) => {
    notes.push(request)
    return new Promise(() => {})
  })
  const pidFile = join(root, 'dispose.pid')
  await monitor.execute(
    { command: `printf '%s' $$ > '${pidFile}'; trap '' TERM; printf 'one\\n'; sleep 0.3; printf 'two\\n'; while :; do sleep 1; done`, description: 'dispose', timeout_ms: 5_000 },
    context('dispose-session'),
  )
  // The shell creates the pid file empty, then writes it. The 'one' notification
  // comes after that write, so reading the file earlier can return '' and pid 0,
  // and process.kill(0, 0) then always succeeds.
  await waitFor(() => notes.length === 1, 1_000)
  const pid = Number(readFileSync(pidFile, 'utf8'))
  assert.ok(Number.isInteger(pid) && pid > 0, `pid file must hold the shell pid, got ${pid}`)
  await new Promise((resolve) => setTimeout(resolve, 350))
  await cleanup()
  await waitFor(() => {
    try { process.kill(pid, 0); return false }
    catch { return true }
  }, 2_000)
  assert.equal(notes.length, 1, 'queued notifications must not start after cleanup')
})
