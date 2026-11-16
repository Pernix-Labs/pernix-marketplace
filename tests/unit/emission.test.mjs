import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

import {
  emitAgent,
  emitClaudePluginJson,
  emitCommandClaudeSkill,
  emitCommandOpenCode,
  emitSkill,
} from '../../scripts/lib/emit.mjs'
import { loadMarkdownSource, ValidationError } from '../../scripts/lib/frontmatter.mjs'
import {
  emitClaudeHooksJson,
  emitOpenCodePluginTs,
  emitWrapClaudeSh,
} from '../../scripts/lib/hooks.mjs'

const SKILL = {
  kind: 'skill',
  name: 'my-skill',
  description: 'd',
  body: '\n# Body\n',
  raw: new Map([
    ['name', 'my-skill'],
    ['description', 'd'],
    ['disable-model-invocation', 'true'],
    ['user-invocable', 'true'],
    ['allowed-tools', 'Read, Write'],
  ]),
  bools: new Map(),
  claudeModel: null,
  opencodeModel: null,
}

test('skill emission: Claude keeps passthrough keys, OpenCode drops them', () => {
  assert.equal(
    emitSkill(SKILL, 'claude'),
    '---\nname: my-skill\ndescription: d\ndisable-model-invocation: true\n' +
      'user-invocable: true\nallowed-tools: Read, Write\n---\n\n# Body\n',
  )
  assert.equal(emitSkill(SKILL, 'opencode'), '---\nname: my-skill\ndescription: d\n---\n\n# Body\n')
})

test('skill emission: Claude orders context and model last, OpenCode and agy omit both', () => {
  // source key order differs from emitted order on purpose
  const src = loadMarkdownSource(
    'skill',
    's.md',
    '---\nname: my-skill\ndescription: d\nclaude-model: haiku\ncontext: fork\nharnesses: claude opencode agy\n' +
      'allowed-tools: Read\nuser-invocable: true\ndisable-model-invocation: true\n---\n\n# Body\n',
  )
  assert.equal(
    emitSkill(src, 'claude'),
    '---\nname: my-skill\ndescription: d\ndisable-model-invocation: true\nuser-invocable: true\n' +
      'allowed-tools: Read\ncontext: fork\nmodel: haiku\n---\n\n# Body\n',
  )
  for (const harness of ['opencode', 'agy']) {
    assert.equal(emitSkill(src, harness), '---\nname: my-skill\ndescription: d\n---\n\n# Body\n')
  }
})

const COMMAND = {
  kind: 'command',
  name: 'my-cmd',
  description: 'd',
  body: '\nRun **$ARGUMENTS** ($1).\n',
  raw: new Map([
    ['name', 'my-cmd'],
    ['description', 'd'],
    ['argument-hint', '[target]'],
    ['agent', 'build'],
    ['claude-model', 'sonnet'],
    ['opencode-model', 'anthropic/claude-sonnet-4-20250514'],
  ]),
  bools: new Map(),
  claudeModel: 'sonnet',
  opencodeModel: 'anthropic/claude-sonnet-4-20250514',
}

test('command emission: identical bodies, per-harness frontmatter', () => {
  const claude = emitCommandClaudeSkill(COMMAND)
  assert.equal(
    claude,
    '---\nname: my-cmd\ndescription: d\nargument-hint: [target]\nagent: build\nmodel: sonnet\n---\n\nRun **$ARGUMENTS** ($0).\n',
  )
  const openCode = emitCommandOpenCode(COMMAND)
  assert.equal(
    openCode,
    '---\ndescription: d\nagent: build\nmodel: anthropic/claude-sonnet-4-20250514\n---\n\nRun **$ARGUMENTS** ($1).\n',
  )
  assert.ok(claude.includes('$ARGUMENTS') && openCode.includes('$ARGUMENTS'))
  assert.ok(claude.includes('$0') && openCode.includes('$1'))
  const keys = [...openCode.split('---\n')[1].matchAll(/^([\w-]+):/gm)].map((m) => m[1])
  assert.deepEqual(keys, ['description', 'agent', 'model'])
})

function makeAgent(claudeModel, opencodeModel, tools) {
  const raw = new Map([
    ['name', 'my-agent'],
    ['description', 'd'],
    ['tools', tools],
    ['memory', 'project'],
    ['color', 'yellow'],
  ])
  if (claudeModel) raw.set('claude-model', claudeModel)
  if (opencodeModel) raw.set('opencode-model', opencodeModel)
  return {
    kind: 'agent',
    name: 'my-agent',
    description: 'd',
    body: '\n# Agent\n',
    raw,
    bools: new Map(),
    claudeModel: claudeModel ?? null,
    opencodeModel: opencodeModel ?? null,
  }
}

test('agent emission: both models pinned', () => {
  const src = makeAgent('opus', 'anthropic/claude-opus-4-20250514', 'Read Write Edit')
  assert.equal(
    emitAgent(src, 'claude'),
    '---\nname: my-agent\ndescription: d\nmodel: opus\ntools: Read Write Edit\n' +
      'memory: project\ncolor: yellow\n---\n\n# Agent\n',
  )
  assert.equal(
    emitAgent(src, 'opencode'),
    '---\ndescription: d\nmode: all\nmodel: anthropic/claude-opus-4-20250514\n' +
      'permissions: [{"action":"*","resource":"*","effect":"deny"},{"action":"edit","resource":"*","effect":"allow"},{"action":"read","resource":"*","effect":"allow"}]\n' +
      '---\n\n# Agent\n',
  )
})

test('agent emission: no model line when fields absent (session default)', () => {
  const src = makeAgent(null, null, 'Read')
  const claude = emitAgent(src, 'claude')
  const openCode = emitAgent(src, 'opencode')
  assert.ok(!claude.includes('model:'), claude)
  assert.ok(!openCode.includes('model:'), openCode)
  assert.ok(claude.includes('memory: project') && claude.includes('color: yellow'))
  assert.ok(!openCode.includes('memory:') && !openCode.includes('color:'))
})

test('quoted canonical tool strings become de-duplicated, sorted V2 permissions', () => {
  const src = makeAgent(null, null, '"Read, Agent, MultiEdit, Task, Bash, AskUserQuestion"')
  const openCode = emitAgent(src, 'opencode')
  assert.match(
    openCode,
    /\npermissions: \[\{"action":"\*","resource":"\*","effect":"deny"\},\{"action":"edit","resource":"\*","effect":"allow"\},\{"action":"question","resource":"\*","effect":"allow"\},\{"action":"read","resource":"\*","effect":"allow"\},\{"action":"shell","resource":"\*","effect":"allow"\},\{"action":"subagent","resource":"\*","effect":"allow"\}\]\n/,
  )
  assert.doesNotMatch(openCode, /\ntools:/)
})

test('demo-agent fixture emits the design permissions line', () => {
  const file = 'tests/fixtures/src/fixture-plugin/agents/demo-agent.src.md'
  const source = loadMarkdownSource('agent', file, readFileSync(file, 'utf8'))
  assert.match(
    emitAgent(source, 'opencode'),
    /^---\ndescription: A fixture agent with split model pins and tools\.\nmode: all\nmodel: anthropic\/claude-opus-4-20250514\n/,
  )
  assert.ok(
    emitAgent(source, 'opencode').includes(
      '\npermissions: [{"action":"*","resource":"*","effect":"deny"},{"action":"edit","resource":"*","effect":"allow"},{"action":"read","resource":"*","effect":"allow"}]\n---\n',
    ),
  )
})

test('unmapped canonical tool fails the OpenCode agent build', () => {
  const src = { ...makeAgent(null, null, 'Read LS'), file: 'src/p/agents/my-agent.src.md' }
  assert.throws(
    () => emitAgent(src, 'opencode'),
    (err) => err instanceof ValidationError && err.message === 'src/p/agents/my-agent.src.md: unknown OpenCode tool "LS"',
  )
  assert.throws(() => emitAgent({ ...makeAgent(null, null, 'constructor'), file: 'x' }, 'opencode'), ValidationError)
})

test('Task* tools map to todowrite (deduped) and ToolSearch is omitted', () => {
  const src = makeAgent(null, null, 'TaskCreate TaskGet TaskUpdate TaskList TodoWrite ToolSearch Read')
  assert.ok(
    emitAgent(src, 'opencode').includes(
      '\npermissions: [{"action":"*","resource":"*","effect":"deny"},{"action":"read","resource":"*","effect":"allow"},{"action":"todowrite","resource":"*","effect":"allow"}]\n',
    ),
  )
  assert.ok(emitAgent(src, 'claude').includes('\ntools: TaskCreate TaskGet TaskUpdate TaskList TodoWrite ToolSearch Read\n'))
  assert.throws(() => emitAgent({ ...makeAgent(null, null, 'ToolSearch LS'), file: 'x' }, 'opencode'), /unknown OpenCode tool "LS"/)
})

test('emitAgent body parameter replaces the source body', () => {
  const src = makeAgent(null, null, 'Read')
  assert.ok(emitAgent(src, 'opencode', 'Override\n').endsWith('\n---\nOverride\n'))
  assert.ok(emitAgent(src, 'claude', 'Override\n').endsWith('\n---\nOverride\n'))
  assert.ok(emitAgent(src, 'opencode').endsWith('\n---\n\n# Agent\n'))
})

test('agent without canonical tools emits no permissions key', () => {
  const src = makeAgent(null, 'anthropic/claude-opus-4-20250514', 'Read')
  src.raw.delete('tools')
  assert.equal(
    emitAgent(src, 'opencode'),
    '---\ndescription: d\nmode: all\nmodel: anthropic/claude-opus-4-20250514\n---\n\n# Agent\n',
  )
})

test('plugin.json merges metadata with VERSION, sorted keys', () => {
  assert.equal(
    emitClaudePluginJson(
      { name: 'pernix', description: 'A plugin', author: { name: 'Pernix Labs' } },
      '1.0.1',
    ),
    '{\n  "author": {\n    "name": "Pernix Labs"\n  },\n  "description": "A plugin",\n' +
      '  "name": "pernix",\n  "version": "1.0.1"\n}\n',
  )
})

test('hooks.json groups by event and matcher, wraps via sh', () => {
  const hooks = [
    { id: 'block-a', intent: 'pre-tool-guard', matcher: 'Edit|Write', if: null },
    { id: 'block-b', intent: 'pre-tool-guard', matcher: 'Edit|Write', if: null },
    { id: 'block-c', intent: 'pre-tool-guard', matcher: 'Bash', if: null },
    { id: 'hint-a', intent: 'post-tool-hint', matcher: 'Edit', if: null },
    { id: 'ctx-a', intent: 'startup-context', matcher: null, if: null },
  ]
  const json = JSON.parse(emitClaudeHooksJson('p', hooks))
  assert.deepEqual(Object.keys(json.hooks).sort(), ['PostToolUse', 'PreToolUse', 'SessionStart'])
  assert.equal(json.hooks.PreToolUse.length, 2)
  assert.equal(json.hooks.PreToolUse[0].matcher, 'Edit|Write')
  assert.equal(json.hooks.PreToolUse[0].hooks.length, 2)
  assert.equal(
    json.hooks.PreToolUse[0].hooks[0].command,
    'sh "${CLAUDE_PLUGIN_ROOT}/hooks/wrap-claude.sh" block-a',
  )
  assert.equal(json.hooks.SessionStart[0].matcher, undefined)
})

test('wrap-claude.sh embeds the id→intent/if table', () => {
  const sh = emitWrapClaudeSh('p', [
    { id: 'block-a', intent: 'pre-tool-guard', matcher: 'Edit', if: '.file_path | endswith(".ts")' },
  ])
  assert.ok(sh.includes(`block-a) intent="pre-tool-guard"; ifexpr='.file_path | endswith(".ts")' ;;`))
  assert.match(sh, /sh "\$script"/)
})

test('hooks.json wires context-pressure-hint to three matcher-free events and compact-instructions to PreCompact', () => {
  const hooks = [
    { id: 'ctx-a', intent: 'startup-context', matcher: null, if: null },
    { id: 'hint-a', intent: 'post-tool-hint', matcher: null, if: null },
    { id: 'hint-b', intent: 'post-tool-hint', matcher: 'Edit', if: null },
    { id: 'press-a', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 50000 },
    { id: 'press-b', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 33000 },
    { id: 'keep-a', intent: 'compact-instructions', matcher: null, if: null },
  ]
  const json = JSON.parse(emitClaudeHooksJson('p', hooks))
  const cmd = (id) => ({ type: 'command', command: `sh "\${CLAUDE_PLUGIN_ROOT}/hooks/wrap-claude.sh" ${id}` })
  assert.deepEqual(json.hooks, {
    SessionStart: [{ hooks: [cmd('ctx-a'), cmd('press-a'), cmd('press-b')] }],
    PostToolUse: [{ hooks: [cmd('hint-a'), cmd('press-a'), cmd('press-b')] }, { matcher: 'Edit', hooks: [cmd('hint-b')] }],
    UserPromptSubmit: [{ hooks: [cmd('press-a'), cmd('press-b')] }],
    PreCompact: [{ hooks: [cmd('keep-a')] }],
  })
})

test('wrap-claude.sh emits pressure and compact code only for plugins declaring them', () => {
  const base = [{ id: 'ctx-a', intent: 'startup-context', matcher: null, if: null }]
  const plain = emitWrapClaudeSh('p', base)
  for (const marker of ['pressure_hint', 'compact-instructions', 'remaining=', 'multi-harness/claude']) {
    assert.ok(!plain.includes(marker), marker)
  }
  const pressure = emitWrapClaudeSh('p', [
    ...base,
    { id: 'press-a', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 50000 },
    { id: 'press-b', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 33000 },
  ])
  assert.ok(pressure.includes(`press-a) intent="context-pressure-hint"; ifexpr=''; remaining=50000 ;;`))
  assert.match(pressure, /^pressure_remaining='50000 33000'$/m)
  assert.ok(pressure.includes('pressure_hint()'))
  assert.ok(!pressure.includes('event: "compact-instructions"'))
  const compact = emitWrapClaudeSh('p', [...base, { id: 'keep-a', intent: 'compact-instructions', matcher: null, if: null }])
  assert.ok(compact.includes('event: "compact-instructions"'))
  assert.ok(!compact.includes('pressure_hint') && !compact.includes('remaining='))
})

const V1_MARKERS = /\bserver\b|tool\.execute\.before|tool\.execute\.after|shell\.env|experimental\.chat\.system\.transform|@opencode-ai\/plugin|@opencode\/plugin/

test('plugin.ts is a V2 module with no V1 keys or plugin package import', () => {
  const all = emitOpenCodePluginTs('p', [
    { id: 'g', intent: 'pre-tool-guard', matcher: 'Bash', if: '.command' },
    { id: 'pre', intent: 'pre-tool-hint', matcher: null, if: null },
    { id: 'post', intent: 'post-tool-hint', matcher: null, if: null },
    { id: 's', intent: 'startup-context', matcher: null, if: null },
    { id: 'e', intent: 'environment-export', matcher: null, if: null },
  ], ['monitor'])
  for (const ts of [all, emitOpenCodePluginTs('p', [], ['monitor']), emitOpenCodePluginTs('p', [{ id: 'g', intent: 'pre-tool-guard', matcher: null, if: null }])]) {
    assert.match(ts, /\nexport default \{ id: "p-hooks", setup \}\n$/)
    assert.match(ts, /\nasync function setup\(ctx: any\) \{\n/)
    assert.doesNotMatch(ts, V1_MARKERS)
    assert.match(ts, /Verified against OpenCode 2\.2\.4/)
    assert.doesNotMatch(ts, /1\.18/)
    assert.doesNotMatch(ts, /ctx\.(directory|worktree)\b/)
    for (const [, specifier] of ts.matchAll(/^import .* from "([^"]+)"$/gm)) assert.match(specifier, /^node:/)
  }
  assert.match(all, /await ctx\.tool\.hook\("execute\.before"/)
  assert.match(all, /await ctx\.tool\.hook\("execute\.after"/)
  assert.match(all, /await ctx\.session\.hook\("context"/)
  assert.match(all, /await ctx\.shell\.hook\("create\.before"/)
  assert.match(all, /ctx\.event\.subscribe\(\{ signal: controller\.signal \}\)/)
  assert.match(all, /await ctx\.tool\.transform\(/)
})

test('plugin.ts registers only the hook points its hooks need', () => {
  const guardsOnly = emitOpenCodePluginTs('p', [
    { id: 'g', intent: 'pre-tool-guard', matcher: null, if: null },
  ])
  assert.match(guardsOnly, /ctx\.tool\.hook\("execute\.before"/)
  assert.doesNotMatch(guardsOnly, /"execute\.after"/)
  assert.doesNotMatch(guardsOnly, /ctx\.session\.hook/)
  assert.doesNotMatch(guardsOnly, /ctx\.event\.subscribe/)
  assert.doesNotMatch(guardsOnly, /resultText/)

  const startupOnly = emitOpenCodePluginTs('p', [
    { id: 's', intent: 'startup-context', matcher: null, if: null },
  ])
  assert.match(startupOnly, /ctx\.session\.hook\("context"/)
  assert.match(startupOnly, /session\.deleted/)
  assert.match(startupOnly, /e\.data\?\.sessionID/)
  assert.doesNotMatch(startupOnly, /ctx\.tool\.hook/)
  assert.doesNotMatch(startupOnly, /\.hook\("(compaction|generate|title)"/)

  const none = emitOpenCodePluginTs('p', [])
  assert.match(none, /return async \(\) => \{\n  \}/)
})

test('plugin.ts registers compaction only with compact-instructions; context runs startup before pressure', () => {
  const startup = { id: 's', intent: 'startup-context', matcher: null, if: null }
  const pressure = { id: 'pr', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 50000 }
  const compact = { id: 'k', intent: 'compact-instructions', matcher: null, if: null }
  for (const hooks of [[startup], [pressure], [startup, pressure]]) {
    assert.doesNotMatch(emitOpenCodePluginTs('p', hooks), /ctx\.session\.hook\("compaction"/)
  }
  const compactOnly = emitOpenCodePluginTs('p', [compact])
  assert.match(compactOnly, /ctx\.session\.hook\("compaction", async \(event: any\) => \{\n    await compactInstructions\(event\)\n  \}\)/)
  assert.doesNotMatch(compactOnly, /ctx\.session\.hook\("context"/)
  assert.doesNotMatch(compactOnly, /ctx\.event\.subscribe/)

  const ts = emitOpenCodePluginTs('p', [pressure, compact, startup])
  assert.match(ts, /"context", async \(event: any\) => \{\n    await startupContext\(event\)\n    await pressureContext\(event\)\n  \}\)/)
  assert.match(ts, /const PRESSURE_REMAINING: Record<string, number> = \{ "pr": 50000 \}/)
  assert.match(ts, /pruneStartup\(sessionID\)\n        prunePressure\(sessionID\)/)
  assert.equal(ts.match(/function sessionHistory/g).length, 1, 'one shared history helper')
  assert.match(ts, /import \{ readFileSync, realpathSync \} from "node:fs"/)

  for (const hooks of [[startup], [compact]]) {
    assert.doesNotMatch(emitOpenCodePluginTs('p', hooks), /readFileSync|compactionBuffer/, 'config reader only with pressure')
  }
  const guardOnly = emitOpenCodePluginTs('p', [{ id: 'g', intent: 'pre-tool-guard', matcher: null, if: null }])
  assert.doesNotMatch(guardOnly, /sessionHistory|latestCompactionID/, 'history helpers only when a unit reads history')
})

test('plugin.ts orders guard before pre-hint and pending flush before post-hint', () => {
  const ts = emitOpenCodePluginTs('p', [
    { id: 'post', intent: 'post-tool-hint', matcher: null, if: null },
    { id: 'pre', intent: 'pre-tool-hint', matcher: null, if: null },
    { id: 'g', intent: 'pre-tool-guard', matcher: null, if: null },
  ])
  assert.match(ts, /"execute\.before", async \(event: any\) => \{\n    await guardBefore\(event\)\n    await preHintBefore\(event\)\n  \}\)/)
  assert.match(ts, /"execute\.after", async \(event: any\) => \{\n    const snapshot = event\.status === "completed" \? resultText\(event\.result\) : null\n    await flushPending\(event, snapshot\)\n    await postHintAfter\(event, snapshot\)\n  \}\)/)
})

test('plugin.ts resolves its real path and normalizes V2 tool names', () => {
  const ts = emitOpenCodePluginTs('p', [
    { id: 'g', intent: 'pre-tool-guard', matcher: 'Bash', if: null },
  ])
  assert.match(ts, /realpathSync\(fileURLToPath\(import\.meta\.url\)\)/)
  assert.match(ts, /join\(dirname\(/)
  assert.match(ts, /shell: "Bash"/)
  assert.match(ts, /subagent: \["Task", "Agent"\]/)
  assert.match(ts, /path: "file_path"/)
  assert.doesNotMatch(ts, /\blist\b|\bpatch: \[|filePath|bash: /)
})

test('plugin.ts emits monitor only when selected and composes it with hooks', () => {
  const hooksOnly = emitOpenCodePluginTs('p', [
    { id: 'g', intent: 'pre-tool-guard', matcher: 'Bash', if: null },
  ])
  assert.doesNotMatch(hooksOnly, /monitor/i)

  const toolsOnly = emitOpenCodePluginTs('p', [], ['monitor'])
  assert.match(toolsOnly, /name: "monitor"/)
  assert.match(toolsOnly, /await disposeMonitors\(\)/)
  assert.doesNotMatch(toolsOnly, /HOOKS/)
  assert.doesNotMatch(toolsOnly, /ctx\.tool\.hook/)
  assert.doesNotMatch(toolsOnly, /opencode-tools\.mjs/)

  const combined = emitOpenCodePluginTs('p', [
    { id: 'g', intent: 'pre-tool-guard', matcher: 'Bash', if: null },
  ], ['monitor'])
  assert.match(combined, /ctx\.tool\.hook\("execute\.before"/)
  assert.match(combined, /name: "monitor"/)
})

test('monitor emission includes the public schema and lifecycle boundaries', () => {
  const ts = emitOpenCodePluginTs('p', [], ['monitor'])
  assert.match(ts, /command: \{ type: "string", minLength: 1 \}/)
  assert.match(ts, /description: \{ type: "string", minLength: 1 \}/)
  assert.match(ts, /workdir: \{ type: "string", minLength: 1 \}/)
  assert.match(ts, /timeout_ms: \{ type: "number", minimum: 1000, maximum: 3600000, default: MONITOR_DEFAULT_TIMEOUT_MS \}/)
  assert.match(ts, /additionalProperties: false/)
  assert.match(ts, /options: \{ codemode: false \}/)
  assert.match(ts, /Math\.min\(args\.timeout_ms \?\? MONITOR_DEFAULT_TIMEOUT_MS, MONITOR_MAX_TIMEOUT_MS\)/)
  assert.match(ts, /action: "shell"/)
  assert.match(ts, /action: "external_directory"/)
  assert.match(ts, /ctx\.permission\.assert\(/)
  assert.match(ts, /ctx\.location\?\.project\?\.directory/)
  assert.match(ts, /project === parse\(project\)\.root \? resolve\(cwd\) : project/)
  assert.match(ts, /ctx\.session\.synthetic\(\{ sessionID: task\.sessionID, text \}\)/)
  assert.doesNotMatch(ts, /session\.prompt|noReply|context\.ask/)
  assert.match(ts, /process\.kill\(-task\.child\.pid, signal\)/)
  assert.match(ts, /signalMonitor\(task, true\)/)
  assert.match(ts, /detached: process\.platform !== "win32"/)
  assert.match(ts, /MONITOR_BATCH_MS = 200/)
  assert.match(ts, /MONITOR_BATCH_BYTES = 65536/)
})
