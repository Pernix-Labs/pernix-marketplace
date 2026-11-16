import assert from 'node:assert/strict'
import { mkdirSync, mkdtempSync, realpathSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { isAbsolute, join, relative, resolve } from 'node:path'

// Inherited variables that point a spawned CLI at the human's live profile,
// credentials, Orca session, or repository. Tests set what they need explicitly.
const LIVE_PREFIXES = ['CLAUDE', 'ANTHROPIC_', 'ORCA_', 'OPENCODE_', 'XDG_', 'AGY_', 'ANTIGRAVITY_', 'GEMINI_', 'GOOGLE_', 'MULTI_HARNESS_']
const LIVE_KEYS = ['PWD', 'OLDPWD', 'HISTFILE', 'GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE', 'GIT_OBJECT_DIRECTORY', 'GIT_ALTERNATE_OBJECT_DIRECTORIES', 'GIT_COMMON_DIR', 'GIT_NAMESPACE', 'GIT_CONFIG', 'GIT_CONFIG_GLOBAL', 'GIT_CONFIG_SYSTEM']
// Absolute paths in these must stay inside the scratch dir.
const PATH_GUARDED = (key) => key === 'HOME' || key === 'PWD' || /^(CLAUDE|ORCA_|OPENCODE_|XDG_|ANTIGRAVITY_|GIT_)/.test(key)

export const isLivePointer = (key) => LIVE_KEYS.includes(key) || LIVE_PREFIXES.some((prefix) => key.startsWith(prefix))

const inside = (scratch, value) => {
  for (const base of new Set([resolve(scratch), safeRealpath(scratch)])) {
    const rel = relative(base, resolve(value))
    if (rel === '' || (!rel.startsWith('..') && !isAbsolute(rel))) return true
  }
  return false
}
function safeRealpath(path) {
  try { return realpathSync(path) } catch { return resolve(path) }
}

// Child env for a test with a scratch dir: inherits only non-profile variables
// from `base`, then applies `overrides` (undefined deletes). HOME defaults to
// <scratch>/home and is created. Throws when the result still points outside the scratch dir.
export function isolatedEnv(scratch, overrides = {}, base = process.env) {
  const env = {}
  for (const [key, value] of Object.entries(base)) if (!isLivePointer(key)) env[key] = value
  Object.assign(env, { HOME: join(scratch, 'home'), AGY_CLI_DISABLE_AUTO_UPDATE: 'true' }, overrides)
  for (const [key, value] of Object.entries(env)) if (value === undefined) delete env[key]
  assertIsolatedEnv(env, scratch, Object.keys(overrides))
  if (!('HOME' in overrides)) mkdirSync(env.HOME, { recursive: true })
  return env
}

// Fails when `env` carries an inherited ORCA_* variable, or HOME, PWD,
// CLAUDE_CONFIG_DIR, ORCA_*, OPENCODE_*, XDG_* or a git location outside `scratch`.
export function assertIsolatedEnv(env, scratch, explicit = []) {
  const leaks = []
  for (const [key, value] of Object.entries(env)) {
    if (key.startsWith('ORCA_') && !explicit.includes(key)) leaks.push(`${key} inherited`)
    else if (PATH_GUARDED(key) && isAbsolute(value) && value !== '/dev/null' && !inside(scratch, value)) leaks.push(`${key}=${value}`)
  }
  if (!env.HOME) leaks.push('HOME unset')
  assert.deepEqual(leaks, [], `test env points outside scratch ${scratch}: ${leaks.join(', ')}`)
}

// Scratch dir removed when the test ends.
export function scratchDir(t, prefix = 'multi-harness-scratch-') {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), prefix)))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  return dir
}

// Scratch dir removed after `fn` returns, for module-level probes outside a test.
export function withScratch(fn, prefix = 'multi-harness-probe-') {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), prefix)))
  try { return fn(dir) } finally { rmSync(dir, { recursive: true, force: true }) }
}
