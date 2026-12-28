import { test } from 'node:test'
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

// Line-structural checks: the repo has no YAML parser and adds none (design "Testing Strategy").
const REPO = fileURLToPath(new URL('../../', import.meta.url))
const WORKFLOW = '.github/workflows/release.yml'
const text = readFileSync(join(REPO, WORKFLOW), 'utf8')
const lines = text.split('\n')

// Built from parts so this file never holds the literals it scans for.
const OLD_HOST = ['pernix' + '-releases', 'PERNIX_RELEASES' + '_TOKEN']
const URL_PATH = '/releases/' + 'download/'
// A secret reference in dot or bracket form: secrets.X, secrets['X'], secrets["X"].
const SECRET = /\bsecrets\s*[.[]/
const ALLOWED = [
  'actions/checkout',
  'actions/upload-artifact',
  'actions/download-artifact',
  'pnpm/action-setup',
  'actions/setup-node',
]

// Files this spec adds (tasks.md Files lists); ones a later task has not landed yet are skipped.
const SPEC_FILES = [
  '.github/workflows/release.yml',
  'tests/unit/release-workflow.test.mjs',
  'xtask/src/release.rs',
  'xtask/tests/cli.rs',
  'tests/fixtures/release/manifest.txt',
  'src/pernix/bin/manifest.txt',
  'src/pernix/bin/pernix-bootstrap',
  'src/pernix/bin/pernix-bootstrap.ps1',
  'src/pernix/hooks/bin/bootstrap.sh',
  'src/pernix/hooks/bin/pernix-bin.sh',
  'tests/integration/bootstrap.test.mjs',
  'tests/integration/bootstrap-ps1.test.ps1',
  'pernix/bin/manifest.txt',
  'pernix/agy/bin/manifest.txt',
  'pernix/bin/pernix-bootstrap',
  'pernix/agy/bin/pernix-bootstrap',
  'pernix/bin/pernix-bootstrap.ps1',
  'pernix/agy/bin/pernix-bootstrap.ps1',
  'pernix/hooks/bin/bootstrap.sh',
  'pernix/hooks/bin/pernix-bin.sh',
  'pernix/agy/hooks/bin/bootstrap.sh',
  'pernix/agy/hooks/bin/pernix-bin.sh',
  'src/pernix/hooks/hooks.src.yaml',
  'pernix/hooks/hooks.json',
  'pernix/hooks/wrap-claude.sh',
  'pernix/opencode/plugin.ts',
  'pernix/agy/hooks.json',
  'pernix/agy/hooks/wrap-agy.sh',
  'docs/specs/2026-11-26-release-bootstrap/ci-evidence.md',
  'docs/test-cases/product/MT-REL-1-first-tag.md',
]

const indent = (l) => l.length - l.trimStart().length

// Top-level key -> its block lines (excluding the key line).
function block(key) {
  const i = lines.findIndex((l) => l === `${key}:` || l.startsWith(`${key}: `))
  assert.ok(i >= 0, `top-level ${key} missing`)
  const out = []
  for (let j = i + 1; j < lines.length && (lines[j] === '' || indent(lines[j]) > 0); j++) out.push(lines[j])
  return { head: lines[i], body: out }
}

// Job name -> its lines, from the jobs block (jobs at indent 2).
function jobs() {
  const out = new Map()
  let cur = null
  for (const l of block('jobs').body) {
    const m = /^ {2}([A-Za-z0-9_-]+):\s*$/.exec(l)
    if (m) out.set((cur = m[1]), [])
    else if (cur) out.get(cur).push(l)
  }
  return out
}

// Every `run:` command, folding `run: |` blocks; `src` limits the scan to those lines.
function runs(src = lines) {
  const out = []
  for (let i = 0; i < src.length; i++) {
    const m = /^(\s*)(?:- )?run:\s*(.*)$/.exec(src[i])
    if (!m || m[2] === '') continue // `defaults: run:` mapping, not a command
    if (m[2] === '|' || m[2] === '>') {
      const base = indent(src[i])
      for (let j = i + 1; j < src.length && (src[j] === '' || indent(src[j]) > base); j++) {
        if (src[j].trim()) out.push(src[j].trim())
      }
    } else out.push(m[2])
  }
  return out
}

test('tag push is the only trigger', () => {
  const on = block('on')
  assert.equal(on.head, 'on:')
  assert.deepEqual(
    on.body.filter((l) => l.trim()),
    ['  push:', "    tags: ['v[0-9]+.[0-9]+.[0-9]+']"],
  )
  for (const t of ['pull_request', 'schedule', 'workflow_dispatch', 'branches:']) {
    assert.ok(!text.includes(t), `found ${t}`)
  }
})

test('uses pinned to the allowed actions', () => {
  const uses = lines.filter((l) => /^\s*(- )?uses:/.test(l))
  assert.ok(uses.length > 0)
  const seen = new Set()
  for (const l of uses) {
    const m = /^\s*(?:- )?uses: ([^@\s]+)@([0-9a-f]{40}) # v\d+\.\d+\.\d+$/.exec(l)
    assert.ok(m, `not pinned: ${l.trim()}`)
    assert.ok(ALLOWED.includes(m[1]), `action not allowed: ${m[1]}`)
    seen.add(m[1])
  }
  assert.deepEqual([...seen].sort(), [...ALLOWED].sort())
})

test('every job has timeout-minutes', () => {
  const js = jobs()
  assert.deepEqual([...js.keys()], ['tag', 'web', 'build', 'assemble', 'publish'])
  for (const [name, body] of js) {
    assert.ok(
      body.some((l) => /^ {4}timeout-minutes: \d+$/.test(l)),
      `${name} lacks timeout-minutes`,
    )
  }
})

test('top level contents: read, publish exactly contents: write, one GITHUB_TOKEN', () => {
  // Top level stays read; only publish widens to contents: write (ruling 2026-11-30).
  const p = lines.filter((l) => /^\s*permissions:/.test(l))
  assert.deepEqual(p, ['permissions:', '    permissions:'])
  assert.deepEqual(block('permissions').body.filter((l) => l.trim()), ['  contents: read'])
  const pub = jobs().get('publish')
  const at = pub.indexOf('    permissions:')
  assert.ok(at >= 0, 'publish lacks permissions')
  // The block runs until the next non-blank line at job-key indent; blank lines do not end it.
  const end = pub.findIndex((l, i) => i > at && l.trim() && indent(l) <= 4)
  const perms = pub.slice(at + 1, end < 0 ? undefined : end).filter((l) => l.trim())
  assert.deepEqual(perms, ['      contents: write'], 'publish permissions must be exactly contents: write')
  // The built-in token appears once, as GH_TOKEN on the gh release step.
  const tok = lines.filter((l) => SECRET.test(l))
  assert.deepEqual(tok.map((l) => l.trim()), ['GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}'])
  const i = lines.indexOf(tok[0])
  assert.ok(lines[i - 1].trim() === 'env:' && lines[i - 2].includes('run: gh release create '))
  assert.ok(lines[i - 2].includes('--repo "$RELEASE_REPO"'))
  // The tag exists when the run starts: attach to it, never create or move one.
  assert.ok(lines[i - 2].includes(' --verify-tag '))
  assert.ok(!lines[i - 2].includes('--target'))
})

test('no PERNIX_LIVE_SVC', () => {
  assert.ok(!text.includes('PERNIX_LIVE_SVC'))
})

test('every cargo run is cargo xtask', () => {
  const rest = [...jobs()].filter(([n]) => n !== 'web').flatMap(([, b]) => b)
  const cargo = runs().filter((r) => /\bcargo\b/.test(r))
  assert.ok(cargo.length >= 4)
  for (const r of cargo) {
    assert.match(r, /^(for t in \$\{\{ matrix\.targets \}\}; do )?cargo xtask (tag-check|dist|sums|manifest) /, r)
  }
  for (const cmd of ['tag-check', 'dist', 'sums', 'manifest']) {
    assert.ok(cargo.some((r) => r.includes(`cargo xtask ${cmd} `)), `missing ${cmd}`)
  }
  // Exception (embed-web R7.6): only the web job may run pnpm, exactly these two commands.
  assert.deepEqual(runs(jobs().get('web')), ['pnpm --dir web install --frozen-lockfile', 'pnpm --dir web run build'])
  for (const r of runs(rest)) assert.doesNotMatch(r, /\b(node|npm|npx|pnpm)\b/, r)
  // Anything else outside web is toolchain setup or the gh release step.
  for (const r of runs(rest).filter((r) => !/\bcargo\b/.test(r))) {
    assert.match(r, /^(rustup toolchain install|rustup target add \$\{\{ matrix\.targets \}\}|gh release create )/, r)
  }
})

test('url_base_single_place', () => {
  const files = execFileSync('git', ['ls-files', '-z'], { cwd: REPO, encoding: 'utf8' })
    .split('\0')
    .filter(Boolean)
  // Specs and other docs record the decision; the rule covers source, script and workflow files (R1.10).
  const hits = []
  const old = []
  for (const f of files) {
    if (f.startsWith('docs/') || f.endsWith('/manifest.txt') || f === 'manifest.txt') continue
    const p = join(REPO, f)
    if (!existsSync(p)) continue
    const lns = readFileSync(p, 'utf8').split('\n')
    lns.forEach((l, n) => {
      if (l.includes(URL_PATH)) hits.push(`${f}:${n + 1}`)
      if (OLD_HOST.some((o) => l.includes(o))) old.push(`${f}:${n + 1}: ${l.trim()}`)
    })
  }
  // Releases live on this repo (ruling 2026-11-30): the host is the one RELEASE_REPO env line.
  assert.deepEqual(old, [])
  assert.ok(lines.includes('  RELEASE_REPO: ${{ github.repository }}'))
  const base = lines.findIndex((l) => l.includes(`--url-base "https://github.com/$RELEASE_REPO${URL_PATH}$GITHUB_REF_NAME"`))
  assert.deepEqual(hits, [`${WORKFLOW}:${base + 1}`])
})

test('no_private_literals', () => {
  const bad = [/\/Users\//, /C:\\Users\\[A-Za-z]/, new RegExp('gh' + 'p_'), new RegExp('github' + '_pat_')]
  for (const f of SPEC_FILES) {
    const p = join(REPO, f)
    if (!existsSync(p)) continue
    const body = readFileSync(p, 'utf8')
    for (const re of bad) assert.ok(!re.test(body), `${f} matches ${re}`)
  }
})

test('bootstrap_scan ps1', () => {
  const f = 'src/pernix/bin/pernix-bootstrap.ps1'
  const code = readFileSync(join(REPO, f), 'utf8').split('\n').map((l) => l.replace(/^\s*#.*$/, '')).join('\n')
  for (const bad of [/\biex\b/i, /Invoke-Expression/i, /RunAs/i, /Set-ExecutionPolicy/i, /\bsudo\b/i]) {
    assert.doesNotMatch(code, bad, `${f} names ${bad}`)
  }
})

// Job name -> its `needs:` value.
const needs = (body) => body.find((l) => /^ {4}needs: /.test(l))?.trim().slice('needs: '.length)

test('token only in a job without checkout or cargo', () => {
  const holders = [...jobs()].filter(([, body]) => body.some((l) => SECRET.test(l)))
  assert.deepEqual(holders.map(([n]) => n), ['publish'])
  const body = holders[0][1].join('\n')
  for (const bad of ['actions/checkout', 'cargo', 'rustup']) assert.ok(!body.includes(bad), `publish names ${bad}`)
})

test('web job holds no secret and no cargo', () => {
  const body = jobs().get('web').join('\n')
  for (const bad of ['secrets.', 'cargo', 'permissions:']) assert.ok(!body.includes(bad), `web names ${bad}`)
})

test('checkout never persists credentials', () => {
  const at = lines.flatMap((l, i) => (/uses: actions\/checkout@/.test(l) ? [i] : []))
  assert.ok(at.length > 0)
  for (const i of at) {
    assert.deepEqual([lines[i + 1].trim(), lines[i + 2].trim()], ['with:', 'persist-credentials: false'], `checkout at line ${i + 1}`)
  }
})

test('build matrix is exactly the six R1.3 targets, both Apple targets in one macOS job', () => {
  // DR1 runner map; one Apple job needs one Mac (it_5b3cd43645).
  const want = {
    'apple-darwin': ['aarch64-apple-darwin x86_64-apple-darwin', 'macos-15'],
    'x86_64-pc-windows-msvc': ['x86_64-pc-windows-msvc', 'windows-2025'],
    'aarch64-pc-windows-msvc': ['aarch64-pc-windows-msvc', 'windows-2025'],
    'x86_64-unknown-linux-musl': ['x86_64-unknown-linux-musl', 'ubuntu-24.04'],
    'aarch64-unknown-linux-musl': ['aarch64-unknown-linux-musl', 'ubuntu-24.04'],
  }
  const rows = jobs().get('build').filter((l) => /^\s*- \{ /.test(l))
  const got = rows
    .map((l) => /^\s*- \{ name: (\S+), targets: ([a-z0-9_ -]+), os: (\S+) \}$/.exec(l))
    .map((m) => (assert.ok(m), [m[1], [m[2], m[3]]]))
  assert.equal(got.length, 5)
  assert.deepEqual(Object.fromEntries(got), want)
  assert.equal(got.filter(([, [, os]]) => os.startsWith('macos')).length, 1)
  assert.ok(jobs().get('build').includes('          name: dist-${{ matrix.name }}'))
})

test('publish needs every build via assemble', () => {
  const js = jobs()
  assert.equal(needs(js.get('web')), 'tag')
  assert.equal(needs(js.get('build')), '[tag, web]')
  assert.equal(needs(js.get('assemble')), 'build')
  assert.equal(needs(js.get('publish')), 'assemble')
  assert.ok(js.get('build').some((l) => l.trim() === 'fail-fast: true'))
})

test('build downloads web-dist before xtask dist', () => {
  const b = jobs().get('build')
  const name = b.findIndex((l) => l.trim() === 'name: web-dist')
  const dist = b.findIndex((l) => /^\s*- run: for t in \$\{\{ matrix\.targets \}\}; do cargo xtask dist /.test(l))
  assert.ok(name > 0 && dist > name, 'web-dist download missing or after dist')
  assert.match(b[name - 2], /uses: actions\/download-artifact@/)
  assert.equal(b[name + 1].trim(), 'path: web/dist')
})

// Released binaries name their tag; `option_env!("PERNIX_BUILD")` falls back to "dev" (local builds only).
test('xtask dist sets PERNIX_BUILD to the tag', () => {
  const b = jobs().get('build')
  const dist = b.findIndex((l) => /^\s*- run: for t in \$\{\{ matrix\.targets \}\}; do cargo xtask dist /.test(l))
  assert.ok(dist > 0)
  assert.equal(b[dist + 1].trim(), 'env:')
  assert.match(b[dist + 2].trim(), /^PERNIX_BUILD: \$\{\{ github\.ref_name \}\}( #.*)?$/)
})
