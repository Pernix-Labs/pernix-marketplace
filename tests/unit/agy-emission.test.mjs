import { test } from 'node:test'
import assert from 'node:assert/strict'

import {
  AGY_DEFAULT_TOOLS,
  AGY_MATCHER_ALIASES,
  AGY_OMITTED_TOOLS,
  AGY_TOOL_ALIASES,
  agyMatcher,
  agyTools,
  emitAgyAgent,
  emitAgyPluginJson,
} from '../../scripts/lib/agy.mjs'
import { emitAgyHooksJson, emitWrapAgySh, planAgyHooks } from '../../scripts/lib/agy-hooks.mjs'
import { ValidationError } from '../../scripts/lib/frontmatter.mjs'

function agent(extra = [], agyModel = null) {
  return {
    kind: 'agent',
    file: 'src/p/agents/my-agent.src.md',
    name: 'my-agent',
    description: 'd',
    body: '\n# Agent\n',
    raw: new Map([
      ['name', 'my-agent'],
      ['description', 'd'],
      ...extra,
    ]),
    bools: new Map(),
    claudeModel: null,
    opencodeModel: null,
    agyModel,
  }
}

test('agy plugin.json carries name and description only', () => {
  const out = emitAgyPluginJson({ name: 'p', description: 'desc', author: { name: 'a' }, version: '1.0.0' })
  assert.equal(out, '{\n  "description": "desc",\n  "name": "p"\n}\n')
})

test('agy tool aliases cover the canonical names', () => {
  assert.deepEqual(AGY_TOOL_ALIASES, {
    Read: 'read_file',
    Write: 'write_file',
    Edit: 'edit_file',
    MultiEdit: 'edit_file',
    Bash: 'run_command',
    Grep: 'grep_search',
    Glob: 'find_by_name',
    LS: 'list_dir',
    Agent: 'invoke_subagent',
    Task: 'invoke_subagent',
    WebFetch: 'read_url_content',
    WebSearch: 'search_web',
    AskUserQuestion: 'ask_question',
    TaskCreate: 'manage_task',
    TaskGet: 'manage_task',
    TaskUpdate: 'manage_task',
    TaskList: 'manage_task',
  })
  assert.deepEqual(AGY_OMITTED_TOOLS, ['ToolSearch', 'Skill'])
  assert.ok(Object.isFrozen(AGY_OMITTED_TOOLS))
})

test('agy default tools are the fixed 14-tool list', () => {
  assert.deepEqual(AGY_DEFAULT_TOOLS, [
    'read_file', 'write_file', 'edit_file', 'run_command', 'grep_search', 'find_by_name', 'list_dir',
    'invoke_subagent', 'manage_task', 'send_message', 'schedule', 'search_web', 'read_url_content', 'ask_question',
  ])
  assert.ok(Object.isFrozen(AGY_DEFAULT_TOOLS))
})

test('agyTools defaults to the full list when tools is absent', () => {
  const tools = agyTools(agent())
  assert.deepEqual(tools, AGY_DEFAULT_TOOLS)
  tools.push('x')
  assert.equal(AGY_DEFAULT_TOOLS.length, 14)
})

test('agyTools maps, splits on spaces and commas, and de-duplicates first-seen', () => {
  const source = agent([['tools', '"Edit, Read  MultiEdit,Bash Task Agent Read"']])
  assert.deepEqual(agyTools(source), ['edit_file', 'read_file', 'run_command', 'invoke_subagent'])
})

test('agyTools maps Task* to manage_task and omits ToolSearch and Skill, first-seen order', () => {
  const source = agent([['tools', 'Bash TaskCreate ToolSearch Read TaskList Skill TaskGet TaskUpdate Grep']])
  assert.deepEqual(agyTools(source), ['run_command', 'manage_task', 'read_file', 'grep_search'])
  assert.deepEqual(agyTools(agent([['tools', 'ToolSearch Skill']])), [])
})

test('agyTools fails on an unmapped tool name, naming file and tool', () => {
  assert.throws(
    () => agyTools(agent([['tools', 'Read, NotebookEdit']])),
    (err) => err instanceof ValidationError && /my-agent\.src\.md/.test(err.message) && /'NotebookEdit'/.test(err.message),
  )
  assert.throws(() => agyTools(agent([['tools', 'toString']])), ValidationError)
})

test('emitAgyAgent emits name, description, model, tools and drops other keys', () => {
  const source = agent(
    [
      ['tools', 'Read, Bash'],
      ['claude-model', 'opus'],
      ['opencode-model', 'x/y'],
      ['agy-model', 'pro'],
      ['memory', 'project'],
      ['color', 'blue'],
    ],
    'pro',
  )
  assert.equal(
    emitAgyAgent(source),
    '---\nname: my-agent\ndescription: d\nmodel: pro\ntools: [read_file, run_command]\n---\n\n# Agent\n',
  )
})

test('emitAgyAgent omits model when agy-model is unset and uses the body override', () => {
  assert.equal(
    emitAgyAgent(agent(), '\nOverride\n'),
    `---\nname: my-agent\ndescription: d\ntools: [${AGY_DEFAULT_TOOLS.join(', ')}]\n---\n\nOverride\n`,
  )
})

test('emitAgyAgent propagates unmapped tool failures', () => {
  assert.throws(() => emitAgyAgent(agent([['tools', 'Monitor']])), ValidationError)
})

test('agy matcher aliases', () => {
  assert.deepEqual(AGY_MATCHER_ALIASES, {
    Edit: 'edit_file',
    MultiEdit: 'edit_file',
    Write: 'write_file',
    Read: 'read_file',
    Bash: 'run_command',
  })
})

test('agyMatcher returns null for absent or wildcard matchers', () => {
  assert.equal(agyMatcher(undefined), null)
  assert.equal(agyMatcher(null), null)
  assert.equal(agyMatcher('*'), null)
})

test('agyMatcher translates alternations and de-duplicates first-seen', () => {
  assert.equal(agyMatcher('Bash'), 'run_command')
  assert.equal(agyMatcher('Edit|Write|MultiEdit'), 'edit_file|write_file')
  assert.equal(agyMatcher('Glob|Read|Edit'), 'read_file|edit_file')
})

test('agyMatcher returns undefined when no name maps', () => {
  assert.equal(agyMatcher('Glob'), undefined)
  assert.equal(agyMatcher('Grep|WebFetch'), undefined)
  assert.equal(agyMatcher('toString'), undefined)
})

test('agyMatcher rejects non-alternation regexes, naming the file', () => {
  for (const matcher of ['Edit.*', '^Bash$', '(Edit|Write)', 'Edit||Write', 'Edit|', 'mcp__.*', '']) {
    assert.throws(
      () => agyMatcher(matcher, 'src/p/hooks.src.yaml'),
      (err) => err instanceof ValidationError && err.message.startsWith('src/p/hooks.src.yaml: '),
      matcher,
    )
  }
})

function decl(id, intent, matcher = null) {
  return { id, intent, matcher, if: null }
}

function hooksJson(declarations) {
  const { wired } = planAgyHooks('p', declarations)
  return JSON.parse(emitAgyHooksJson('p', wired))
}

test('planAgyHooks drops tool intents whose matcher has no agy name', () => {
  const { wired, dropped, partial } = planAgyHooks('p', [
    decl('guard', 'pre-tool-guard', 'Edit|Write'),
    decl('grep-hint', 'post-tool-hint', 'Grep'),
    decl('edit-hint', 'post-tool-hint', 'Edit|Grep|Glob'),
    decl('all-hint', 'pre-tool-hint', '*'),
    decl('start', 'startup-context'),
  ])
  assert.deepEqual(wired.map((h) => [h.id, h.agyMatcher]), [
    ['guard', 'edit_file|write_file'],
    ['edit-hint', 'edit_file'],
    ['all-hint', null],
    ['start', undefined],
  ])
  assert.deepEqual(dropped, [{ id: 'grep-hint', matcher: 'Grep' }])
  assert.deepEqual(partial, [{ id: 'edit-hint', matcher: 'Edit|Grep|Glob', tools: ['Grep', 'Glob'] }])
})

test('planAgyHooks rejects ids unsafe for the agy command line', () => {
  for (const id of ['a b', 'a;b', '$(x)', 'a.b', '']) {
    assert.throws(
      () => planAgyHooks('p', [decl(id, 'startup-context')]),
      (err) => err instanceof ValidationError && err.message.startsWith('src/p/hooks/hooks.src.yaml: '),
      id,
    )
  }
  assert.doesNotThrow(() => planAgyHooks('p', [decl('Ok_id-1', 'startup-context')]))
})

test('agy hooks.json uses one hook name and timeout 30 on every handler', () => {
  const out = hooksJson([
    decl('guard', 'pre-tool-guard', 'Bash'),
    decl('hint', 'post-tool-hint', 'Read'),
    decl('start', 'startup-context'),
  ])
  assert.deepEqual(Object.keys(out), ['p'])
  const handlers = [
    ...out.p.SessionStart,
    ...out.p.PreInvocation,
    ...out.p.PreToolUse.flatMap((g) => g.hooks),
    ...out.p.PostToolUse.flatMap((g) => g.hooks),
  ]
  assert.equal(handlers.length, 4)
  for (const h of handlers) {
    assert.equal(h.type, 'command')
    assert.equal(h.timeout, 30)
  }
})

test('agy hooks.json keeps declaration order and moves environment-export last', () => {
  const out = hooksJson([
    decl('env-a', 'environment-export'),
    decl('guard', 'pre-tool-guard', 'Edit|Write|MultiEdit'),
    decl('env-b', 'environment-export'),
    decl('all-guard', 'pre-tool-guard'),
  ])
  assert.deepEqual(out.p.PreToolUse, [
    { matcher: 'edit_file|write_file', hooks: [{ type: 'command', command: './hooks/wrap-agy.sh PreToolUse guard', timeout: 30 }] },
    { hooks: [{ type: 'command', command: './hooks/wrap-agy.sh PreToolUse all-guard', timeout: 30 }] },
    { matcher: 'run_command', hooks: [{ type: 'command', command: './hooks/wrap-agy.sh PreToolUse env-a', timeout: 30 }] },
    { matcher: 'run_command', hooks: [{ type: 'command', command: './hooks/wrap-agy.sh PreToolUse env-b', timeout: 30 }] },
  ])
  assert.deepEqual(out.p.SessionStart.map((h) => h.command), [
    './hooks/wrap-agy.sh SessionStart env-a',
    './hooks/wrap-agy.sh SessionStart env-b',
  ])
})

test('agy hooks.json matches the guard and env-export data model', () => {
  const { wired } = planAgyHooks('demo-plugin', [
    decl('export-scripts-env', 'environment-export'),
    decl('block-dag-doc-edits', 'pre-tool-guard', 'Edit|Write|MultiEdit'),
  ])
  assert.equal(
    emitAgyHooksJson('demo-plugin', wired),
    JSON.stringify({
      'demo-plugin': {
        PreToolUse: [
          { hooks: [{ command: './hooks/wrap-agy.sh PreToolUse block-dag-doc-edits', timeout: 30, type: 'command' }], matcher: 'edit_file|write_file' },
          { hooks: [{ command: './hooks/wrap-agy.sh PreToolUse export-scripts-env', timeout: 30, type: 'command' }], matcher: 'run_command' },
        ],
        SessionStart: [{ command: './hooks/wrap-agy.sh SessionStart export-scripts-env', timeout: 30, type: 'command' }],
      },
    }, null, 2) + '\n',
  )
})

test('agy hooks.json adds one PreInvocation handler only when a hint is wired', () => {
  const withHints = hooksJson([
    decl('pre-hint', 'pre-tool-hint', 'Edit'),
    decl('post-hint', 'post-tool-hint', 'Bash'),
  ])
  assert.deepEqual(withHints.p.PreInvocation, [
    { type: 'command', command: './hooks/wrap-agy.sh PreInvocation', timeout: 30 },
  ])
  assert.equal(withHints.p.PostToolUse[0].matcher, 'run_command')

  const noHints = hooksJson([decl('guard', 'pre-tool-guard', 'Bash')])
  assert.equal(noHints.p.PreInvocation, undefined)

  const droppedHint = hooksJson([decl('guard', 'pre-tool-guard', 'Bash'), decl('hint', 'post-tool-hint', 'Grep')])
  assert.equal(droppedHint.p.PreInvocation, undefined)
})

test('agy hooks.json omits events with no entries', () => {
  assert.deepEqual(hooksJson([decl('guard', 'pre-tool-guard', 'Bash')]), {
    p: { PreToolUse: [{ matcher: 'run_command', hooks: [{ type: 'command', command: './hooks/wrap-agy.sh PreToolUse guard', timeout: 30 }] }] },
  })
  assert.deepEqual(hooksJson([]), { p: {} })
})

test('agy hooks.json PreInvocation presence matrix (D12)', () => {
  const pre = [{ type: 'command', command: './hooks/wrap-agy.sh PreInvocation', timeout: 30 }]
  const pressure = { ...decl('pressure', 'context-pressure-hint'), remaining: 50000 }
  const cases = [
    [[decl('hint', 'pre-tool-hint', 'Edit')], true],
    [[decl('hint', 'post-tool-hint', 'Bash')], true],
    [[decl('start', 'startup-context')], true],
    [[pressure], true],
    [[decl('compact', 'compact-instructions')], true],
    [[decl('guard', 'pre-tool-guard', 'Bash')], false],
    [[decl('env', 'environment-export')], false],
    [[decl('hint', 'post-tool-hint', 'Grep')], false],
  ]
  for (const [decls, wired] of cases) {
    assert.deepEqual(hooksJson(decls).p.PreInvocation, wired ? pre : undefined, decls[0].intent)
  }
  // Startup keeps its SessionStart handler; new intents get no per-id handler.
  const out = hooksJson([decl('start', 'startup-context'), pressure, decl('compact', 'compact-instructions')])
  assert.deepEqual(out, {
    p: {
      SessionStart: [{ type: 'command', command: './hooks/wrap-agy.sh SessionStart start', timeout: 30 }],
      PreInvocation: pre,
    },
  })
})

test('wrap-agy.sh embeds id lists only when non-empty', () => {
  const pressure = (id, remaining) => ({ ...decl(id, 'context-pressure-hint'), remaining })
  const sh = (decls) => emitWrapAgySh('p', planAgyHooks('p', decls).wired)
  const plain = sh([decl('hint', 'pre-tool-hint', 'Edit')])
  for (const name of ['startup_ids=', 'compact_ids=', 'pressure_specs=', 'scan_transcript']) assert.ok(!plain.includes(name), name)
  const all = sh([decl('a', 'startup-context'), decl('b', 'startup-context'), decl('c', 'compact-instructions'), pressure('p1', 50000), pressure('p2', 33000)])
  assert.match(all, /^startup_ids='a b'$/m)
  assert.match(all, /^compact_ids='c'$/m)
  assert.match(all, /^pressure_specs='p1:50000 p2:33000'$/m)
  const only = sh([pressure('p1', 50000)])
  assert.match(only, /^pressure_specs='p1:50000'$/m)
  assert.ok(!only.includes('startup_ids=') && !only.includes('compact_ids='))
})
