import { test } from 'node:test'
import assert from 'node:assert/strict'
import { spawn, spawnSync } from 'node:child_process'
import { chmodSync, cpSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, readlinkSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { createHash } from 'node:crypto'
import { isolatedEnv } from '../helpers/isolated-env.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const fakeAgy = join(root, 'tests/helpers/fake-agy.sh')
// PATH entries holding a real agy are dropped so tests pick fake or no agy explicitly.
const hasAgy = (dir) => { try { return lstatSync(join(dir, 'agy')).isFile() || lstatSync(join(dir, 'agy')).isSymbolicLink() } catch { return false } }
const basePath = process.env.PATH.split(':').filter((dir) => dir && !hasAgy(dir)).join(':')
function run(command, args, options = {}) {
  const result = spawnSync(command, args, { encoding: 'utf8', timeout: 30000, ...options })
  assert.equal(result.status, 0, `${command} ${args.join(' ')}\n${result.stdout}\n${result.stderr}`)
  return result
}
function snapshot(dir) {
  if (!existsSync(dir)) return {}
  const files = {}
  function walk(base, prefix = '') {
    for (const name of readdirSync(base).sort()) {
      const path = join(base, name)
      const key = prefix + name
      const stat = lstatSync(path)
      if (stat.isSymbolicLink()) files[key] = readlinkSync(path)
      else if (stat.isDirectory()) walk(path, key + '/')
      else files[key] = readFileSync(path).toString('base64')
    }
  }
  walk(dir)
  return files
}
// PATH without any real opencode, so each test's fixture bin decides whether
// the installer links OpenCode assets.
function pathWithoutOpencode(temp, path) {
  const shadow = join(temp, 'path-without-opencode')
  mkdirSync(shadow)
  const dirs = []
  for (const dir of path.split(':').filter(Boolean)) {
    if (!existsSync(join(dir, 'opencode'))) { dirs.push(dir); continue }
    for (const name of readdirSync(dir)) {
      if (name !== 'opencode' && !existsSync(join(shadow, name))) symlinkSync(join(dir, name), join(shadow, name))
    }
    if (!dirs.includes(shadow)) dirs.push(shadow)
  }
  return dirs.join(':')
}
function setup(t, { agy = 'fake' } = {}) {
  const temp = mkdtempSync(join(tmpdir(), 'multi-harness-install-'))
  t.after(() => {
    spawnSync('chmod', ['-R', 'u+w', temp])
    rmSync(temp, { recursive: true, force: true })
  })
  const repo = join(temp, 'upstream repo')
  const home = join(temp, 'home')
  const config = join(temp, 'config/opencode')
  const bin = join(temp, 'bin')
  const claudeLog = join(temp, 'claude.log')
  mkdirSync(repo)
  mkdirSync(home)
  mkdirSync(bin)
  writeFileSync(join(bin, 'claude'), '#!/bin/sh\nprintf \'%s\\n\' "$*" >> "$CLAUDE_LOG"\n')
  chmodSync(join(bin, 'claude'), 0o755)
  // Fake opencode answers --version with the given first line (2.x by default).
  const fakeOpencode = (version) => {
    writeFileSync(join(bin, 'opencode'), `#!/bin/sh\n[ "$1" = --version ] && printf '%s\\n' '${version}'\nexit 0\n`)
    chmodSync(join(bin, 'opencode'), 0o755)
  }
  fakeOpencode('opencode v2.2.4')
  symlinkSync(process.execPath, join(bin, 'node'))
  if (agy === 'fake') symlinkSync(fakeAgy, join(bin, 'agy'))
  const agyLog = join(temp, 'agy.log')
  const env = isolatedEnv(temp, { HOME: home, XDG_CONFIG_HOME: join(temp, 'config'), MULTI_HARNESS_REPO_URL: repo, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null', PATH: `${bin}:${pathWithoutOpencode(temp, basePath)}`, CLAUDE_LOG: claudeLog, FAKE_AGY_LOG: agyLog, AGY_CLI_DISABLE_AUTO_UPDATE: 'true' })
  cpSync(join(root, 'scripts'), join(repo, 'scripts'), { recursive: true })
  cpSync(join(root, 'tests/fixtures/src'), join(repo, 'src'), { recursive: true })
  mkdirSync(join(repo, '.claude-plugin'))
  writeFileSync(join(repo, '.claude-plugin/marketplace.json'), '{"name":"fixture-marketplace"}\n')
  run(process.execPath, [join(repo, 'scripts/build.mjs')])
  const git = (...args) => run('git', ['-C', repo, ...args], { env })
  git('init', '-b', 'main')
  const commit = () => {
    git('add', '.')
    git('-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid', '-c', 'commit.gpgsign=false', '-c', 'maintenance.auto=false', 'commit', '-m', 'fixture')
  }
  commit()
  git('tag', 'v0.1.0')
  const install = (...args) => spawnSync('sh', [join(root, 'scripts/install.sh'), ...args], { cwd: home, env, encoding: 'utf8', timeout: 30000 })
  const success = (...args) => {
    const result = install(...args)
    assert.equal(result.status, 0, result.stdout + result.stderr)
    return result
  }
  const cache = () => {
    mkdirSync(join(home, '.claude/plugins'), { recursive: true })
    writeFileSync(join(home, '.claude/plugins/known_marketplaces.json'), JSON.stringify({ fixture: { source: { source: 'directory', path: repo }, installLocation: repo, lastUpdated: '2026-01-01T00:00:00.000Z' } }))
  }
  const agyCalls = () => existsSync(agyLog) ? readFileSync(agyLog, 'utf8').trim().split('\n').filter((line) => !line.startsWith('plugin list')) : []
  const removeOpencode = () => rmSync(join(bin, 'opencode'))
  return { temp, repo, home, config, claudeLog, removeOpencode, fakeOpencode, env, git, commit, install, success, cache, agyCalls }
}

test('downloaded and streamed installers ignore unrelated Git remotes and keep clone links usable', (t) => {
  const f = setup(t)
  const unrelated = join(f.temp, 'unrelated')
  mkdirSync(join(unrelated, 'scripts'), { recursive: true })
  const downloaded = join(unrelated, 'scripts/install.sh')
  run('curl', ['-fsSL', pathToFileURL(join(root, 'scripts/install.sh')).href, '-o', downloaded])
  run('git', ['-C', unrelated, 'init', '-b', 'main'], { env: f.env })
  run('git', ['-C', unrelated, 'remote', 'add', 'origin', 'https://example.invalid/unrelated.git'], { env: f.env })
  f.cache()
  const registry = join(f.home, '.claude/plugins/known_marketplaces.json')
  writeFileSync(registry, JSON.stringify({ fixture: {
    source: { repo: 'https://github.com/Pernix-Labs/pernix-marketplace.git' },
    installLocation: f.repo,
  } }))

  const result = spawnSync('sh', [downloaded, '--plugin', 'fixture-plugin'], {
    cwd: f.home,
    env: { ...f.env, MULTI_HARNESS_REPO_URL: '' },
    encoding: 'utf8',
    timeout: 30000,
  })
  assert.equal(result.status, 0, result.stdout + result.stderr)
  assert.match(result.stdout, /mode: Claude marketplace cache/)
  assert.ok(lstatSync(join(f.config, 'skills/demo-skill/SKILL.md')).isSymbolicLink())

  const installUrl = pathToFileURL(join(root, 'scripts/install.sh')).href
  const streamed = spawnSync('sh', ['-c', 'curl -fsSL "$INSTALL_URL" | sh -s -- --plugin fixture-plugin'], {
    cwd: join(unrelated, 'scripts'),
    env: { ...f.env, INSTALL_URL: installUrl, MULTI_HARNESS_REPO_URL: '' },
    encoding: 'utf8',
    timeout: 30000,
  })
  assert.equal(streamed.status, 0, streamed.stdout + streamed.stderr)
  assert.match(streamed.stdout, /mode: Claude marketplace cache/)

  const checkout = join(f.temp, 'persistent checkout')
  const clone = spawnSync('sh', ['-c', 'curl -fsSL "$INSTALL_URL" | sh -s -- --dir "$CHECKOUT" --plugin fixture-plugin'], {
    cwd: join(unrelated, 'scripts'),
    env: { ...f.env, INSTALL_URL: installUrl, CHECKOUT: checkout },
    encoding: 'utf8',
    timeout: 30000,
  })
  assert.equal(clone.status, 0, clone.stdout + clone.stderr)
  rmSync(downloaded)
  assert.equal(realpathSync(join(f.config, 'skills/demo-skill/SKILL.md')),
    join(realpathSync(checkout), 'fixture-plugin/opencode/skills/demo-skill/SKILL.md'))
})

test('clone install: fresh path with spaces, rerun, tag/branch/latest, dirty and missing ref aborts', (t) => {
  const f = setup(t)
  const checkout = join(f.temp, 'writable checkout')
  f.success('--dir', checkout)
  const initial = snapshot(f.config)
  assert.ok(Object.keys(initial).includes('skills/demo-skill/SKILL.md'))
  f.success('--dir', checkout)
  assert.deepEqual(snapshot(f.config), initial)
  f.git('checkout', '-b', 'feature')
  writeFileSync(join(f.repo, 'src/fixture-plugin/VERSION'), '0.2.0\n')
  run(process.execPath, [join(f.repo, 'scripts/build.mjs')])
  f.commit()
  f.success('--dir', checkout, '--branch', 'feature')
  assert.equal(readFileSync(join(checkout, 'src/fixture-plugin/VERSION'), 'utf8'), '0.2.0\n')
  // The remote default is main, even while the writable checkout is detached at feature.
  f.git('checkout', 'main')
  f.success('--dir', checkout, '--latest')
  assert.equal(readFileSync(join(checkout, 'src/fixture-plugin/VERSION'), 'utf8'), '0.1.0\n')
  f.success('--dir', checkout, '--tag', 'v0.1.0')
  const head = run('git', ['-C', checkout, 'rev-parse', 'HEAD'], { env: f.env }).stdout
  const bad = f.install('--dir', checkout, '--branch', 'does-not-exist')
  assert.notEqual(bad.status, 0)
  assert.equal(run('git', ['-C', checkout, 'rev-parse', 'HEAD'], { env: f.env }).stdout, head)
  writeFileSync(join(checkout, 'user-work.txt'), 'preserve this\n')
  const dirty = f.install('--dir', checkout)
  assert.notEqual(dirty.status, 0)
  assert.match(dirty.stderr, /dirty/)
  assert.deepEqual(snapshot(f.config), initial)
})

test('cache install: read-only reuse, ref warning, stale link pruning, plugin filter and reroot', (t) => {
  const f = setup(t)
  f.cache()
  // Cache mode must never execute this deliberately broken builder.
  writeFileSync(join(f.repo, 'scripts/build.mjs'), 'throw new Error("cache build must never run")\n')
  const before = snapshot(f.repo)
  const result = f.success('--tag', 'irrelevant', '--plugin', 'fixture-plugin')
  assert.match(result.stderr, /ignoring --tag/)
  assert.deepEqual(snapshot(f.repo), before)
  const links = snapshot(f.config)
  f.success()
  assert.deepEqual(snapshot(f.config), links)
  rmSync(join(f.repo, 'fixture-plugin/opencode/skills/demo-skill/assets/note.txt'))
  f.success()
  assert.equal(existsSync(join(f.config, 'skills/demo-skill/assets/note.txt')), false)
  assert.equal(Object.hasOwn(JSON.parse(readFileSync(join(f.config, '.multi-harness-links.json'))), 'skills/demo-skill/assets/note.txt'), false)
  assert.notEqual(f.install('--plugin', 'missing').status, 0)
  assert.notEqual(f.install('--branch', 'one', '--tag', 'two').status, 0)
})

test('plugin without OpenCode assets installs in Claude and agy and links nothing', (t) => {
  const f = setup(t)
  const source = join(f.repo, 'src/bare-plugin')
  mkdirSync(source, { recursive: true })
  writeFileSync(join(source, 'plugin.src.json'), JSON.stringify({ name: 'bare-plugin', description: 'No OpenCode assets' }))
  writeFileSync(join(source, 'VERSION'), '0.1.0\n')
  run(process.execPath, [join(f.repo, 'scripts/build.mjs')])
  assert.equal(existsSync(join(f.repo, 'bare-plugin/opencode')), false)
  f.commit()
  f.cache()
  const result = f.success('--plugin', 'bare-plugin')
  assert.match(readFileSync(f.claudeLog, 'utf8'), /plugin install bare-plugin@fixture --scope user/)
  assert.match(result.stdout, /Linked 0 files into .*; removed 0 stale links/)
  assert.match(result.stdout, /Installed agy plugins: bare-plugin 0\.1\.0/)
  assert.ok(existsSync(join(agyStore(f, 'bare-plugin'), 'plugin.json')))
})

test('installer links a tools-only plugin through the single generated entrypoint', (t) => {
  const f = setup(t)
  const source = join(f.repo, 'src/tool-only-plugin')
  mkdirSync(source, { recursive: true })
  writeFileSync(join(source, 'plugin.src.json'), JSON.stringify({
    name: 'tool-only-plugin',
    description: 'OpenCode tool-only installer fixture',
    opencodeTools: ['monitor'],
  }))
  writeFileSync(join(source, 'VERSION'), '0.1.0\n')
  run(process.execPath, [join(f.repo, 'scripts/build.mjs')])
  f.commit()
  f.cache()

  f.success('--plugin', 'tool-only-plugin')
  const entrypoint = join(f.config, 'plugins/tool-only-plugin.ts')
  const target = join(realpathSync(f.repo), 'tool-only-plugin/opencode/plugin.ts')
  assert.ok(lstatSync(entrypoint).isSymbolicLink())
  assert.equal(readlinkSync(entrypoint), target)
  assert.deepEqual(readdirSync(join(f.config, 'plugins')), ['tool-only-plugin.ts'])
  assert.deepEqual(JSON.parse(readFileSync(join(f.config, '.multi-harness-links.json')))['plugins/tool-only-plugin.ts'], {
    plugin: 'tool-only-plugin',
    target,
  })
  const before = snapshot(f.config)
  f.success('--plugin', 'tool-only-plugin')
  assert.deepEqual(snapshot(f.config), before)
})

test('Claude CLI installs the marketplace and selected plugins before cache reuse', (t) => {
  const f = setup(t)
  f.cache()
  f.removeOpencode()
  const result = f.success('--plugin', 'fixture-plugin')
  assert.match(result.stdout, /Installing Claude marketplace/)
  assert.deepEqual(readFileSync(f.claudeLog, 'utf8').trim().split('\n'), [
    'plugin marketplace add Pernix-Labs/pernix-marketplace',
    'plugin install fixture-plugin@fixture --scope user',
  ])
  assert.equal(existsSync(f.config), false)
})

test('installer preflights user files, asset collisions, and plugin-module collisions before writing links', (t) => {
  for (const path of ['agents/demo-agent.md', 'skills/demo-skill/assets/note.txt', 'plugins/fixture-plugin.ts']) {
    const f = setup(t)
    f.cache()
    const dest = join(f.config, path)
    mkdirSync(join(dest, '..'), { recursive: true })
    writeFileSync(dest, 'user-owned\n')
    const before = snapshot(f.config)
    const result = f.install()
    assert.notEqual(result.status, 0)
    assert.match(result.stderr, /collision/)
    assert.deepEqual(snapshot(f.config), before)
  }
})

test('installer rejects symlinked destination parents and overlapping plugin names', (t) => {
  const f = setup(t)
  f.cache()
  mkdirSync(f.config, { recursive: true })
  symlinkSync(join(f.repo, 'fixture-plugin/opencode/skills'), join(f.config, 'skills'))
  const before = snapshot(f.repo)
  assert.notEqual(f.install().status, 0)
  assert.deepEqual(snapshot(f.repo), before)
  rmSync(join(f.config, 'skills'))
  cpSync(join(f.repo, 'src/fixture-plugin'), join(f.repo, 'src/other-plugin'), { recursive: true })
  cpSync(join(f.repo, 'fixture-plugin'), join(f.repo, 'other-plugin'), { recursive: true })
  const result = f.install()
  assert.notEqual(result.status, 0)
  assert.match(result.stderr, /name collision/)
  assert.deepEqual(snapshot(f.config), {})
})

test('installer skips OpenCode linking without opencode on PATH but still validates selection', (t) => {
  const f = setup(t)
  f.cache()
  f.removeOpencode()
  const result = f.success()
  assert.match(result.stdout, /^opencode: not found, skipping$/m)
  assert.doesNotMatch(result.stdout, /opencode debug config/)
  assert.match(result.stdout, /claude plugin validate/)
  assert.equal(existsSync(f.config), false)
  assert.match(f.install('--plugin', 'missing').stderr, /unknown or not-migrated plugin: missing/)
  const clone = f.install('--dir', join(f.temp, 'checkout'), '--plugin', 'missing')
  assert.notEqual(clone.status, 0)
  assert.match(clone.stderr, /unknown or not-migrated plugin: missing/)
  assert.equal(existsSync(f.config), false)
})

test('installer skips OpenCode below 2.x without touching links or ledger, links 2.x and unparsable versions', (t) => {
  const f = setup(t)
  f.cache()
  const ledgerPath = join(f.config, '.multi-harness-links.json')
  f.fakeOpencode('1.18.31')
  const fresh = f.success('--plugin', 'fixture-plugin')
  assert.match(fresh.stdout, /^opencode: 1\.18\.31 unsupported \(OpenCode 2\.x required\), skipping$/m)
  assert.doesNotMatch(fresh.stdout, /opencode: not found/)
  assert.doesNotMatch(fresh.stdout, /opencode debug config/)
  assert.equal(existsSync(ledgerPath), false)
  assert.equal(existsSync(f.config), false)
  assert.match(fresh.stdout, /Installed agy plugins: fixture-plugin/)

  f.fakeOpencode('0.0.0-dev')
  const dev = f.success('--plugin', 'fixture-plugin')
  assert.match(dev.stdout, /^opencode: 0\.0\.0-dev unsupported \(OpenCode 2\.x required\), skipping$/m)
  assert.doesNotMatch(dev.stderr, /linking anyway/)
  assert.equal(existsSync(ledgerPath), false)
  assert.equal(existsSync(f.config), false)

  f.fakeOpencode('opencode v2.2.4')
  const linked = f.success('--plugin', 'fixture-plugin')
  assert.match(linked.stdout, /^Linked \d+ files into /m)
  assert.match(linked.stdout, /^  opencode debug config$/m)
  assert.doesNotMatch(linked.stdout, /opencode plugin list/)
  assert.equal(linked.stderr.includes('opencode'), false, linked.stderr)
  assert.ok(Object.keys(JSON.parse(readFileSync(ledgerPath, 'utf8'))).length > 0)
  assert.equal(readlinkSync(join(f.config, 'plugins/fixture-plugin.ts')), join(realpathSync(f.repo), 'fixture-plugin/opencode/plugin.ts'))
  assert.equal(existsSync(join(f.config, 'node_modules')), false)
  assert.equal(existsSync(join(f.config, 'package.json')), false)

  // A user-changed managed link would fail the 2.x collision check; 1.x must not look.
  const before = snapshot(f.config)
  rmSync(join(f.config, 'plugins/fixture-plugin.ts'))
  symlinkSync('/nonexistent', join(f.config, 'plugins/fixture-plugin.ts'))
  const changed = snapshot(f.config)
  assert.notDeepEqual(changed, before)
  f.fakeOpencode('1.18.31')
  const skipped = f.success('--plugin', 'fixture-plugin')
  assert.match(skipped.stdout, /^opencode: 1\.18\.31 unsupported \(OpenCode 2\.x required\), skipping$/m)
  assert.deepEqual(snapshot(f.config), changed)

  rmSync(join(f.config, 'plugins/fixture-plugin.ts'))
  f.fakeOpencode('dev build')
  const unparsable = f.success('--plugin', 'fixture-plugin')
  assert.match(unparsable.stderr, /cannot parse opencode version: dev build; linking anyway/)
  assert.match(unparsable.stdout, /^Linked \d+ files into /m)
  assert.match(unparsable.stdout, /^  opencode debug config$/m)
  assert.equal(readlinkSync(join(f.config, 'plugins/fixture-plugin.ts')), join(realpathSync(f.repo), 'fixture-plugin/opencode/plugin.ts'))
})

test('--check-tools reports opencode version and warns below 2.0.0 or unparsable', (t) => {
  const f = setup(t)
  const check = () => spawnSync('sh', [join(root, 'scripts/install.sh'), '--check-tools'], { env: f.env, encoding: 'utf8' })
  for (const [line, shown] of [['opencode v2.2.4', 'v2.2.4'], ['2.0.0', '2.0.0']]) {
    f.fakeOpencode(line)
    const current = check()
    assert.equal(current.status, 0, current.stderr)
    assert.match(current.stdout, new RegExp(`^opencode ${shown.replaceAll('.', '\\.')}$`, 'm'))
    assert.equal(current.stderr, '')
  }
  for (const version of ['1.18.31', 'v0.9.0', '0.0.0-dev']) {
    f.fakeOpencode(version)
    const old = check()
    assert.equal(old.status, 0)
    assert.match(old.stdout, new RegExp(`^opencode ${version.replaceAll('.', '\\.')}$`, 'm'))
    assert.match(old.stderr, new RegExp(`opencode ${version.replaceAll('.', '\\.')} is older than 2\\.0\\.0`))
  }
  f.fakeOpencode('dev build')
  const unparsable = check()
  assert.equal(unparsable.status, 0)
  assert.match(unparsable.stdout, /^opencode dev build$/m)
  assert.match(unparsable.stderr, /cannot parse opencode version: dev build/)
  f.removeOpencode()
  const none = check()
  assert.equal(none.status, 0)
  assert.match(none.stdout, /^opencode: not found$/m)
})

const agyStore = (f, name = '') => join(f.home, '.gemini/config/plugins', name)
const agyLedgerPath = (f, marketplace = 'fixture-marketplace') => join(f.home, `.gemini/config/.multi-harness-agy.${marketplace}.json`)
const agyLedger = (f, marketplace) => JSON.parse(readFileSync(agyLedgerPath(f, marketplace), 'utf8'))
const agyLock = (f) => join(f.home, '.gemini/config/.multi-harness-agy.lock')
// Independent implementation of the installer hash: sorted relpath\0x\0bytes, x = owner exec bit.
function agyHash(dir) {
  const files = []
  const walk = (base, prefix) => {
    for (const name of readdirSync(base)) {
      const path = join(base, name)
      if (lstatSync(path).isDirectory()) walk(path, prefix + name + '/')
      else files.push([prefix + name, path])
    }
  }
  walk(dir, '')
  files.sort((a, b) => a[0] < b[0] ? -1 : 1)
  const hash = createHash('sha256')
  for (const [rel, path] of files) hash.update(`${rel}\0${lstatSync(path).mode & 0o100 ? 1 : 0}\0`).update(readFileSync(path))
  return `sha256:${hash.digest('hex')}`
}
function addPlugin(f, name, version = '0.1.0') {
  const source = join(f.repo, 'src', name)
  mkdirSync(source, { recursive: true })
  writeFileSync(join(source, 'plugin.src.json'), JSON.stringify({ name, description: `${name} installer fixture`, opencodeTools: ['monitor'] }))
  writeFileSync(join(source, 'VERSION'), `${version}\n`)
  run(process.execPath, [join(f.repo, 'scripts/build.mjs')])
  f.commit()
}
const agyInstall = (f, tree) => run(fakeAgy, ['plugin', 'install', tree], { env: { ...f.env, FAKE_AGY_LOG: '' } })

test('agy absent: one-line notice, exit 0, nothing written under ~/.gemini', (t) => {
  const f = setup(t, { agy: 'none' })
  f.cache()
  const result = f.success('--plugin', 'fixture-plugin')
  assert.match(result.stdout, /^agy: not found, skipping$/m)
  assert.doesNotMatch(result.stdout, /agy plugin list --json/)
  assert.equal(existsSync(join(f.home, '.gemini')), false)
})

test('agy first install, no-op re-run from read-only source, changed tree reinstall', (t) => {
  const f = setup(t)
  f.cache()
  const tree = join(f.repo, 'fixture-plugin/agy')
  run('chmod', ['-R', 'a-w', tree])
  const first = f.success()
  assert.match(first.stdout, /^Installed agy plugins: fixture-plugin 0\.1\.0/m)
  assert.match(first.stdout, /^ {2}agy plugin list --json$/m)
  assert.deepEqual(f.agyCalls(), [`plugin install ${tree}`])
  assert.equal(lstatSync(join(agyStore(f, 'fixture-plugin'), 'hooks/wrap-agy.sh')).mode & 0o777, 0o755)
  const hash = agyHash(tree)
  assert.equal(agyHash(agyStore(f, 'fixture-plugin')), hash)
  assert.deepEqual(agyLedger(f), { plugins: { 'fixture-plugin': { hash } } })
  assert.equal(existsSync(agyLock(f)), false)

  const before = snapshot(f.repo)
  f.success()
  assert.deepEqual(f.agyCalls(), [`plugin install ${tree}`])
  assert.deepEqual(agyLedger(f), { plugins: { 'fixture-plugin': { hash } } })
  assert.deepEqual(snapshot(f.repo), before)

  run('chmod', ['-R', 'u+w', tree])
  writeFileSync(join(tree, 'skills/demo-skill/assets/note.txt'), 'changed\n')
  f.success()
  assert.equal(f.agyCalls().length, 2)
  assert.equal(readFileSync(join(agyStore(f, 'fixture-plugin'), 'skills/demo-skill/assets/note.txt'), 'utf8'), 'changed\n')
  assert.equal(agyLedger(f).plugins['fixture-plugin'].hash, agyHash(tree))
  // Exec bit alone changes the hash.
  chmodSync(join(tree, 'skills/demo-skill/assets/note.txt'), 0o755)
  f.success()
  assert.equal(f.agyCalls().length, 3)
})

test('agy --plugin filter installs only selected plugins and keeps others registered', (t) => {
  const f = setup(t)
  addPlugin(f, 'second-plugin')
  f.cache()
  f.success()
  const ledger = agyLedger(f)
  assert.deepEqual(Object.keys(ledger.plugins).sort(), ['fixture-plugin', 'second-plugin'])
  for (const name of ['fixture-plugin', 'second-plugin']) writeFileSync(join(f.repo, name, 'agy/extra.txt'), 'new\n')
  const result = f.success('--plugin', 'fixture-plugin')
  assert.match(result.stdout, /^Installed agy plugins: fixture-plugin 0\.1\.0 /m)
  assert.equal(existsSync(join(agyStore(f, 'fixture-plugin'), 'extra.txt')), true)
  assert.equal(existsSync(join(agyStore(f, 'second-plugin'), 'extra.txt')), false)
  assert.deepEqual(agyLedger(f).plugins['second-plugin'], ledger.plugins['second-plugin'])
})

test('agy foreign or user-modified store copy is a conflict before any agy write', (t) => {
  const f = setup(t)
  f.cache()
  const foreign = join(f.temp, 'foreign')
  mkdirSync(foreign)
  writeFileSync(join(foreign, 'plugin.json'), '{"name":"fixture-plugin"}\n')
  agyInstall(f, foreign)
  const result = f.install()
  assert.notEqual(result.status, 0)
  assert.match(result.stderr, /conflict[\s\S]*fixture-plugin: store copy not installed by install\.sh/)
  assert.deepEqual(f.agyCalls(), [])
  assert.deepEqual(readdirSync(agyStore(f, 'fixture-plugin')), ['plugin.json'])
  assert.equal(existsSync(agyLedgerPath(f)), false)
  assert.equal(existsSync(agyLock(f)), false)

  run(fakeAgy, ['plugin', 'uninstall', 'fixture-plugin'], { env: f.env })
  f.success()
  writeFileSync(join(agyStore(f, 'fixture-plugin'), 'plugin.json'), '{"name":"fixture-plugin","user":true}\n')
  writeFileSync(join(f.repo, 'fixture-plugin/agy/extra.txt'), 'new\n')
  const calls = f.agyCalls().length
  const changed = f.install()
  assert.notEqual(changed.status, 0)
  assert.match(changed.stderr, /fixture-plugin: store copy changed by user/)
  assert.equal(f.agyCalls().length, calls)
  assert.match(readFileSync(join(agyStore(f, 'fixture-plugin'), 'plugin.json'), 'utf8'), /"user":true/)
})

test('agy store copy equal to built tree but unledgered is adopted without reinstall', (t) => {
  const f = setup(t)
  f.cache()
  const tree = join(f.repo, 'fixture-plugin/agy')
  agyInstall(f, tree)
  f.success()
  assert.deepEqual(f.agyCalls(), [])
  assert.deepEqual(agyLedger(f), { plugins: { 'fixture-plugin': { hash: agyHash(tree) } } })
})

test('agy stale ledger hash with store equal to built tree is rewritten, not a conflict', (t) => {
  const f = setup(t)
  f.cache()
  const tree = join(f.repo, 'fixture-plugin/agy')
  f.success()
  const ledgerPath = agyLedgerPath(f)
  writeFileSync(ledgerPath, JSON.stringify({ plugins: { 'fixture-plugin': { hash: 'sha256:stale' } } }))
  f.success()
  assert.deepEqual(f.agyCalls(), [`plugin install ${tree}`])
  assert.deepEqual(agyLedger(f), { plugins: { 'fixture-plugin': { hash: agyHash(tree) } } })
})

test('agy tree missing at the ref: unledgered plugin is skipped, ledgered plugin fails', (t) => {
  const f = setup(t)
  f.cache()
  rmSync(join(f.repo, 'fixture-plugin/agy'), { recursive: true })
  const skipped = f.success()
  assert.match(skipped.stderr, /fixture-plugin: no generated agy tree at this ref, skipping/)
  assert.doesNotMatch(skipped.stdout, /Installed agy plugins/)
  assert.deepEqual(f.agyCalls(), [])
  assert.equal(existsSync(agyStore(f, 'fixture-plugin')), false)
  assert.deepEqual(agyLedger(f), { plugins: {} })

  writeFileSync(agyLedgerPath(f), JSON.stringify({ plugins: { 'fixture-plugin': { hash: 'sha256:owned' } } }))
  const owned = f.install()
  assert.notEqual(owned.status, 0)
  assert.match(owned.stderr, /missing generated agy tree/)
})

test('agy plugin removed upstream is uninstalled with its empty plugin_data; user-changed copy is kept', (t) => {
  const f = setup(t)
  addPlugin(f, 'second-plugin')
  addPlugin(f, 'third-plugin')
  f.cache()
  f.success()
  mkdirSync(join(f.home, '.gemini/config/plugin_data/second-plugin'), { recursive: true })
  writeFileSync(join(agyStore(f, 'third-plugin'), 'user.txt'), 'mine\n')
  for (const name of ['second-plugin', 'third-plugin']) {
    rmSync(join(f.repo, 'src', name), { recursive: true })
    rmSync(join(f.repo, name), { recursive: true })
  }
  const result = f.success('--plugin', 'fixture-plugin')
  assert.match(result.stderr, /third-plugin: removed upstream but store copy changed by user/)
  assert.ok(f.agyCalls().includes('plugin uninstall second-plugin'))
  assert.ok(!f.agyCalls().includes('plugin uninstall third-plugin'))
  assert.deepEqual(readdirSync(agyStore(f)).sort(), ['fixture-plugin', 'third-plugin'])
  assert.equal(existsSync(join(f.home, '.gemini/config/plugin_data/second-plugin')), false)
  assert.deepEqual(Object.keys(agyLedger(f).plugins).sort(), ['fixture-plugin', 'third-plugin'])
})

test('agy ledger is per marketplace: a second marketplace never removes the first one\'s plugins', (t) => {
  const f = setup(t)
  f.cache()
  // Both fixtures carry the same OpenCode skill names; this test covers agy only.
  f.removeOpencode()
  const tree = join(f.repo, 'fixture-plugin/agy')
  // A legacy shared ledger from earlier installers: this checkout's entry moves, the other marketplace's stays.
  agyInstall(f, tree)
  const legacyPath = join(f.home, '.gemini/config/.multi-harness-agy.json')
  writeFileSync(legacyPath, JSON.stringify({ plugins: { 'fixture-plugin': { hash: agyHash(tree) }, 'other-plugin': { hash: 'sha256:other' } } }))
  f.success()
  assert.deepEqual(f.agyCalls(), [])
  assert.deepEqual(agyLedger(f), { plugins: { 'fixture-plugin': { hash: agyHash(tree) } } })
  assert.deepEqual(JSON.parse(readFileSync(legacyPath, 'utf8')), { plugins: { 'other-plugin': { hash: 'sha256:other' } } })

  // A second marketplace, a copy of the same installer, in the same HOME and agy store.
  const other = join(f.temp, 'other repo')
  cpSync(join(root, 'scripts'), join(other, 'scripts'), { recursive: true })
  cpSync(join(root, 'tests/fixtures/src/hooks'), join(other, 'src/hooks'), { recursive: true })
  cpSync(join(root, 'tests/fixtures/src/fixture-plugin'), join(other, 'src/other-plugin'), { recursive: true })
  writeFileSync(join(other, 'src/other-plugin/plugin.src.json'), readFileSync(join(other, 'src/other-plugin/plugin.src.json'), 'utf8').replaceAll('fixture-plugin', 'other-plugin'))
  mkdirSync(join(other, '.claude-plugin'))
  writeFileSync(join(other, '.claude-plugin/marketplace.json'), '{"name":"other-marketplace"}\n')
  run(process.execPath, [join(other, 'scripts/build.mjs')])
  const registry = join(f.home, '.claude/plugins/known_marketplaces.json')
  writeFileSync(registry, JSON.stringify({ ...JSON.parse(readFileSync(registry, 'utf8')), other: { source: { source: 'directory', path: other }, installLocation: other } }))
  const installOther = () => spawnSync('sh', [join(root, 'scripts/install.sh')], { cwd: f.home, env: { ...f.env, MULTI_HARNESS_REPO_URL: other }, encoding: 'utf8', timeout: 30000 })

  const second = installOther()
  assert.equal(second.status, 0, second.stdout + second.stderr)
  assert.match(second.stdout, /^Installed agy plugins: other-plugin 0\.1\.0 \(updated 1, removed 0\)$/m)
  assert.deepEqual(readdirSync(agyStore(f)).sort(), ['fixture-plugin', 'other-plugin'])
  assert.deepEqual(Object.keys(agyLedger(f, 'other-marketplace').plugins), ['other-plugin'])
  assert.equal(existsSync(legacyPath), false)

  const again = f.success()
  assert.match(again.stdout, /\(updated 0, removed 0\)/)
  assert.ok(!f.agyCalls().some((call) => call.startsWith('plugin uninstall')))
  assert.deepEqual(readdirSync(agyStore(f)).sort(), ['fixture-plugin', 'other-plugin'])
  assert.deepEqual(Object.keys(agyLedger(f).plugins), ['fixture-plugin'])
})

test('agy lock: live holder aborts before writes, stale holder is reclaimed', (t) => {
  const f = setup(t)
  f.cache()
  mkdirSync(agyLock(f), { recursive: true })
  writeFileSync(join(agyLock(f), 'pid'), `${process.pid}\n`)
  const held = f.install()
  assert.notEqual(held.status, 0)
  assert.match(held.stderr, /another install\.sh is updating agy/)
  assert.equal(existsSync(agyStore(f)), false)
  assert.equal(readFileSync(join(agyLock(f), 'pid'), 'utf8'), `${process.pid}\n`)

  const dead = spawnSync('sh', ['-c', 'exit 0']).pid
  writeFileSync(join(agyLock(f), 'pid'), `${dead}\n`)
  f.success()
  assert.equal(existsSync(join(agyStore(f, 'fixture-plugin'), 'plugin.json')), true)
  assert.equal(existsSync(agyLock(f)), false)
})

test('agy lock: lock dir without a pid or with an empty pid is reclaimed', (t) => {
  const f = setup(t)
  f.cache()
  mkdirSync(join(agyLock(f), 'leftover'), { recursive: true })
  f.success()
  assert.equal(existsSync(join(agyStore(f, 'fixture-plugin'), 'plugin.json')), true)
  assert.equal(existsSync(agyLock(f)), false)

  rmSync(agyStore(f), { recursive: true })
  rmSync(agyLedgerPath(f))
  mkdirSync(agyLock(f))
  writeFileSync(join(agyLock(f), 'pid'), '')
  f.success()
  assert.equal(existsSync(join(agyStore(f, 'fixture-plugin'), 'plugin.json')), true)
  assert.equal(existsSync(agyLock(f)), false)
})

test('agy lock: no temp or stale lock siblings remain after install', (t) => {
  const f = setup(t)
  f.cache()
  mkdirSync(agyLock(f), { recursive: true })
  writeFileSync(join(agyLock(f), 'pid'), `${spawnSync('sh', ['-c', 'exit 0']).pid}\n`)
  f.success()
  const config = join(f.home, '.gemini/config')
  assert.deepEqual(readdirSync(config).filter((name) => name.endsWith('.tmp') || name.endsWith('.stale')), [])
  assert.equal(existsSync(agyLock(f)), false)
})

test('agy lock: concurrent installers never overlap agy calls', async (t) => {
  const f = setup(t)
  f.cache()
  // Every agy call logs enter and exit with its pid around a short sleep.
  const bin = join(f.temp, 'bin')
  const log = join(f.temp, 'agy-sections.log')
  rmSync(join(bin, 'agy'))
  writeFileSync(join(bin, 'agy'), `#!/bin/sh\nprintf 'enter %s\\n' "$$" >> "$SECTION_LOG"\nsleep 0.2\n"$FAKE_AGY" "$@"\nstatus=$?\nprintf 'exit %s\\n' "$$" >> "$SECTION_LOG"\nexit $status\n`)
  chmodSync(join(bin, 'agy'), 0o755)
  const env = { ...f.env, SECTION_LOG: log, FAKE_AGY: fakeAgy }
  const once = () => new Promise((resolve) => {
    const child = spawn('sh', [join(root, 'scripts/install.sh')], { cwd: f.home, env })
    let output = ''
    child.stdout.on('data', (chunk) => { output += chunk })
    child.stderr.on('data', (chunk) => { output += chunk })
    child.on('close', (status) => resolve({ status, output }))
  })
  const results = await Promise.all(Array.from({ length: 4 }, once))
  for (const { status, output } of results) {
    if (status === 0) continue
    assert.match(output, /another install\.sh is updating agy/, output)
    assert.ok(output.includes(agyLock(f)), output)
  }
  assert.ok(results.some(({ status }) => status === 0))
  let inside = null
  for (const line of readFileSync(log, 'utf8').trim().split('\n')) {
    const [event, pid] = line.split(' ')
    if (event === 'enter') { assert.equal(inside, null, `agy ${pid} entered while ${inside} was inside`); inside = pid }
    else { assert.equal(inside, pid); inside = null }
  }
  assert.equal(inside, null)
  assert.equal(existsSync(agyLock(f)), false)
  assert.equal(existsSync(join(agyStore(f, 'fixture-plugin'), 'plugin.json')), true)
})

test('opencode absent, agy present: OpenCode skipped, agy plugins still installed', (t) => {
  const f = setup(t)
  f.cache()
  f.removeOpencode()
  const result = f.success('--plugin', 'fixture-plugin')
  assert.match(result.stdout, /^opencode: not found, skipping$/m)
  assert.doesNotMatch(result.stdout, /opencode debug config/)
  assert.equal(existsSync(f.config), false)
  assert.match(result.stdout, /Installed agy plugins: fixture-plugin/)
  assert.match(result.stdout, /agy plugin list --json/)
  assert.match(result.stdout, /^Restart agy to load the installed assets\.$/m)
  assert.equal(agyLedger(f).plugins['fixture-plugin'].hash, agyHash(join(f.repo, 'fixture-plugin/agy')))
})

test('--check-tools reports agy version and warns below 1.4.4', (t) => {
  const f = setup(t)
  const check = (env) => spawnSync('sh', [join(root, 'scripts/install.sh'), '--check-tools'], { env: { ...f.env, ...env }, encoding: 'utf8' })
  const current = check({ FAKE_AGY_VERSION: '1.4.10' })
  assert.equal(current.status, 0, current.stderr)
  assert.match(current.stdout, /^agy 1\.4\.10$/m)
  assert.equal(current.stderr, '')
  for (const version of ['1.4.3', '1.3.9', '0.9.0']) {
    const old = check({ FAKE_AGY_VERSION: version })
    assert.equal(old.status, 0)
    assert.match(old.stderr, new RegExp(`agy ${version.replaceAll('.', '\\.')} is older than 1\\.4\\.4`))
  }
  assert.equal(check({ FAKE_AGY_VERSION: '1.4.7' }).stderr, '')
  const absent = setup(t, { agy: 'none' })
  const none = spawnSync('sh', [join(root, 'scripts/install.sh'), '--check-tools'], { env: absent.env, encoding: 'utf8' })
  assert.equal(none.status, 0)
  assert.match(none.stdout, /^agy: not found$/m)
})

test('--no-link is rejected as an unknown argument', (t) => {
  const f = setup(t)
  const result = f.install('--no-link')
  assert.notEqual(result.status, 0)
  assert.match(result.stderr, /unknown argument: --no-link/)
})
