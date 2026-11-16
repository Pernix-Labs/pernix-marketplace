import { test } from 'node:test'
import assert from 'node:assert/strict'

import { loadMarkdownSource, loadHooksYaml, ValidationError } from '../../scripts/lib/frontmatter.mjs'

const SKILL_OK = '---\nname: my-skill\ndescription: does things\n---\n# Body\nplain text\n'

function expectReject(kind, text, re) {
  assert.throws(() => loadMarkdownSource(kind, 'src/x/entry.src.md', text), re)
}

test('skill loads with required keys and Claude-only passthrough', () => {
  const src = loadMarkdownSource(
    'skill',
    's.md',
    '---\nname: my-skill\ndescription: d\ndisable-model-invocation: true\nallowed-tools: Read, Write\n---\nbody',
  )
  assert.equal(src.name, 'my-skill')
  assert.equal(src.bools.get('disable-model-invocation'), true)
})

const skillWith = (line) => `---\nname: a\ndescription: d\n${line}\n---\nb`
const FILE = 'src/x/entry.src.md'

test('skill: context, claude-model, harnesses accepted', () => {
  const ctx = loadMarkdownSource('skill', FILE, skillWith('context: fork'))
  assert.equal(ctx.context, 'fork')
  assert.equal(ctx.harnesses, null)
  for (const model of ['sonnet', 'opus', 'haiku', 'fable']) {
    assert.equal(loadMarkdownSource('skill', FILE, skillWith(`claude-model: ${model}`)).claudeModel, model)
  }
  for (const [line, expected] of [
    ['harnesses: claude', ['claude']],
    ['harnesses: agy opencode', ['agy', 'opencode']],
    ['harnesses: claude,opencode, agy', ['claude', 'opencode', 'agy']],
  ]) {
    const { harnesses } = loadMarkdownSource('skill', FILE, skillWith(line))
    assert.deepEqual(harnesses, expected)
    assert.ok(Object.isFrozen(harnesses))
  }
  const plain = loadMarkdownSource('skill', FILE, skillWith('user-invocable: true'))
  assert.equal(plain.context, null)
  assert.equal(plain.harnesses, null)
})

test('skill: invalid context, claude-model, harnesses fail naming file and value', () => {
  const reject = (line, message) => assert.throws(
    () => loadMarkdownSource('skill', FILE, skillWith(line)),
    (err) => err instanceof ValidationError && err.message === `${FILE}: ${message}`,
  )
  reject('context: inline', 'context must be fork, got "inline"')
  expectReject('skill', skillWith('claude-model: gpt'), /src\/x\/entry\.src\.md: claude-model must be one of sonnet\|opus\|haiku\|fable, got "gpt"/)
  reject('harnesses:', 'harnesses must list one or more of claude|opencode|agy, got ""')
  reject('harnesses: ""', 'harnesses must list one or more of claude|opencode|agy, got """"')
  reject('harnesses: claude, codex', 'harnesses names unknown harness "codex" (expected claude|opencode|agy)')
  reject('harnesses: agy claude agy', 'harnesses repeats harness "agy"')
})

test('skill: unknown frontmatter key fails naming file and key', () => {
  expectReject(
    'skill',
    '---\nname: a\ndescription: d\nbogus-key: 1\n---\nb',
    /unknown skill frontmatter key 'bogus-key'/,
  )
})

test('skill: missing required key fails naming the key', () => {
  expectReject('skill', '---\nname: a\n---\nb', /missing required frontmatter key 'description'/)
  expectReject('skill', '---\ndescription: d\n---\nb', /missing required frontmatter key 'name'/)
})

test('skill: non-kebab name fails', () => {
  expectReject('skill', '---\nname: My_Skill\ndescription: d\n---\nb', /kebab-lowercase/)
})

test('skill body argument-free: each forbidden pattern fails naming file and pattern', () => {
  expectReject('skill', '---\nname: a\ndescription: d\n---\nuse $ARGUMENTS here', /\$ARGUMENTS/)
  expectReject('skill', '---\nname: a\ndescription: d\n---\nuse $1 and $2 here', /positional argument \$N/)
  expectReject('skill', '---\nname: a\ndescription: d\n---\nrun !`npm test` now', /!cmd inline execution/)
  expectReject('skill', '---\nname: a\ndescription: d\n---\nrun !cmd now', /!cmd inline execution/)
  expectReject('skill', '---\nname: a\ndescription: d\n---\nsee @Dockerfile', /@file reference/)
  expectReject(
    'skill',
    '---\nname: a\ndescription: d\n---\nsee @docs/readme.md for more',
    /@file reference/,
  )
  for (const body of [
    'open (@secret.md) now',
    'open [the secret](@secret.md) now',
    'open @文件.md now',
    'open (@文件.md) now',
    'run (!cmd) now',
    'run (!`npm test`) now',
  ]) {
    expectReject('skill', `---\nname: a\ndescription: d\n---\n${body}`, /(?:@file reference|!cmd inline execution)/)
  }
})

test('skill body argument-free: ordinary email and URL addresses remain valid', () => {
  for (const body of [
    'Contact dev@example.com for help.',
    'Contact 用户@example.com for help.',
    'Use mailto:dev@example.com for help.',
    'See https://example.com/@scope/package for registry details.',
    'Render ![the diagram](https://example.com/diagram.png).',
    'The comparison value != other is ordinary text.',
  ]) {
    const src = loadMarkdownSource('skill', 's.md', `---\nname: a\ndescription: d\n---\n${body}`)
    assert.equal(src.body, body)
  }
})

test('command: body patterns allowed, keys validated', () => {
  const src = loadMarkdownSource(
    'command',
    'c.md',
    '---\nname: my-cmd\ndescription: d\nargument-hint: "[target]"\nagent: build\n---\nRun **$ARGUMENTS** ($1, $2). !`ls` @README.md',
  )
  assert.equal(src.name, 'my-cmd')
  assert.match(src.body, /\$ARGUMENTS/)
  expectReject(
    'command',
    '---\nname: a\ndescription: d\nnope: x\n---\nb',
    /unknown command frontmatter key 'nope'/,
  )
})

test('frontmatter rejects non-string scalars with an actionable file/key error', () => {
  for (const value of ['true', '12', 'null', '[nested]', '{nested: value}']) {
    expectReject('skill', `---\nname: example\ndescription: ${value}\n---\nbody`, /entry.src.md: key 'description' must be a string/)
  }
  assert.equal(loadMarkdownSource('skill', 's.md', '---\nname: example\ndescription: "true"\n---\nbody').description, 'true')
})

test('agent: claude-model restricted to sonnet|opus|haiku|fable', () => {
  for (const model of ['opus', 'fable']) {
    const ok = loadMarkdownSource(
      'agent',
      'a.md',
      `---\nname: x\ndescription: d\nclaude-model: ${model}\n---\nb`,
    )
    assert.equal(ok.claudeModel, model)
  }
  expectReject(
    'agent',
    '---\nname: x\ndescription: d\nclaude-model: inherit\n---\nb',
    /claude-model must be one of sonnet\|opus\|haiku\|fable, got "inherit"/,
  )
  expectReject(
    'agent',
    '---\nname: x\ndescription: d\nclaude-model: gpt-4\n---\nb',
    /claude-model must be one of sonnet\|opus\|haiku\|fable, got "gpt-4"/,
  )
})

test('agent: opencode-model must be provider/model-id', () => {
  const ok = loadMarkdownSource(
    'agent',
    'a.md',
    '---\nname: x\ndescription: d\nopencode-model: anthropic/claude-sonnet-4-20250514\n---\nb',
  )
  assert.equal(ok.opencodeModel, 'anthropic/claude-sonnet-4-20250514')
  expectReject(
    'agent',
    '---\nname: x\ndescription: d\nopencode-model: inherit\n---\nb',
    /opencode-model must be a provider\/model-id, got "inherit"/,
  )
  expectReject(
    'agent',
    '---\nname: x\ndescription: d\nopencode-model: sonnet\n---\nb',
    /opencode-model must be a provider\/model-id, got "sonnet"/,
  )
})

test('agent: agy-model restricted to flash|flash_lite|pro', () => {
  for (const model of ['flash', 'flash_lite', 'pro']) {
    const ok = loadMarkdownSource('agent', 'a.md', `---\nname: x\ndescription: d\nagy-model: ${model}\n---\nb`)
    assert.equal(ok.agyModel, model)
  }
  for (const model of ['inherit', 'gemini-2.5-pro']) {
    assert.throws(
      () => loadMarkdownSource('agent', 'src/x/agents/x.src.md', `---\nname: x\ndescription: d\nagy-model: ${model}\n---\nb`),
      new RegExp(`src/x/agents/x\\.src\\.md: agy-model must be one of flash\\|flash_lite\\|pro, got "${model.replace('.', '\\.')}"`),
    )
  }
})

test('agent: omitted model fields emit no model', () => {
  const src = loadMarkdownSource('agent', 'a.md', '---\nname: x\ndescription: d\n---\nb')
  assert.equal(src.claudeModel, null)
  assert.equal(src.opencodeModel, null)
  assert.equal(src.agyModel, null)
})

test('hooks.src.yaml validation', () => {
  const hooks = loadHooksYaml(
    'hooks.src.yaml',
    '- id: block-rm\n  intent: pre-tool-guard\n  matcher: Bash\n- id: ctx\n  intent: startup-context\n',
  )
  assert.equal(hooks.length, 2)
  assert.deepEqual(hooks[0], { id: 'block-rm', intent: 'pre-tool-guard', matcher: 'Bash', if: null })

  assert.throws(
    () => loadHooksYaml('h.yaml', '- id: a\n  intent: pre-tool-guard\n  bogus: 1\n'),
    /unknown hooks.src.yaml key 'bogus'/,
  )
  assert.throws(
    () => loadHooksYaml('h.yaml', '- id: a\n  intent: no-such-intent\n'),
    /intent must be one of .*compact-instructions, got "no-such-intent"/,
  )
  assert.throws(() => loadHooksYaml('h.yaml', '- intent: startup-context\n'), /missing required key id/)
  assert.throws(
    () => loadHooksYaml('h.yaml', '- id: a\n  intent: startup-context\n- id: a\n  intent: pre-tool-guard\n'),
    /duplicate hook id 'a'/,
  )
  assert.throws(
    () => loadHooksYaml('h.yaml', '- id: a\n  intent: startup-context\n  matcher: Edit\n'),
    /matcher\/if apply only to the tool intents/,
  )
})

test('hooks.src.yaml: context-pressure-hint remaining validation', () => {
  const pressure = (v) => `- id: p\n  intent: context-pressure-hint\n${v === undefined ? '' : `  remaining: ${v}\n`}`
  assert.throws(() => loadHooksYaml('h.yaml', pressure()), /hook 'p': context-pressure-hint requires remaining \(tokens left, positive integer\)/)
  for (const bad of ['0', '-5', '050000', '8.5', 'x', '1000000000']) {
    assert.throws(
      () => loadHooksYaml('h.yaml', pressure(bad)),
      new RegExp(`hook 'p': remaining must be a positive integer token count below 1000000000, got "${bad.replace('.', '\\.')}"`),
    )
  }
  assert.equal(loadHooksYaml('h.yaml', pressure('999999999'))[0].remaining, 999999999)
  assert.throws(
    () => loadHooksYaml('h.yaml', '- id: s\n  intent: startup-context\n  remaining: 50000\n'),
    /hook 's': remaining applies only to context-pressure-hint, not 'startup-context'/,
  )
  assert.throws(
    () => loadHooksYaml('h.yaml', '- id: p\n  intent: context-pressure-hint\n  at: 80\n'),
    /key at was replaced by remaining \(tokens left before compaction\)/,
  )
})

test('hooks.src.yaml: matcher/if rejected on new intents', () => {
  for (const intent of ['context-pressure-hint', 'compact-instructions']) {
    const at = intent === 'context-pressure-hint' ? '  remaining: 50000\n' : ''
    for (const extra of ['  matcher: Bash\n', "  if: '.x'\n"]) {
      assert.throws(
        () => loadHooksYaml('h.yaml', `- id: n\n  intent: ${intent}\n${at}${extra}`),
        new RegExp(`matcher/if apply only to the tool intents .*not '${intent}'`),
      )
    }
  }
})

test('hooks.src.yaml: pressure and compact hooks load', () => {
  const hooks = loadHooksYaml(
    'h.yaml',
    '- id: early\n  intent: context-pressure-hint\n  remaining: 50000\n' +
      '- id: late\n  intent: context-pressure-hint\n  remaining: 33000\n' +
      '- id: keep\n  intent: compact-instructions\n',
  )
  assert.deepEqual(hooks, [
    { id: 'early', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 50000 },
    { id: 'late', intent: 'context-pressure-hint', matcher: null, if: null, remaining: 33000 },
    { id: 'keep', intent: 'compact-instructions', matcher: null, if: null },
  ])
})
