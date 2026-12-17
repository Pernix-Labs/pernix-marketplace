import { test } from 'node:test'
import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import {
  chmodSync,
  existsSync,
  cpSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  statSync,
  symlinkSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

import {
  buildManifest,
  diffManifest,
  discoverPlugins,
  loadPlugin,
  validateNamespaces,
  BuildError,
} from '../../scripts/build.mjs'

const REPO = fileURLToPath(new URL('../../', import.meta.url))
const FIXTURE_SRC = join(REPO, 'tests', 'fixtures', 'src')

function loadFixtures() {
  const names = discoverPlugins(FIXTURE_SRC)
  assert.deepEqual(names, ['fixture-plugin'])
  const sharedLibDir = join(FIXTURE_SRC, 'hooks', 'lib')
  const plugins = names.map((n) => loadPlugin(FIXTURE_SRC, n, sharedLibDir))
  validateNamespaces(plugins)
  return plugins
}

test('fixture plugin loads and emits a complete manifest', () => {
  const plugins = loadFixtures()
  const manifest = buildManifest(FIXTURE_SRC, plugins)
  const paths = [...manifest.keys()].sort()
  assert.deepEqual(paths, [
    'fixture-plugin/.claude-plugin/plugin.json',
    'fixture-plugin/README.md',
    'fixture-plugin/agents/demo-agent.md',
    'fixture-plugin/agy/agents/demo-agent.md',
    'fixture-plugin/agy/hooks.json',
    'fixture-plugin/agy/hooks/bin/block-rm.sh',
    'fixture-plugin/agy/hooks/bin/compact-hint.sh',
    'fixture-plugin/agy/hooks/bin/fixture-env.sh',
    'fixture-plugin/agy/hooks/bin/pressure-hint.sh',
    'fixture-plugin/agy/hooks/bin/reminder.sh',
    'fixture-plugin/agy/hooks/bin/result-hint.sh',
    'fixture-plugin/agy/hooks/bin/sprint-context.sh',
    'fixture-plugin/agy/hooks/bin/typecheck-hint.sh',
    'fixture-plugin/agy/hooks/lib/fixture-lib.sh',
    'fixture-plugin/agy/hooks/wrap-agy.sh',
    'fixture-plugin/agy/plugin.json',
    'fixture-plugin/agy/skills/demo-skill/SKILL.md',
    'fixture-plugin/agy/skills/demo-skill/assets/note.txt',
    'fixture-plugin/hooks/bin/block-rm.sh',
    'fixture-plugin/hooks/bin/compact-hint.sh',
    'fixture-plugin/hooks/bin/fixture-env.sh',
    'fixture-plugin/hooks/bin/pressure-hint.sh',
    'fixture-plugin/hooks/bin/reminder.sh',
    'fixture-plugin/hooks/bin/result-hint.sh',
    'fixture-plugin/hooks/bin/sprint-context.sh',
    'fixture-plugin/hooks/bin/typecheck-hint.sh',
    'fixture-plugin/hooks/hooks.json',
    'fixture-plugin/hooks/lib/fixture-lib.sh',
    'fixture-plugin/hooks/wrap-claude.sh',
    'fixture-plugin/opencode/agents/demo-agent.md',
    'fixture-plugin/opencode/commands/demo-command.md',
    'fixture-plugin/opencode/plugin.ts',
    'fixture-plugin/opencode/skills/demo-skill/SKILL.md',
    'fixture-plugin/opencode/skills/demo-skill/assets/note.txt',
    'fixture-plugin/skills/claude-only-skill/SKILL.md',
    'fixture-plugin/skills/demo-command/SKILL.md',
    'fixture-plugin/skills/demo-skill/SKILL.md',
    'fixture-plugin/skills/demo-skill/assets/note.txt',
  ])
  assert.equal(
    JSON.parse(manifest.get('fixture-plugin/.claude-plugin/plugin.json')).version,
    '0.1.0',
  )
  // sibling assets copied byte-identically to both harness trees
  const asset = manifest.get('fixture-plugin/skills/demo-skill/assets/note.txt')
  assert.ok(Buffer.isBuffer(asset))
  assert.ok(asset.equals(manifest.get('fixture-plugin/opencode/skills/demo-skill/assets/note.txt')))
  // harnesses: claude ships only the Claude tree, with context and model keys
  assert.equal(
    manifest.get('fixture-plugin/skills/claude-only-skill/SKILL.md'),
    '---\nname: claude-only-skill\ndescription: A fixture skill that forks context, pins a Claude model, and ships to Claude only.\n' +
      'context: fork\nmodel: haiku\n---\n# Claude-only skill\n\nBody text for a skill emitted only to the Claude tree.\n',
  )
  // OpenCode agent override replaces the OpenCode body only
  assert.match(manifest.get('fixture-plugin/opencode/agents/demo-agent.md'), /\n---\n# Demo agent\n\nYou demo both harnesses\.\n\nOpenCode body override\.\n$/)
  assert.match(manifest.get('fixture-plugin/agents/demo-agent.md'), /\n---\n# Demo agent\n\nYou demo both harnesses\.\n$/)
  assert.ok(![...manifest.keys()].some((path) => path.includes('.src.md')))
  // shared lib copied into the emitting plugin's hooks/lib/
  assert.match(manifest.get('fixture-plugin/hooks/lib/fixture-lib.sh').toString(), /fixture_lib_marker/)
})

test('fixture agy tree: manifest, skills, agents, hooks, modes, command notice', () => {
  const manifest = buildManifest(FIXTURE_SRC, loadFixtures())
  const text = (path) => manifest.get(path).toString()
  assert.deepEqual(JSON.parse(text('fixture-plugin/agy/plugin.json')), {
    description: 'Minimal fixture plugin exercising every canonical component',
    name: 'fixture-plugin',
  })
  const skill = text('fixture-plugin/agy/skills/demo-skill/SKILL.md')
  assert.match(skill, /^---\nname: demo-skill\ndescription: [^\n]+\n---\n/)
  assert.ok(skill.endsWith(manifest.get('fixture-plugin/opencode/skills/demo-skill/SKILL.md').split('\n---\n').slice(1).join('\n---\n')))
  assert.ok(manifest.get('fixture-plugin/agy/skills/demo-skill/assets/note.txt')
    .equals(manifest.get('fixture-plugin/skills/demo-skill/assets/note.txt')))
  assert.equal(
    text('fixture-plugin/agy/agents/demo-agent.md'),
    '---\nname: demo-agent\ndescription: A fixture agent with split model pins and tools.\nmodel: flash\n' +
      'tools: [read_file, write_file, edit_file]\n---\n# Demo agent\n\nYou demo both harnesses.\n',
  )
  assert.ok(![...manifest.keys()].some((path) => path.includes('/agy/') && path.includes('demo-command')))
  assert.deepEqual(manifest.notices, ['build.mjs: agy: fixture-plugin/commands/demo-command not emitted (agy loads no commands)'])

  const hooks = JSON.parse(text('fixture-plugin/agy/hooks.json'))
  assert.deepEqual(Object.keys(hooks), ['fixture-plugin'])
  const events = hooks['fixture-plugin']
  assert.deepEqual(Object.keys(events).sort(), ['PostToolUse', 'PreInvocation', 'PreToolUse', 'SessionStart'])
  assert.deepEqual(events.PreToolUse.map((g) => [g.matcher, g.hooks[0].command]), [
    ['run_command', './hooks/wrap-agy.sh PreToolUse block-rm'],
    ['edit_file', './hooks/wrap-agy.sh PreToolUse reminder'],
    ['run_command', './hooks/wrap-agy.sh PreToolUse fixture-env'],
  ])
  assert.deepEqual(events.PostToolUse.map((g) => [g.matcher, g.hooks[0].command]), [
    ['edit_file|write_file', './hooks/wrap-agy.sh PostToolUse typecheck-hint'],
    ['run_command', './hooks/wrap-agy.sh PostToolUse result-hint'],
  ])
  assert.ok(manifest.get('fixture-plugin/agy/hooks/bin/result-hint.sh')
    .equals(manifest.get('fixture-plugin/hooks/bin/result-hint.sh')))
  assert.match(text('fixture-plugin/agy/hooks/wrap-agy.sh'), /result-hint\) intent="post-tool-hint"/)
  assert.match(text('fixture-plugin/agy/hooks/wrap-agy.sh'), /pressure-hint\) intent="context-pressure-hint"/)
  assert.match(text('fixture-plugin/agy/hooks/wrap-agy.sh'), /compact-hint\) intent="compact-instructions"/)
  const claudeHooks = JSON.parse(text('fixture-plugin/hooks/hooks.json')).hooks
  assert.deepEqual(claudeHooks.PreCompact.map((g) => g.hooks[0].command), ['sh "${CLAUDE_PLUGIN_ROOT}/hooks/wrap-claude.sh" compact-hint'])
  assert.ok(claudeHooks.UserPromptSubmit.some((g) => g.hooks[0].command.endsWith(' pressure-hint')))
  assert.match(text('fixture-plugin/hooks/wrap-claude.sh'), /pressure-hint\) intent="context-pressure-hint"; ifexpr=''; remaining=30000 ;;/)

  for (const [path, mode] of manifest.modes) {
    const executable = /\/agy\/(hooks\/wrap-agy\.sh|hooks\/bin\/|bin\/)/.test(path)
    if (path.includes('/agy/')) assert.equal(mode, executable ? 0o755 : 0o644, path)
  }
})

function buildFixtureTree() {
  const out = mkdtempSync(join(tmpdir(), 'mh-build-'))
  const plugins = loadFixtures()
  const manifest = buildManifest(FIXTURE_SRC, plugins)
  // materialize via the real CLI against a temp out-root
  execFileSync(process.execPath, [join(REPO, 'scripts', 'build.mjs'), '--src-root', FIXTURE_SRC, '--out-root', out], { cwd: REPO })
  return { out, manifest }
}

test('build CLI: writes tree, idempotent, --check clean, drift detected', () => {
  const { out, manifest } = buildFixtureTree()

  // idempotent rerun: no changes
  const rerun = execFileSync(
    process.execPath,
    [join(REPO, 'scripts', 'build.mjs'), '--src-root', FIXTURE_SRC, '--out-root', out],
    { cwd: REPO },
  ).toString()
  assert.match(rerun, /wrote 0, pruned 0/)

  // --check clean
  execFileSync(
    process.execPath,
    [join(REPO, 'scripts', 'build.mjs'), '--check', '--src-root', FIXTURE_SRC, '--out-root', out],
    { cwd: REPO },
  )

  // drift: hand-edit a generated file -> --check names it
  const drifted = join(out, 'fixture-plugin/skills/demo-skill/SKILL.md')
  writeFileSync(drifted, 'hand-edited\n')
  let failed = false
  try {
    execFileSync(
      process.execPath,
      [join(REPO, 'scripts', 'build.mjs'), '--check', '--src-root', FIXTURE_SRC, '--out-root', out],
      { cwd: REPO },
    )
  } catch (err) {
    failed = true
    assert.match(err.stderr.toString(), new RegExp(`drifted: fixture-plugin/skills/demo-skill/SKILL.md`))
  }
  assert.ok(failed, '--check must fail on drift')

  // missing: delete a generated file -> --check names it
  rmSync(join(out, 'fixture-plugin/hooks/wrap-claude.sh'))
  try {
    execFileSync(
      process.execPath,
      [join(REPO, 'scripts', 'build.mjs'), '--check', '--src-root', FIXTURE_SRC, '--out-root', out],
      { cwd: REPO },
    )
    assert.fail('--check must fail on missing file')
  } catch (err) {
    assert.match(err.stderr.toString(), /missing: fixture-plugin\/hooks\/wrap-claude\.sh/)
    assert.match(err.stderr.toString(), /drifted: fixture-plugin\/skills\/demo-skill\/SKILL\.md/)
  }

  // extra: stray file inside a managed subtree -> --check names it, rebuild prunes it
  mkdirSync(join(out, 'fixture-plugin/hooks/stray'), { recursive: true })
  writeFileSync(join(out, 'fixture-plugin/hooks/stray/old.sh'), 'stale\n')
  let problems = diffManifest(manifest, out, ['fixture-plugin'])
  assert.ok(problems.some((p) => p.startsWith('extra: fixture-plugin/hooks/stray/old.sh')), problems.join('\n'))
  execFileSync(
    process.execPath,
    [join(REPO, 'scripts', 'build.mjs'), '--src-root', FIXTURE_SRC, '--out-root', out],
    { cwd: REPO },
  )
  assert.ok(!existsSync(join(out, 'fixture-plugin/hooks/stray')))
  execFileSync(
    process.execPath,
    [join(REPO, 'scripts', 'build.mjs'), '--check', '--src-root', FIXTURE_SRC, '--out-root', out],
    { cwd: REPO },
  )
  rmSync(out, { recursive: true, force: true })
})

test('build CLI: agy notices print once, --check detects agy drift, rebuild prunes stale agy files', () => {
  const { out } = buildFixtureTree()
  const cli = (...args) => spawnSync(process.execPath, [join(REPO, 'scripts', 'build.mjs'), ...args, '--src-root', FIXTURE_SRC, '--out-root', out], { cwd: REPO, encoding: 'utf8' })
  const notice = 'build.mjs: agy: fixture-plugin/commands/demo-command not emitted (agy loads no commands)\n'
  for (const args of [[], ['--check']]) {
    const run = cli(...args)
    assert.equal(run.status, 0, run.stderr)
    assert.equal(run.stderr, notice)
  }

  writeFileSync(join(out, 'fixture-plugin/agy/hooks.json'), '{}\n')
  chmodSync(join(out, 'fixture-plugin/agy/hooks/wrap-agy.sh'), 0o644)
  rmSync(join(out, 'fixture-plugin/agy/agents/demo-agent.md'))
  mkdirSync(join(out, 'fixture-plugin/agy/workflows'), { recursive: true })
  writeFileSync(join(out, 'fixture-plugin/agy/workflows/stale.md'), 'stale\n')
  const check = cli('--check')
  assert.equal(check.status, 1)
  assert.equal(check.stderr.split(notice).length, 2, 'notice prints once')
  assert.match(check.stderr, /drifted: fixture-plugin\/agy\/hooks\.json/)
  assert.match(check.stderr, /mode drifted: fixture-plugin\/agy\/hooks\/wrap-agy\.sh/)
  assert.match(check.stderr, /missing: fixture-plugin\/agy\/agents\/demo-agent\.md/)
  assert.match(check.stderr, /extra: fixture-plugin\/agy\/workflows\/stale\.md/)

  assert.equal(cli().status, 0)
  assert.ok(!existsSync(join(out, 'fixture-plugin/agy/workflows')))
  assert.equal(statSync(join(out, 'fixture-plugin/agy/hooks/wrap-agy.sh')).mode & 0o777, 0o755)
  assert.equal(cli('--check').status, 0)
  rmSync(out, { recursive: true, force: true })
})

test('agy hook declarations whose matcher maps to no agy tool are dropped with a notice', (t) => {
  const { root, dir } = minimalPlugin(t, {})
  mkdirSync(join(dir, 'hooks/bin'), { recursive: true })
  writeFileSync(join(dir, 'hooks/hooks.src.yaml'), '- id: web-hint\n  intent: post-tool-hint\n  matcher: WebFetch\n- id: bash-hint\n  intent: post-tool-hint\n  matcher: Bash|WebFetch\n')
  writeFileSync(join(dir, 'hooks/bin/web-hint.sh'), '#!/bin/sh\n')
  writeFileSync(join(dir, 'hooks/bin/bash-hint.sh'), '#!/bin/sh\n')
  const manifest = buildManifest(root, [loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib'))])
  assert.deepEqual(manifest.notices, [
    'build.mjs: agy: meta-plugin/hooks/web-hint not wired (matcher "WebFetch" maps to no agy tool)',
    'build.mjs: agy: meta-plugin/hooks/bash-hint matcher "Bash|WebFetch" drops WebFetch (no agy tool)',
  ])
  assert.ok(manifest.has('meta-plugin/hooks/bin/web-hint.sh'))
  assert.ok(!manifest.has('meta-plugin/agy/hooks/bin/web-hint.sh'))
  assert.ok(manifest.has('meta-plugin/agy/hooks/bin/bash-hint.sh'))
  assert.deepEqual(JSON.parse(manifest.get('meta-plugin/agy/hooks.json'))['meta-plugin'].PostToolUse.map((g) => g.matcher), ['run_command'])
})

test('unowned plugin dirs are never touched', () => {
  const { out } = buildFixtureTree()
  mkdirSync(join(out, 'hand-maintained'), { recursive: true })
  writeFileSync(join(out, 'hand-maintained/keep-me.txt'), 'hand-maintained\n')
  execFileSync(
    process.execPath,
    [join(REPO, 'scripts', 'build.mjs'), '--src-root', FIXTURE_SRC, '--out-root', out],
    { cwd: REPO },
  )
  assert.equal(readFileSync(join(out, 'hand-maintained/keep-me.txt'), 'utf8'), 'hand-maintained\n')
  rmSync(out, { recursive: true, force: true })
})

test('cross-plugin name collisions fail naming both files', () => {
  const shared = join(FIXTURE_SRC, 'hooks', 'lib')
  const a = loadPlugin(FIXTURE_SRC, 'fixture-plugin', shared)
  // simulate a second plugin carrying the same skill name
  const b = loadPlugin(FIXTURE_SRC, 'fixture-plugin', shared)
  b.name = 'other-plugin'
  assert.throws(() => validateNamespaces([a, b]), (err) => {
    assert.ok(err instanceof BuildError)
    assert.match(err.message, /name collision: 'claude-only-skill' defined in both/)
    return true
  })
})

test('cross-plugin collisions count skills filtered by harnesses', () => {
  const shared = join(FIXTURE_SRC, 'hooks', 'lib')
  const a = loadPlugin(FIXTURE_SRC, 'fixture-plugin', shared)
  const b = loadPlugin(FIXTURE_SRC, 'fixture-plugin', shared)
  b.name = 'other-plugin'
  b.skills = b.skills.filter((s) => s.source.name === 'claude-only-skill')
  b.commands = []
  b.agents = []
  assert.throws(() => validateNamespaces([a, b]), /name collision: 'claude-only-skill' defined in both/)
})

function minimalPlugin(t, metadata) {
  const root = mkdtempSync(join(tmpdir(), 'mh-meta-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  const dir = join(root, 'meta-plugin')
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'plugin.src.json'), JSON.stringify({
    name: 'meta-plugin',
    description: 'metadata fixture',
    ...metadata,
  }))
  writeFileSync(join(dir, 'VERSION'), '1.0.0\n')
  return { root, dir }
}

test('a skill takes an agent body by name, and may share the agent name', (t) => {
  const { root, dir } = minimalPlugin(t, {})
  mkdirSync(join(dir, 'skills/role'), { recursive: true })
  mkdirSync(join(dir, 'agents'), { recursive: true })
  writeFileSync(join(dir, 'agents/role.src.md'), '---\nname: role\ndescription: fixture\n---\nRole text.\n')
  writeFileSync(join(dir, 'skills/role/SKILL.src.md'), '---\nname: role\ndescription: fixture\n---\n## Role\n\n{{AGENT_BODY:role}}\n## Next\n')
  const plugin = loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib'))
  validateNamespaces([plugin])
  const manifest = buildManifest(root, [plugin])
  for (const h of ['skills', 'opencode/skills', 'agy/skills']) {
    assert.match(manifest.get(`meta-plugin/${h}/role/SKILL.md`), /\n## Role\n\nRole text\.\n\n## Next\n$/)
  }
  assert.match(manifest.get('meta-plugin/agents/role.md'), /\nRole text\.\n$/)

  writeFileSync(join(dir, 'skills/role/SKILL.src.md'), '---\nname: role\ndescription: fixture\n---\n{{AGENT_BODY:nobody}}\n')
  assert.throws(() => loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib')), /\{\{AGENT_BODY:nobody\}\} names no agent/)
})

test('skill body overrides select one harness without shipping source files as assets', (t) => {
  const { root, dir } = minimalPlugin(t, {})
  const skill = join(dir, 'skills/demo')
  mkdirSync(skill, { recursive: true })
  writeFileSync(join(skill, 'SKILL.src.md'), '---\nname: demo\ndescription: fixture\n---\nClaude default\n')
  writeFileSync(join(skill, 'SKILL.opencode.src.md'), 'OpenCode override\n')
  writeFileSync(join(skill, 'note.txt'), 'shared asset\n')
  let manifest = buildManifest(root, [loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib'))])
  assert.match(manifest.get('meta-plugin/skills/demo/SKILL.md'), /Claude default\n$/)
  assert.match(manifest.get('meta-plugin/opencode/skills/demo/SKILL.md'), /OpenCode override\n$/)
  assert.equal([...manifest.keys()].some((path) => path.includes('.src.md')), false)
  assert.ok(manifest.has('meta-plugin/skills/demo/note.txt'))
  assert.ok(manifest.has('meta-plugin/opencode/skills/demo/note.txt'))

  const out = mkdtempSync(join(tmpdir(), 'mh-skill-override-'))
  t.after(() => rmSync(out, { recursive: true, force: true }))
  const build = (check = false) => execFileSync(process.execPath, [join(REPO, 'scripts/build.mjs'), ...(check ? ['--check'] : []), '--src-root', root, '--out-root', out])
  build()
  build(true)
  writeFileSync(join(skill, 'SKILL.opencode.src.md'), 'Updated OpenCode override\n')
  assert.throws(() => build(true), (error) => {
    assert.match(error.stderr.toString(), /drifted: meta-plugin\/opencode\/skills\/demo\/SKILL\.md/)
    return true
  })
  writeFileSync(join(skill, 'SKILL.opencode.src.md'), 'OpenCode override\n')

  writeFileSync(join(skill, 'SKILL.claude.src.md'), 'Claude override\n')
  assert.equal(loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib')).skills[0].bodies.agy, undefined)
  writeFileSync(join(skill, 'SKILL.agy.src.md'), 'Agy override\n')
  assert.throws(() => loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib')), /default body is unused when all harness overrides exist/)
  writeFileSync(join(skill, 'SKILL.src.md'), '---\nname: demo\ndescription: fixture\n---\n')
  const loaded = loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib'))
  assert.equal(loaded.skills[0].bodies.agy, 'Agy override\n')
  assert.deepEqual(loaded.skills[0].assets, ['note.txt'])
  manifest = buildManifest(root, [loaded])
  assert.match(manifest.get('meta-plugin/skills/demo/SKILL.md'), /Claude override\n$/)
  assert.match(manifest.get('meta-plugin/opencode/skills/demo/SKILL.md'), /OpenCode override\n$/)
})

test('skill override errors name the invalid source file', (t) => {
  const { root, dir } = minimalPlugin(t, {})
  const skill = join(dir, 'skills/demo')
  mkdirSync(skill, { recursive: true })
  writeFileSync(join(skill, 'SKILL.src.md'), '---\nname: demo\ndescription: fixture\n---\nDefault\n')
  const override = join(skill, 'SKILL.opencode.src.md')
  for (const [body, expected] of [
    ['--- \nname: demo\n---\nbody', /override must be body-only/],
    ['Run $ARGUMENTS', /skill body contains \$ARGUMENTS/],
  ]) {
    writeFileSync(override, body)
    assert.throws(() => loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib')), (error) => {
      assert.match(error.message, /SKILL\.opencode\.src\.md/)
      assert.match(error.message, expected)
      return true
    })
  }
})

test('agent agy overrides are body-only and must match an agent', (t) => {
  const { root, dir } = minimalPlugin(t, {})
  const agents = join(dir, 'agents')
  mkdirSync(agents, { recursive: true })
  writeFileSync(join(agents, 'demo.src.md'), '---\nname: demo\ndescription: fixture\nagy-model: pro\n---\nDefault\n')
  const load = () => loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib'))
  assert.equal(load().agents[0].bodies.agy, undefined)
  writeFileSync(join(agents, 'demo.agy.src.md'), 'Agy body\n')
  const plugin = load()
  assert.equal(plugin.agents.length, 1)
  assert.equal(plugin.agents[0].bodies.agy, 'Agy body\n')
  assert.equal(plugin.agents[0].source.agyModel, 'pro')
  assert.equal([...buildManifest(root, [plugin]).keys()].some((path) => path.includes('.src.md')), false)

  writeFileSync(join(agents, 'demo.agy.src.md'), '---\nname: demo\n---\nbody')
  assert.throws(load, /agents\/demo\.agy\.src\.md: override must be body-only/)
  rmSync(join(agents, 'demo.agy.src.md'))
  writeFileSync(join(agents, 'ghost.agy.src.md'), 'Orphan\n')
  assert.throws(load, /agents\/ghost\.agy\.src\.md: override has no matching agent ghost\.src\.md/)
})

test('agent opencode overrides replace the OpenCode body only', (t) => {
  const { root, dir } = minimalPlugin(t, {})
  const agents = join(dir, 'agents')
  mkdirSync(agents, { recursive: true })
  writeFileSync(join(agents, 'demo.src.md'), '---\nname: demo\ndescription: fixture\n---\nDefault\n')
  writeFileSync(join(agents, 'demo.opencode.src.md'), 'OpenCode body\n')
  const load = () => loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib'))
  const plugin = load()
  assert.equal(plugin.agents.length, 1)
  assert.deepEqual(plugin.agents[0].bodies, { opencode: 'OpenCode body\n' })
  const manifest = buildManifest(root, [plugin])
  assert.match(manifest.get('meta-plugin/opencode/agents/demo.md'), /\n---\nOpenCode body\n$/)
  assert.match(manifest.get('meta-plugin/agents/demo.md'), /\n---\nDefault\n$/)
  assert.match(manifest.get('meta-plugin/agy/agents/demo.md'), /\n---\nDefault\n$/)
  assert.equal([...manifest.keys()].some((path) => path.includes('.src.md')), false)

  writeFileSync(join(agents, 'demo.agy.src.md'), 'Agy body\n')
  assert.deepEqual(load().agents[0].bodies, { opencode: 'OpenCode body\n', agy: 'Agy body\n' })
  rmSync(join(agents, 'demo.agy.src.md'))

  writeFileSync(join(agents, 'demo.opencode.src.md'), '---\nname: demo\n---\nbody')
  assert.throws(load, /agents\/demo\.opencode\.src\.md: override must be body-only/)
  rmSync(join(agents, 'demo.opencode.src.md'))
  writeFileSync(join(agents, 'ghost.opencode.src.md'), 'Orphan\n')
  assert.throws(load, /agents\/ghost\.opencode\.src\.md: override has no matching agent ghost\.src\.md/)
})

test('agy/bin accepts flat regular files and rejects any other agy entry', (t) => {
  const { root, dir } = minimalPlugin(t, {})
  const load = () => loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib'))
  assert.equal(load().agyBin, null)
  const bin = join(dir, 'agy/bin')
  mkdirSync(bin, { recursive: true })
  writeFileSync(join(bin, 'b-tool'), '#!/bin/sh\n')
  writeFileSync(join(bin, 'a-tool'), '#!/bin/sh\n')
  const plugin = load()
  assert.deepEqual(plugin.agyBin, { dir: bin, files: ['a-tool', 'b-tool'] })
  const manifest = buildManifest(root, [plugin])
  assert.deepEqual([...manifest.keys()].filter((path) => path.includes('/agy/bin/')), ['meta-plugin/agy/bin/a-tool', 'meta-plugin/agy/bin/b-tool'])
  assert.equal(manifest.modes.get('meta-plugin/agy/bin/a-tool'), 0o755)

  mkdirSync(join(bin, 'nested'))
  assert.throws(load, /agy\/bin\/nested: agy\/bin\/ must be flat regular files/)
  rmSync(join(bin, 'nested'), { recursive: true })
  writeFileSync(join(dir, 'agy/stray.txt'), 'x\n')
  assert.throws(load, /agy\/stray\.txt: unexpected entry/)
  rmSync(join(dir, 'agy/stray.txt'))
  mkdirSync(join(dir, 'agy/skills'))
  assert.throws(load, /agy\/skills: unexpected entry/)
})

test('OpenCode tool metadata is normalized and omitted from Claude manifests', (t) => {
  const { root } = minimalPlugin(t, { opencodeTools: ['monitor'] })
  const plugin = loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib'))
  assert.deepEqual(plugin.opencodeTools, ['monitor'])
  assert.equal(plugin.meta.opencodeTools, undefined)
  const manifest = buildManifest(root, [plugin])
  assert.ok(manifest.has('meta-plugin/opencode/plugin.ts'), 'tool-only plugin must receive an entrypoint')
  assert.equal(JSON.parse(manifest.get('meta-plugin/.claude-plugin/plugin.json')).opencodeTools, undefined)
  assert.match(manifest.get('meta-plugin/opencode/plugin.ts'), /editor\.add\(\{\n    name: "monitor",/)
})

test('missing OpenCode tool metadata normalizes to an empty list', (t) => {
  const { root } = minimalPlugin(t, {})
  const plugin = loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib'))
  assert.deepEqual(plugin.opencodeTools, [])
  assert.equal(buildManifest(root, [plugin]).has('meta-plugin/opencode/plugin.ts'), false)
})

test('malformed, duplicate, and unknown OpenCode tool declarations fail with the source file', (t) => {
  for (const [value, pattern] of [
    ['monitor', /plugin\.src\.json: opencodeTools must be an array of strings/],
    [[1], /plugin\.src\.json: opencodeTools must be an array of strings/],
    [['monitor', 'monitor'], /plugin\.src\.json: duplicate OpenCode tool "monitor"/],
    [['unknown'], /plugin\.src\.json: unknown OpenCode tool "unknown"/],
  ]) {
    const { root } = minimalPlugin(t, { opencodeTools: value })
    assert.throws(() => loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib')), (error) => {
      assert.ok(error instanceof BuildError)
      assert.match(error.message, pattern)
      return true
    })
  }
})

test('build refuses an output root inside the canonical source tree', (t) => {
  const tmp = mkdtempSync(join(tmpdir(), 'mh-overlap-'))
  t.after(() => rmSync(tmp, { recursive: true, force: true }))
  const src = join(tmp, 'src')
  cpSync(FIXTURE_SRC, src, { recursive: true })
  assert.throws(() => execFileSync(process.execPath, [join(REPO, 'scripts/build.mjs'), '--src-root', src, '--out-root', src]), /output would overwrite canonical sources/)
  assert.ok(existsSync(join(src, 'fixture-plugin/plugin.src.json')))
  assert.ok(existsSync(join(src, 'fixture-plugin/skills/demo-skill/SKILL.src.md')))
})

test('skill harnesses select emitted trees and constrain overrides', (t) => {
  const { root, dir } = minimalPlugin(t, {})
  const skill = join(dir, 'skills/demo')
  mkdirSync(skill, { recursive: true })
  const load = () => loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib'))
  const writeSource = (extra, body = 'Default body\n') =>
    writeFileSync(join(skill, 'SKILL.src.md'), `---\nname: demo\ndescription: fixture\n${extra}---\n${body}`)
  writeFileSync(join(skill, 'note.txt'), 'shared asset\n')

  // absent: all three trees, SKILL.md before assets
  writeSource('')
  let paths = [...buildManifest(root, [load()]).keys()].filter((p) => p.includes('/demo/'))
  assert.deepEqual(paths, [
    'meta-plugin/skills/demo/SKILL.md',
    'meta-plugin/opencode/skills/demo/SKILL.md',
    'meta-plugin/agy/skills/demo/SKILL.md',
    'meta-plugin/skills/demo/note.txt',
    'meta-plugin/opencode/skills/demo/note.txt',
    'meta-plugin/agy/skills/demo/note.txt',
  ])

  // harnesses: claude emits only Claude paths, assets included
  writeSource('harnesses: claude\n')
  let manifest = buildManifest(root, [load()])
  paths = [...manifest.keys()].filter((p) => p.includes('/demo/'))
  assert.deepEqual(paths, ['meta-plugin/skills/demo/SKILL.md', 'meta-plugin/skills/demo/note.txt'])
  assert.doesNotMatch(manifest.get('meta-plugin/skills/demo/SKILL.md'), /harnesses/)
  assert.deepEqual(manifest.notices, [])

  // override for an unlisted harness fails
  writeFileSync(join(skill, 'SKILL.opencode.src.md'), 'OpenCode override\n')
  assert.throws(load, /src\/meta-plugin\/skills\/demo\/SKILL\.opencode\.src\.md: override for harness "opencode" not listed in harnesses \(unused source\)/)

  // every listed harness overridden with a non-empty default fails
  writeSource('harnesses: claude, opencode\n')
  writeFileSync(join(skill, 'SKILL.claude.src.md'), 'Claude override\n')
  assert.throws(load, /default body is unused when all harness overrides exist/)
  writeSource('harnesses: claude, opencode\n', '')
  manifest = buildManifest(root, [load()])
  assert.match(manifest.get('meta-plugin/skills/demo/SKILL.md'), /Claude override\n$/)
  assert.match(manifest.get('meta-plugin/opencode/skills/demo/SKILL.md'), /OpenCode override\n$/)
  assert.equal(manifest.has('meta-plugin/agy/skills/demo/SKILL.md'), false)
})

function binPlugin(t) {
  const { root, dir } = minimalPlugin(t, {})
  const bin = join(dir, 'bin')
  mkdirSync(bin)
  writeFileSync(join(bin, 'tool'), '#!/bin/sh\necho tool\n')
  chmodSync(join(bin, 'tool'), 0o755)
  writeFileSync(join(bin, 'manifest.txt'), 'version 1.0.0\n')
  const out = mkdtempSync(join(tmpdir(), 'mh-bin-out-'))
  t.after(() => rmSync(out, { recursive: true, force: true }))
  const cli = (...args) => spawnSync(process.execPath, [join(REPO, 'scripts', 'build.mjs'), ...args, '--src-root', root, '--out-root', out], { cwd: REPO, encoding: 'utf8' })
  const load = () => loadPlugin(root, 'meta-plugin', join(root, 'hooks/lib'))
  return { root, dir, bin, out, cli, load }
}

test('bin files emitted to claude and agy trees with modes', (t) => {
  const { root, out, cli, load } = binPlugin(t)
  const manifest = buildManifest(root, [load()])
  for (const tree of ['bin', 'agy/bin']) {
    assert.equal(manifest.get(`meta-plugin/${tree}/tool`).toString(), '#!/bin/sh\necho tool\n')
    assert.equal(manifest.modes.get(`meta-plugin/${tree}/tool`), 0o755)
    assert.equal(manifest.modes.get(`meta-plugin/${tree}/manifest.txt`), 0o644)
  }
  assert.equal(cli().status, 0)
  for (const tree of ['bin', 'agy/bin']) {
    assert.equal(readFileSync(join(out, `meta-plugin/${tree}/manifest.txt`), 'utf8'), 'version 1.0.0\n')
    assert.equal(statSync(join(out, `meta-plugin/${tree}/tool`)).mode & 0o777, 0o755)
    assert.equal(statSync(join(out, `meta-plugin/${tree}/manifest.txt`)).mode & 0o777, 0o644)
  }
  assert.equal(cli('--check').status, 0)
})

test('--check reports missing, drifted, mode drifted and extra bin files', (t) => {
  const { out, cli } = binPlugin(t)
  assert.equal(cli().status, 0)
  rmSync(join(out, 'meta-plugin/bin/manifest.txt'))
  writeFileSync(join(out, 'meta-plugin/agy/bin/manifest.txt'), 'hand-edited\n')
  chmodSync(join(out, 'meta-plugin/agy/bin/tool'), 0o644)
  writeFileSync(join(out, 'meta-plugin/bin/stale'), 'stale\n')
  const check = cli('--check')
  assert.equal(check.status, 1)
  assert.match(check.stderr, /missing: meta-plugin\/bin\/manifest\.txt/)
  assert.match(check.stderr, /drifted: meta-plugin\/agy\/bin\/manifest\.txt/)
  assert.match(check.stderr, /mode drifted: meta-plugin\/agy\/bin\/tool/)
  assert.match(check.stderr, /extra: meta-plugin\/bin\/stale/)
  assert.equal(cli().status, 0)
  assert.equal(cli('--check').status, 0)
})

test('removed bin source is pruned', (t) => {
  const { bin, out, cli } = binPlugin(t)
  assert.equal(cli().status, 0)
  rmSync(join(bin, 'tool'))
  assert.equal(cli().status, 0)
  assert.ok(!existsSync(join(out, 'meta-plugin/bin/tool')))
  assert.ok(!existsSync(join(out, 'meta-plugin/agy/bin/tool')))
  rmSync(bin, { recursive: true })
  assert.equal(cli().status, 0)
  assert.ok(!existsSync(join(out, 'meta-plugin/bin')))
  assert.ok(!existsSync(join(out, 'meta-plugin/agy/bin')))
  assert.equal(cli('--check').status, 0)
})

test('bin dir entry and symlink refused', (t) => {
  const { dir, bin, load } = binPlugin(t)
  mkdirSync(join(bin, 'nested'))
  assert.throws(load, /src\/meta-plugin\/bin\/nested: bin\/ must be flat regular files/)
  rmSync(join(bin, 'nested'), { recursive: true })
  symlinkSync('tool', join(bin, 'link'))
  assert.throws(load, /src\/meta-plugin\/bin\/link: bin\/ must be flat regular files/)
  rmSync(join(bin, 'link'))
  const real = join(dir, 'real-bin')
  rmSync(bin, { recursive: true })
  mkdirSync(real)
  symlinkSync(real, bin)
  assert.throws(load, /src\/meta-plugin\/bin: must be a directory/)
})

test('bin name colliding with agy/bin refused', (t) => {
  const { dir, load } = binPlugin(t)
  mkdirSync(join(dir, 'agy/bin'), { recursive: true })
  writeFileSync(join(dir, 'agy/bin/tool'), '#!/bin/sh\n')
  assert.throws(load, /src\/meta-plugin\/bin\/tool: also in src\/meta-plugin\/agy\/bin\//)
})

test('plugin without bin/ output unchanged', () => {
  const plugins = loadFixtures()
  assert.equal(plugins[0].bin, null)
  const manifest = buildManifest(FIXTURE_SRC, plugins)
  assert.ok(![...manifest.keys()].some((path) => path.startsWith('fixture-plugin/bin/')))
})

test('pernix ships the coordinator templates/ for every harness byte-identical (p119 Q5)', () => {
  const src = join(REPO, 'src')
  const plugin = loadPlugin(src, 'pernix', join(src, 'hooks', 'lib'))
  const manifest = buildManifest(src, [plugin])
  const names = ['design.md', 'requirements.md', 'tasks.md', 'test-cases.md']
  for (const tree of ['pernix/skills', 'pernix/opencode/skills', 'pernix/agy/skills']) {
    const dir = `${tree}/pernix-coordinator/templates/`
    assert.deepEqual([...manifest.keys()].filter((p) => p.startsWith(dir)).sort(), names.map((n) => dir + n), tree)
    for (const n of names) {
      const want = readFileSync(join(src, 'pernix/skills/pernix-coordinator/templates', n))
      assert.ok(Buffer.from(manifest.get(dir + n)).equals(want), dir + n)
      assert.ok(readFileSync(join(REPO, dir + n)).equals(want), `committed ${dir + n}`)
    }
  }
})
