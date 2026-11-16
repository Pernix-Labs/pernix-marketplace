import { test } from 'node:test'
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const REPO = fileURLToPath(new URL('../../', import.meta.url))
const GOLDEN = join(REPO, 'tests', 'fixtures', 'golden')

// Frozen pre-context-pressure output (Req 1.5).
const FILES = [
  'hooks/hooks.json',
  'hooks/wrap-claude.sh',
  'opencode/plugin.ts',
  'agy/hooks.json',
  'agy/hooks/wrap-agy.sh',
]

test('golden plugin emits byte-identical hook artifacts', () => {
  const out = mkdtempSync(join(tmpdir(), 'golden-'))
  try {
    execFileSync(
      process.execPath,
      [join(REPO, 'scripts', 'build.mjs'), '--src-root', join(GOLDEN, 'src'), '--out-root', out],
      { stdio: 'pipe' },
    )
    for (const rel of FILES) {
      const actual = readFileSync(join(out, 'golden-plugin', rel))
      const expected = readFileSync(join(GOLDEN, 'expected', rel))
      assert.ok(actual.equals(expected), `${rel} differs from golden`)
    }
  } finally {
    rmSync(out, { recursive: true, force: true })
  }
})
