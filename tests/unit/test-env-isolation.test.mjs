import { test } from 'node:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { assertIsolatedEnv, isolatedEnv, scratchDir } from '../helpers/isolated-env.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const LIVE = {
  CLAUDE_CONFIG_DIR: '/live/claude-profile',
  CLAUDE_CODE_PLUGIN_DIRS: '/live/orca/agent-view',
  CLAUDECODE: '1',
  ANTHROPIC_API_KEY: 'live-key',
  ORCA_TERMINAL_HANDLE: 'decoy',
  ORCA_USER_DATA_PATH: '/live/orca',
  OPENCODE_CONFIG: '/live/opencode.json',
  OPENCODE_CONFIG_DIR: '/live/opencode',
  XDG_CONFIG_HOME: '/live/config',
  XDG_STATE_HOME: '/live/state',
  GIT_DIR: '/live/repo/.git',
  ANTIGRAVITY_CONVERSATION_ID: 'live-conversation',
  GEMINI_API_KEY: 'live-key',
  MULTI_HARNESS_REPO_URL: '/live/checkout',
  HISTFILE: '/live/.zsh_history',
}

function childEnv(env, cwd) {
  const result = spawnSync(process.execPath, ['-e', 'process.stdout.write(JSON.stringify(process.env))'], { cwd, env, encoding: 'utf8' })
  assert.equal(result.status, 0, result.stderr)
  return JSON.parse(result.stdout)
}

test('spawned test env drops live-profile pointers inherited from the parent', (t) => {
  const scratch = scratchDir(t)
  const seen = childEnv(isolatedEnv(scratch, {}, { PATH: process.env.PATH, KEEP: 'yes', ...LIVE }), scratch)
  for (const key of Object.keys(LIVE)) assert.equal(seen[key], undefined, `${key} leaked into the child`)
  assert.equal(seen.KEEP, 'yes')
  assert.equal(seen.HOME, join(scratch, 'home'))
  assertIsolatedEnv(seen, scratch)
})

test('spawned test env from this process carries no CLAUDE_CONFIG_DIR or ORCA_* outside scratch', (t) => {
  const scratch = scratchDir(t)
  const seen = childEnv(isolatedEnv(scratch), scratch)
  assert.equal(seen.CLAUDE_CONFIG_DIR, undefined)
  assert.deepEqual(Object.keys(seen).filter((key) => key.startsWith('ORCA_')), [])
  assertIsolatedEnv(seen, scratch)
})

test('explicit scratch pointers are kept and outside pointers are rejected', (t) => {
  const scratch = scratchDir(t)
  const env = isolatedEnv(scratch, { CLAUDE_CONFIG_DIR: join(scratch, 'home/.claude'), XDG_CONFIG_HOME: join(scratch, 'config'), ORCA_FOREMAN_PERMISSION_MODE: 'ask' })
  assert.equal(env.CLAUDE_CONFIG_DIR, join(scratch, 'home/.claude'))
  assert.equal(env.ORCA_FOREMAN_PERMISSION_MODE, 'ask')
  for (const overrides of [{ CLAUDE_CONFIG_DIR: '/live/claude-profile' }, { HOME: '/live/home' }, { XDG_CONFIG_HOME: '/live/config' }, { ORCA_USER_DATA_PATH: '/live/orca' }]) {
    assert.throws(() => isolatedEnv(scratch, overrides), /points outside scratch/, JSON.stringify(overrides))
  }
  assert.throws(() => assertIsolatedEnv({ HOME: join(scratch, 'home'), ORCA_TERMINAL_HANDLE: 'decoy' }, scratch), /ORCA_TERMINAL_HANDLE inherited/)
  assert.throws(() => assertIsolatedEnv({ HOME: join(scratch, 'home'), CLAUDE_CONFIG_DIR: '/live/claude-profile' }, scratch), /CLAUDE_CONFIG_DIR=/)
})

test('integration and e2e tests never hand a spawned process the parent env', () => {
  const offenders = []
  for (const suite of ['integration', 'e2e'].filter((s) => existsSync(join(root, 'tests', s)))) {
    for (const name of readdirSync(join(root, 'tests', suite)).filter((n) => n.endsWith('.test.mjs'))) {
      const source = readFileSync(join(root, 'tests', suite, name), 'utf8')
      if (/\.\.\.process\.env\b/.test(source)) offenders.push(`tests/${suite}/${name}: spreads process.env`)
      for (const call of source.match(/spawn(?:Sync)?\((?:'(?:claude|opencode|agy)'|[^,\n]*install\.sh)[^\n]*/g) ?? []) {
        if (!/\benv\b/.test(call)) offenders.push(`tests/${suite}/${name}: ${call.slice(0, 80)}`)
      }
    }
  }
  assert.deepEqual(offenders, [], 'build child envs with isolatedEnv() from tests/helpers/isolated-env.mjs')
})
