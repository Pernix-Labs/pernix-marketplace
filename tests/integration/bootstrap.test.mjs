import { test } from 'node:test'
import assert from 'node:assert/strict'
import { spawn, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { chmodSync, copyFileSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { isolatedEnv, scratchDir } from '../helpers/isolated-env.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const BOOT = join(root, 'src/pernix/bin/pernix-bootstrap')
const HOOK = join(root, 'src/pernix/hooks/bin/bootstrap.sh')
const PERNIX_BIN_HOOK = join(root, 'src/pernix/hooks/bin/pernix-bin.sh')
const T = 'x86_64-unknown-linux-musl'
const isRoot = process.getuid?.() === 0

const stubPernixd = (v) => `#!/bin/sh
[ "$1" = --version ] || exit 2
case "\${STUB_HANG:-}" in '') ;; child) sleep 4 ;; *) exec sleep 30 ;; esac
echo "pernixd ${v}"
`
const stubPernix = (v) => `#!/bin/sh
printf '%s\\n' "$*" >> "$STUB_LOG"
[ "\${STUB_EXIT:-0}" = 0 ] || { echo "stub install failed"; exit "$STUB_EXIT"; }
case " $* " in *" --respect-uninstall "*) [ -f "$STUB_DATA/uninstalled" ] && { echo "skipped: uninstalled by the user"; exit 0; } ;; esac
rm -f "$STUB_DATA/uninstalled"
mkdir -p "$STUB_BIN" "$STUB_DATA"
cp "$4"/* "$STUB_BIN"/
echo '{"enabled":true}' > "$STUB_DATA/service.json"
`
const sha = (b) => createHash('sha256').update(b).digest('hex')
const exe = (t) => (t.endsWith('-windows-msvc') ? '.exe' : '')
const assetsFor = (v, t = T) => ({
  pernix: { name: `pernix-${v}-${t}${exe(t)}`, bytes: Buffer.from(stubPernix(v)) },
  pernixd: { name: `pernixd-${v}-${t}${exe(t)}`, bytes: Buffer.from(stubPernixd(v)) },
})

async function server(t) {
  const s = { files: new Map(), mode: 'ok', requests: [] }
  const srv = createServer((req, res) => {
    s.requests.push(req.url)
    const body = s.files.get(req.url)
    if (s.mode === '404' || !body) { res.writeHead(404); res.end('no'); return }
    if (s.mode === '500') { res.writeHead(500); res.end('boom'); return }
    if (s.mode === 'drop') {
      res.writeHead(200, { 'Content-Length': body.length + 100 })
      res.write(body.subarray(0, 10), () => res.socket.destroy())
      return
    }
    if (s.mode === 'drip') {
      res.writeHead(200, { 'Content-Length': 1000 })
      const timer = setInterval(() => res.write('x'), 1000)
      res.on('close', () => clearInterval(timer))
      return
    }
    const delay = s.mode === 'slow' ? 1500 : 0
    setTimeout(() => { res.writeHead(200, { 'Content-Length': body.length }); res.end(body) }, delay)
  })
  await new Promise((r) => srv.listen(0, '127.0.0.1', r))
  t.after(() => { srv.closeAllConnections(); srv.close() })
  s.base = `http://127.0.0.1:${srv.address().port}`
  return s
}

function exec(file, contents) {
  writeFileSync(file, contents)
  chmodSync(file, 0o755)
}

async function setup(t, opts = {}) {
  // opts.short: /tmp scratch, so P8's socket path under <data> fits sun_path on macOS.
  const scratch = opts.short ? realpathSync(mkdtempSync('/tmp/pb-')) : scratchDir(t, 'pernix-bootstrap-')
  if (opts.short) t.after(() => rmSync(scratch, { recursive: true, force: true }))
  t.after(() => spawnSync('chmod', ['-R', 'u+rwx', scratch]))
  const srv = await server(t)
  const plugin = join(scratch, 'plugin')
  mkdirSync(join(plugin, 'bin'), { recursive: true })
  mkdirSync(join(plugin, 'hooks/bin'), { recursive: true })
  copyFileSync(BOOT, join(plugin, 'bin/pernix-bootstrap'))
  copyFileSync(HOOK, join(plugin, 'hooks/bin/bootstrap.sh'))
  copyFileSync(PERNIX_BIN_HOOK, join(plugin, 'hooks/bin/pernix-bin.sh'))
  const fake = join(scratch, 'fakebin')
  mkdirSync(fake)
  exec(join(fake, 'uname'), '#!/bin/sh\ncase "$1" in -s) echo "${FAKE_UNAME_S:-Linux}" ;; -m) echo "${FAKE_UNAME_M:-x86_64}" ;; *) echo "${FAKE_UNAME_S:-Linux}" ;; esac\n')
  exec(join(fake, 'sysctl'), '#!/bin/sh\necho "${FAKE_SYSCTL_ARM64:-0}"\n')
  const home = join(scratch, 'home')
  const ctx = {
    scratch, srv, plugin, fake, home,
    boot: join(plugin, 'bin/pernix-bootstrap'),
    data: join(home, '.pernix'),
    bin: join(home, '.local/bin'),
    state: join(home, '.pernix/bootstrap'),
    log: join(scratch, 'stub.log'),
  }
  ctx.env = isolatedEnv(scratch, {
    HOME: home,
    USERPROFILE: join(scratch, 'winprofile'),
    LOCALAPPDATA: join(scratch, 'winprofile/AppData/Local'),
    PATH: `${fake}:${process.env.PATH}`,
    STUB_LOG: ctx.log,
    STUB_BIN: ctx.bin,
    STUB_DATA: ctx.data,
    PERNIX_BOOTSTRAP_DEADLINE_S: undefined,
    ...opts.env,
  })
  mkdirSync(home, { recursive: true })
  ctx.manifest = (version, { target = T, assets = assetsFor(version, target), url = (n) => `${srv.base}/${n}`, lines } = {}) => {
    const out = lines ?? [
      'format 1', `version ${version}`,
      ...['pernix', 'pernixd'].filter((b) => assets[b]).map((b) => `asset ${target} ${b} ${assets[b].name} ${sha(assets[b].bytes)} ${url(assets[b].name)}`),
    ]
    for (const b of Object.values(assets)) srv.files.set(`/${b.name}`, b.bytes)
    writeFileSync(join(plugin, 'bin/manifest.txt'), out.join('\n') + '\n')
  }
  ctx.run = (args = [], env = {}, file = ctx.boot) => run(['sh', file, ...args], { ...ctx.env, ...env })
  ctx.preinstall = (v, { service = '{"enabled":true}' } = {}) => {
    const a = assetsFor(v)
    mkdirSync(ctx.bin, { recursive: true })
    mkdirSync(ctx.data, { recursive: true })
    exec(join(ctx.bin, 'pernix'), a.pernix.bytes)
    exec(join(ctx.bin, 'pernixd'), a.pernixd.bytes)
    if (service) writeFileSync(join(ctx.data, 'service.json'), service)
  }
  ctx.calls = () => (existsSync(ctx.log) ? readFileSync(ctx.log, 'utf8').split('\n').filter(Boolean) : [])
  ctx.stages = () => (existsSync(ctx.state) ? readdirSync(ctx.state).filter((n) => n.startsWith('stage.')) : [])
  ctx.last = () => (existsSync(join(ctx.state, 'last.txt')) ? readFileSync(join(ctx.state, 'last.txt'), 'utf8') : null)
  ctx.settle = async (done = () => !existsSync(join(ctx.state, 'lock'))) => {
    const end = Date.now() + 10000
    await sleep(200)
    while (Date.now() < end && !done()) await sleep(50)
    await sleep(200)
    assert.ok(done(), 'background run did not finish within 10 s')
  }
  return ctx
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
function run(argv, env) {
  return new Promise((resolve) => {
    const start = process.hrtime.bigint()
    const child = spawn(argv[0], argv.slice(1), { env, stdio: ['ignore', 'pipe', 'pipe'] })
    let stdout = '', stderr = ''
    child.stdout.on('data', (d) => { stdout += d })
    child.stderr.on('data', (d) => { stderr += d })
    const timer = setTimeout(() => child.kill('SIGKILL'), 30000)
    child.on('close', (code) => {
      clearTimeout(timer)
      resolve({ code, stdout, stderr, ms: Number(process.hrtime.bigint() - start) / 1e6 })
    })
  })
}

function snapshot(dir) {
  const files = {}
  const walk = (base, prefix) => {
    if (!existsSync(base)) return
    for (const name of readdirSync(base).sort()) {
      const p = join(base, name)
      const st = lstatSync(p)
      if (st.isDirectory()) walk(p, `${prefix}${name}/`)
      else files[prefix + name] = `${st.mode.toString(8)}:${readFileSync(p).toString('base64')}`
    }
  }
  walk(dir, '')
  return files
}
const installedState = (c) => ({ bin: snapshot(c.bin), service: Object.fromEntries(Object.entries(snapshot(c.data)).filter(([k]) => !k.startsWith('bootstrap/'))) })

test('fresh install', async (t) => {
  const c = await setup(t)
  c.manifest('0.1.0')
  const r = await c.run()
  assert.equal(r.code, 0, r.stderr)
  assert.match(r.stdout, /^pernix: installed 0\.1\.0(; add ~\/\.local\/bin to PATH)?\n$/)
  assert.equal(c.srv.requests.length, 2)
  const calls = c.calls()
  assert.equal(calls.length, 1)
  assert.match(calls[0], new RegExp(`^daemon install --from ${c.state}/stage\\.\\d+$`))
  assert.deepEqual(readdirSync(c.bin).sort(), ['pernix', 'pernixd'])
  assert.deepEqual(c.stages(), [])
  assert.equal(existsSync(join(c.state, 'lock')), false)
})

test('idempotent rerun', async (t) => {
  const c = await setup(t)
  c.manifest('0.1.0')
  assert.equal((await c.run()).code, 0)
  c.srv.requests.length = 0
  const r = await c.run()
  assert.equal(r.code, 0)
  assert.equal(r.stdout, '')
  assert.equal(c.srv.requests.length, 0)
  assert.equal(c.calls().length, 1)
  const ms = Math.min(r.ms, (await c.run()).ms, (await c.run()).ms)
  assert.ok(ms < 200, `up-to-date run took ${ms} ms`)
})

test('upgrade v1 to v2', async (t) => {
  const c = await setup(t)
  c.preinstall('0.1.0')
  c.manifest('0.2.0')
  const r = await c.run()
  assert.equal(r.code, 0, r.stdout + r.stderr)
  assert.match(r.stdout, /^pernix: installed 0\.2\.0/)
  assert.equal(c.srv.requests.length, 2)
  assert.match(readFileSync(join(c.bin, 'pernixd'), 'utf8'), /pernixd 0\.2\.0/)
})

test('never downgrade', async (t) => {
  const c = await setup(t)
  c.preinstall('0.2.0')
  c.manifest('0.1.0')
  const before = installedState(c)
  for (const args of [[], ['--hook']]) {
    const r = await c.run(args)
    assert.equal(r.code, 0)
    assert.equal(r.stdout, '')
  }
  assert.equal(c.srv.requests.length, 0)
  assert.deepEqual(installedState(c), before)
})

test('bad checksum', async (t) => {
  const c = await setup(t)
  c.preinstall('0.1.0')
  c.manifest('0.2.0')
  const name = `pernix-0.2.0-${T}`
  const good = sha(c.srv.files.get(`/${name}`))
  c.srv.files.set(`/${name}`, Buffer.from('#!/bin/sh\ntouch "$STUB_LOG"\n'))
  const before = installedState(c)
  const r = await c.run()
  assert.equal(r.code, 1)
  assert.equal(r.stdout, `pernix: checksum mismatch for ${name}: expected ${good}, got ${sha(c.srv.files.get(`/${name}`))}; nothing installed\n`)
  assert.equal(existsSync(c.log), false, 'nothing executed')
  assert.deepEqual(installedState(c), before)
  assert.deepEqual(c.stages(), [])
})

test('missing checksum', async (t) => {
  const c = await setup(t)
  c.preinstall('0.1.0')
  const a = assetsFor('0.2.0')
  const line = (b, s) => `asset ${T} ${b} ${a[b].name} ${s} ${c.srv.base}/${a[b].name}`
  const cases = [
    ['pernixd', ['format 1', 'version 0.2.0', line('pernix', sha(a.pernix.bytes))]],
    ['pernix', ['format 1', 'version 0.2.0', `asset ${T} pernix ${a.pernix.name}  ${c.srv.base}/${a.pernix.name}`, line('pernixd', sha(a.pernixd.bytes))]],
    ['pernixd', ['format 1', 'version 0.2.0', line('pernix', sha(a.pernix.bytes)), line('pernixd', sha(a.pernixd.bytes).slice(1))]],
  ]
  const before = installedState(c)
  for (const [bin, lines] of cases) {
    c.manifest('0.2.0', { lines })
    const r = await c.run()
    assert.equal(r.code, 1)
    assert.equal(r.stdout, `pernix: manifest has no checksum for ${T} ${bin}; nothing installed\n`)
  }
  assert.equal(c.srv.requests.length, 0)
  assert.equal(existsSync(c.log), false)
  assert.deepEqual(installedState(c), before)
  assert.deepEqual(c.stages(), [])
})

test('empty manifest', async (t) => {
  const c = await setup(t)
  // R3.3 empty manifest; the committed one pins a real release since v0.0.1.
  c.manifest('0.0.0', { assets: {} })
  for (const args of [[], ['--hook'], ['--run']]) {
    const r = await c.run(args)
    assert.equal(r.code, 0)
    assert.equal(r.stdout, '')
  }
  assert.equal(c.srv.requests.length, 0)
})

test('failed download 404 and 500', async (t) => {
  const c = await setup(t)
  c.preinstall('0.1.0')
  c.manifest('0.2.0')
  const before = installedState(c)
  for (const mode of ['404', '500']) {
    c.srv.mode = mode
    const r = await c.run()
    assert.equal(r.code, 1)
    assert.match(r.stdout, new RegExp(`^pernix: download failed for pernix-0\\.2\\.0-${T} \\(.*${mode}.*\\); nothing installed\\n$`))
    assert.deepEqual(installedState(c), before)
    assert.deepEqual(c.stages(), [])
  }
  assert.equal(existsSync(c.log), false)
})

test('interrupted download', async (t) => {
  const c = await setup(t)
  c.preinstall('0.1.0')
  c.manifest('0.2.0')
  c.srv.mode = 'drop'
  const before = installedState(c)
  const r = await c.run()
  assert.equal(r.code, 1)
  assert.match(r.stdout, new RegExp(`^pernix: download failed for pernix-0\\.2\\.0-${T} \\(.+\\); nothing installed\\n$`))
  assert.deepEqual(installedState(c), before)
  assert.deepEqual(c.stages(), [])
  assert.equal(existsSync(c.log), false)
})

test('non-https URL', async (t) => {
  const c = await setup(t)
  for (const url of ['http://example.com/x', `http://127.0.0.1:1@example.com/x`, 'ftp://127.0.0.1/x']) {
    c.manifest('0.1.0', { url: (n) => (n.startsWith('pernixd') ? url : `${c.srv.base}/${n}`) })
    const r = await c.run()
    assert.equal(r.code, 1)
    assert.equal(r.stdout, `pernix: refusing URL ${url} (https only); nothing installed\n`)
  }
  assert.equal(c.srv.requests.length, 0)
})

test('unsupported platform', async (t) => {
  const c = await setup(t, { env: { FAKE_UNAME_S: 'SunOS', FAKE_UNAME_M: 'sun4v' } })
  c.manifest('0.1.0')
  const r = await c.run()
  assert.equal(r.code, 1)
  assert.equal(r.stdout, 'pernix: unsupported platform SunOS/sun4v\n')
  assert.equal(c.srv.requests.length, 0)
})

test('target map', async (t) => {
  const c = await setup(t, { env: { FAKE_UNAME_S: 'Darwin', FAKE_UNAME_M: 'x86_64', FAKE_SYSCTL_ARM64: '1' } })
  c.manifest('0.1.0', { target: 'aarch64-apple-darwin' })
  let r = await c.run()
  assert.equal(r.code, 0, r.stdout)
  assert.deepEqual(c.srv.requests.sort(), ['/pernix-0.1.0-aarch64-apple-darwin', '/pernixd-0.1.0-aarch64-apple-darwin'])
  const w = await setup(t, { env: { FAKE_UNAME_S: 'MINGW64_NT-10.0-26100', FAKE_UNAME_M: 'x86_64', PROCESSOR_ARCHITECTURE: 'ARM64' } })
  const psLog = join(w.scratch, 'ps.log')
  exec(join(w.fake, 'powershell.exe'), `#!/bin/sh\nprintf '%s\\n' "$*" >> '${psLog}'\n`)
  writeFileSync(join(w.plugin, 'bin/pernix-bootstrap.ps1'), '# stand-in\n')
  const winBin = join(w.scratch, 'winprofile/AppData/Local/Pernix/bin')
  w.manifest('0.1.0', { target: 'aarch64-pc-windows-msvc' })
  r = await w.run([], { STUB_BIN: winBin, STUB_DATA: join(w.scratch, 'winprofile/.pernix') })
  assert.equal(r.code, 0, r.stdout + r.stderr)
  assert.equal(r.stdout, 'pernix: installed 0.1.0\n')
  assert.deepEqual(w.srv.requests.sort(), ['/pernix-0.1.0-aarch64-pc-windows-msvc.exe', '/pernixd-0.1.0-aarch64-pc-windows-msvc.exe'])
  assert.deepEqual(readdirSync(winBin).sort(), ['pernix.exe', 'pernixd.exe'])
  assert.equal(readFileSync(psLog, 'utf8'), `-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ${join(w.plugin, 'bin/pernix-bootstrap.ps1')} -PathOnly\n`)
  const x = await setup(t, { env: { FAKE_UNAME_S: 'MSYS_NT-10.0', PROCESSOR_ARCHITECTURE: 'x86', PROCESSOR_ARCHITEW6432: 'AMD64' } })
  exec(join(x.fake, 'powershell.exe'), `#!/bin/sh\nexit 9\n`)
  x.manifest('0.1.0', { target: 'x86_64-pc-windows-msvc' })
  r = await x.run([], { STUB_BIN: join(x.scratch, 'winprofile/AppData/Local/Pernix/bin'), STUB_DATA: join(x.scratch, 'winprofile/.pernix') })
  assert.equal(r.stdout, 'pernix: installed 0.1.0\n')
  for (const [s, m, arm, want] of [['Darwin', 'arm64', '0', 'aarch64-apple-darwin'], ['Darwin', 'x86_64', '0', 'x86_64-apple-darwin'], ['Linux', 'aarch64', '0', 'aarch64-unknown-linux-musl'], ['Linux', 'x86_64', '0', T]]) {
    const y = await setup(t, { env: { FAKE_UNAME_S: s, FAKE_UNAME_M: m, FAKE_SYSCTL_ARM64: arm } })
    y.manifest('0.1.0', { target: want })
    assert.equal((await y.run()).code, 0, `${s}/${m}`)
    assert.ok(y.srv.requests.every((u) => u.endsWith(want)), `${s}/${m} → ${y.srv.requests}`)
  }
})

test('concurrent', async (t) => {
  const c = await setup(t)
  c.manifest('0.1.0')
  c.srv.mode = 'slow'
  const first = c.run()
  await sleep(300)
  const [a, b] = await Promise.all([first, c.run()])
  assert.deepEqual([a.code, b.code], [0, 0])
  assert.match(a.stdout, /^pernix: installed 0\.1\.0/)
  assert.equal(b.stdout, '')
  assert.equal(c.calls().length, 1)
  assert.deepEqual(c.stages(), [])
  assert.equal(existsSync(join(c.state, 'lock')), false)
})

test('exit 75', async (t) => {
  const c = await setup(t, { env: { STUB_EXIT: '75' } })
  c.manifest('0.1.0')
  const r = await c.run()
  assert.equal(r.code, 0)
  assert.equal(r.stdout, '')
  assert.equal(c.calls().length, 1)
  assert.deepEqual(c.stages(), [])
})

test('install fails', async (t) => {
  const c = await setup(t, { env: { STUB_EXIT: '5' } })
  c.manifest('0.1.0')
  const r = await c.run()
  assert.equal(r.code, 1)
  assert.equal(r.stdout, 'pernix: install failed (exit 5): stub install failed\n')
  assert.deepEqual(c.stages(), [])
})

test('hook backgrounds the install', async (t) => {
  const c = await setup(t)
  c.manifest('0.1.0')
  const hook = join(c.plugin, 'hooks/bin/bootstrap.sh')
  const envHook = join(c.plugin, 'hooks/bin/pernix-bin.sh')
  assert.equal((await c.run([], {}, envHook)).stdout, '', 'no PERNIX_BIN before install')
  const r = await c.run([], {}, hook)
  assert.ok(r.ms < 1000, `hook took ${r.ms} ms`)
  assert.equal(r.code, 0)
  assert.equal(r.stdout, 'pernix: installing 0.1.0 in the background\n')
  await c.settle(() => existsSync(join(c.data, 'service.json')) && !existsSync(join(c.state, 'lock')))
  assert.match(c.calls()[0], / --respect-uninstall$/)
  assert.equal(c.last(), null)
  const again = await c.run([], {}, hook)
  assert.equal(again.stdout, '')
  assert.equal((await c.run([], {}, envHook)).stdout, `{"PERNIX_BIN":"${join(c.bin, 'pernix')}"}\n`)
  rmSync(c.boot)
  const gone = await c.run([], {}, hook)
  assert.deepEqual([gone.code, gone.stdout], [0, ''])
})

test('background failure shown next session', async (t) => {
  const c = await setup(t)
  c.manifest('0.1.0')
  c.srv.files.set(`/pernix-0.1.0-${T}`, Buffer.from('tampered'))
  const r = await c.run(['--run'])
  assert.deepEqual([r.code, r.stdout], [0, ''])
  assert.match(c.last(), /^checksum mismatch for pernix-0\.1\.0-/)
  const h = await c.run(['--hook'])
  assert.match(h.stdout, /^pernix: installing 0\.1\.0 in the background \(last attempt failed: checksum mismatch for pernix-0\.1\.0-.*; nothing installed\)\n$/)
  await c.settle(() => c.last() !== null)
  mkdirSync(join(c.state, 'lock'))
  const shown = await c.run(['--hook'])
  assert.match(shown.stdout, /^pernix: last background install failed: checksum mismatch for pernix-0\.1\.0-/)
  assert.equal(c.last(), null)
  assert.equal((await c.run(['--hook'])).stdout, '')
  assert.equal(existsSync(c.log), false)
})

test('stopped daemon respected', async (t) => {
  const c = await setup(t)
  c.preinstall('0.1.0', { service: '{"enabled":false}' })
  c.manifest('0.1.0')
  for (const args of [[], ['--hook'], ['--run']]) {
    const r = await c.run(args)
    assert.deepEqual([r.code, r.stdout], [0, ''])
  }
  assert.equal(c.srv.requests.length, 0)
  assert.equal(existsSync(c.log), false)
})

test('uninstall then hook', async (t) => {
  const c = await setup(t)
  c.manifest('0.1.0')
  mkdirSync(c.data, { recursive: true })
  writeFileSync(join(c.data, 'uninstalled'), 'uninstalled by pernix daemon uninstall at 1\n', { mode: 0o600 })
  for (const args of [['--hook'], ['--run']]) {
    const r = await c.run(args)
    assert.deepEqual([r.code, r.stdout], [0, ''])
  }
  await sleep(300)
  assert.equal(c.srv.requests.length, 0)
  assert.equal(existsSync(c.log), false)
  assert.equal(existsSync(c.state), false, 'no spawn, no state')
  assert.equal(existsSync(join(c.data, 'uninstalled')), true)
})

test('explicit install then hook', async (t) => {
  const c = await setup(t)
  c.manifest('0.1.0')
  mkdirSync(c.data, { recursive: true })
  writeFileSync(join(c.data, 'uninstalled'), 'marker\n', { mode: 0o600 })
  const r = await c.run()
  assert.equal(r.code, 0)
  assert.match(r.stdout, /^pernix: installed 0\.1\.0/)
  assert.doesNotMatch(c.calls()[0], /--respect-uninstall/)
  assert.equal(existsSync(join(c.data, 'uninstalled')), false, 'stub (P8) cleared the marker')
  const h = await c.run(['--hook'])
  assert.deepEqual([h.code, h.stdout], [0, ''])
})

test('hook and run pass the flag', async (t) => {
  const c = await setup(t)
  c.manifest('0.1.0')
  const r = await c.run(['--run'])
  assert.deepEqual([r.code, r.stdout], [0, ''])
  assert.deepEqual(c.calls(), [c.calls()[0]])
  assert.match(c.calls()[0], /^daemon install --from \S+ --respect-uninstall$/)
  assert.ok(existsSync(join(c.data, 'service.json')))
})

test('marker unreadable', async (t) => {
  const c = await setup(t)
  c.manifest('0.1.0')
  const marker = join(c.data, 'uninstalled')
  const want = `pernix: cannot read uninstall marker ${marker}; not installing\n`
  const variants = [
    ['dir', () => mkdirSync(marker, { recursive: true }), () => rmSync(marker, { recursive: true })],
  ]
  if (!isRoot) {
    variants.push(['chmod 000', () => { mkdirSync(c.data, { recursive: true }); writeFileSync(marker, 'm\n'); chmodSync(marker, 0) }, () => rmSync(marker)])
    variants.push(['data 000', () => { mkdirSync(c.data, { recursive: true }); chmodSync(c.data, 0) }, () => chmodSync(c.data, 0o700)])
  }
  for (const [name, make, undo] of variants) {
    make()
    for (let i = 0; i < 2; i++) {
      const r = await c.run(['--hook'])
      assert.deepEqual([r.code, r.stdout], [0, want], name)
    }
    const r = await c.run(['--run'])
    assert.deepEqual([r.code, r.stdout], [0, ''], name)
    undo()
    if (name === 'dir') assert.equal(c.last(), want.slice('pernix: '.length), 'run reports the line next session')
  }
  assert.equal(c.srv.requests.length, 0)
  assert.equal(existsSync(c.log), false)
})

test('hook with network down', async (t) => {
  const c = await setup(t)
  const closed = await new Promise((r) => { const s = createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => r(p)) }) })
  c.manifest('0.1.0', { url: (n) => `http://127.0.0.1:${closed}/${n}` })
  const r = await c.run(['--hook'])
  assert.ok(r.ms < 1000, `hook took ${r.ms} ms`)
  assert.equal(r.stdout, 'pernix: installing 0.1.0 in the background\n')
  await c.settle(() => c.last() !== null && !existsSync(join(c.state, 'lock')))
  const next = await c.run(['--hook'])
  assert.match(next.stdout, /^pernix: installing 0\.1\.0 in the background \(last attempt failed: download failed for pernix-0\.1\.0-.*\(.+\); nothing installed\)\n$/)
  await c.settle()
  assert.equal(existsSync(c.log), false)
})

test('hung probe', async (t) => {
  const c = await setup(t, { env: { STUB_HANG: '1' } })
  c.preinstall('0.1.0')
  c.manifest('0.2.0')
  const before = installedState(c)
  const r = await c.run(['--hook'])
  assert.ok(r.ms < 1000, `hook took ${r.ms} ms`)
  assert.deepEqual([r.code, r.stdout], [0, 'pernix: cannot read installed version (no output); nothing changed\n'])
  assert.equal(c.srv.requests.length, 0)
  assert.equal(existsSync(c.log), false)
  assert.deepEqual(installedState(c), before)
})

test('hung probe with child keeps no hook stdout', async (t) => {
  // Not exec: kill -9 hits the shell, its sleep child lives on and must not hold the hook's stdout.
  const c = await setup(t, { env: { STUB_HANG: 'child' } })
  c.preinstall('0.1.0')
  c.manifest('0.2.0')
  const r = await c.run(['--hook'])
  assert.ok(r.ms < 1000, `hook stdout open for ${r.ms} ms`)
  assert.deepEqual([r.code, r.stdout], [0, 'pernix: cannot read installed version (no output); nothing changed\n'])
})

test('flag skip is not treated as installed', async (t) => {
  // Marker written after the pre-check (stub sees one in its own data dir): silent, last.txt kept, no -PathOnly.
  const c = await setup(t, { env: { FAKE_UNAME_S: 'MINGW64_NT-10.0-26100', PROCESSOR_ARCHITECTURE: 'AMD64' } })
  const psLog = join(c.scratch, 'ps.log')
  exec(join(c.fake, 'powershell.exe'), `#!/bin/sh\nprintf '%s\\n' "$*" >> '${psLog}'\n`)
  writeFileSync(join(c.plugin, 'bin/pernix-bootstrap.ps1'), '# stand-in\n')
  c.manifest('0.1.0', { target: 'x86_64-pc-windows-msvc' })
  const stubData = join(c.scratch, 'stub-data')
  mkdirSync(stubData)
  writeFileSync(join(stubData, 'uninstalled'), 'marker\n')
  const state = join(c.scratch, 'winprofile/.pernix/bootstrap')
  mkdirSync(state, { recursive: true })
  writeFileSync(join(state, 'last.txt'), 'old failure\n')
  const r = await c.run(['--run'], { STUB_BIN: join(c.scratch, 'stub-bin'), STUB_DATA: stubData })
  assert.deepEqual([r.code, r.stdout, r.stderr], [0, '', ''])
  assert.match(c.calls()[0], / --respect-uninstall$/)
  assert.equal(readFileSync(join(state, 'last.txt'), 'utf8'), 'old failure\n')
  assert.equal(existsSync(psLog), false, 'ran -PathOnly')
})

test('deadline', async (t) => {
  const c = await setup(t)
  c.preinstall('0.1.0')
  c.manifest('0.2.0')
  c.srv.mode = 'drip'
  const before = installedState(c)
  const r = await c.run(['--run'], { PERNIX_BOOTSTRAP_DEADLINE_S: '3' })
  assert.ok(r.ms < 5000, `--run took ${r.ms} ms`)
  assert.equal(c.last(), 'gave up after 3 s (download); nothing installed\n')
  assert.deepEqual(c.stages(), [])
  assert.equal(existsSync(join(c.state, 'lock')), false)
  assert.deepEqual(installedState(c), before)
  // 9999 ignored: a clock jumping 250 s leaves < 60 s of the 300 s deadline, so no install.
  c.srv.mode = 'ok'
  const clock = join(c.scratch, 'clock')
  exec(join(c.fake, 'date'), `#!/bin/sh\nif [ -f '${clock}' ]; then echo $(( $(cat '${clock}') + 250 )); else /bin/date +%s | tee '${clock}'; fi\n`)
  const f = await c.run([], { PERNIX_BOOTSTRAP_DEADLINE_S: '9999' })
  assert.deepEqual([f.code, f.stdout], [1, 'pernix: gave up after 300 s (install); nothing installed\n'])
  assert.equal(existsSync(c.log), false)
  assert.deepEqual(installedState(c), before)
  // Foreground: the line must survive the probe's stdout redirect.
  rmSync(join(c.fake, 'date'))
  const h = await c.run([], { STUB_HANG: '1', PERNIX_BOOTSTRAP_DEADLINE_S: '2' })
  assert.deepEqual([h.code, h.stdout, h.stderr], [1, 'pernix: gave up after 2 s (probe); nothing installed\n', ''])
  assert.deepEqual(installedState(c), before)
})

test('writes confined', async (t) => {
  const c = await setup(t)
  c.manifest('0.1.0')
  mkdirSync(join(c.home, 'other'))
  writeFileSync(join(c.home, 'other/keep'), 'x')
  const outside = (s) => Object.keys(s).filter((k) => !k.startsWith('.pernix/') && !k.startsWith('.local/bin/'))
  const before = snapshot(c.home)
  assert.equal((await c.run()).code, 0)
  assert.equal((await c.run(['--hook'])).code, 0)
  const after = snapshot(c.home)
  assert.deepEqual(outside(after).map((k) => [k, after[k]]), outside(before).map((k) => [k, before[k]]))
  assert.ok(Object.keys(after).some((k) => k.startsWith('.local/bin/')))
})

test('real HOME untouched', async (t) => {
  const real = homedir()
  const watched = ['.pernix', '.claude', '.local/bin', 'Library/LaunchAgents'].map((d) => join(real, d))
  const look = () => watched.map((d) => {
    try {
      const st = statSync(d)
      return [d, st.mtimeMs, readdirSync(d).sort().map((n) => { try { return [n, lstatSync(join(d, n)).mtimeMs] } catch { return [n] } })]
    } catch { return [d, null] }
  })
  const before = look()
  const c = await setup(t)
  c.manifest('0.1.0')
  assert.equal((await c.run()).code, 0)
  assert.equal((await c.run(['--hook'])).code, 0)
  assert.equal((await c.run(['--run'])).code, 0)
  assert.deepEqual(look(), before)
})

const realDir = process.env.PERNIX_TEST_REAL_BIN_DIR
test('real binaries', { skip: realDir ? false : 'PERNIX_TEST_REAL_BIN_DIR not set' }, async (t) => {
  const host = { darwin: { arm64: 'aarch64-apple-darwin', x64: 'x86_64-apple-darwin' }, linux: { arm64: 'aarch64-unknown-linux-musl', x64: T } }[process.platform]?.[process.arch]
  assert.ok(host, 'unsupported test host')
  const v = spawnSync(join(realDir, 'pernixd'), ['--version'], { encoding: 'utf8', timeout: 10000 }).stdout.trim().replace(/^pernixd /, '')
  const c = await setup(t, { short: true })
  rmSync(join(c.fake, 'uname'))
  // PERNIX_SVC_FAKE shape of crates/pernix-daemon/tests/support/mod.rs (Svc::with_orca).
  const svc = join(c.scratch, 'svc-fake')
  const tools = join(c.scratch, 'tools')
  const userData = join(c.scratch, 'orca-user-data')
  const gh = join(c.scratch, 'gh')
  for (const d of [svc, tools, userData, gh]) mkdirSync(d)
  copyFileSync(join(realDir, 'fake-orca'), join(tools, 'orca'))
  chmodSync(join(tools, 'orca'), 0o755)
  writeFileSync(join(tools, 'fake-orca.cfg'), '')
  writeFileSync(join(gh, 'fake-gh.cfg'), 'fail gh-called\n')
  writeFileSync(join(svc, 'extra-args'), ['--ui-addr', '127.0.0.1:0', '--orca-cli', join(tools, 'orca'), '--orca-user-data', userData, '--gh', join(realDir, 'fake-gh')].join('\n') + '\n')
  writeFileSync(join(svc, 'env'), [`FAKE_GH_CFG=${join(gh, 'fake-gh.cfg')}`, `PATH=${process.env.PATH}`, `HOME=${c.home}`, `USERPROFILE=${c.home}`, `GIT_CONFIG_GLOBAL=${join(c.scratch, 'gitconfig-global')}`, `GIT_CONFIG_SYSTEM=${join(c.scratch, 'gitconfig-system')}`, 'GIT_CONFIG_NOSYSTEM=1'].join('\n') + '\n')
  const assets = {
    pernix: { name: `pernix-${v}-${host}`, bytes: readFileSync(join(realDir, 'pernix')) },
    pernixd: { name: `pernixd-${v}-${host}`, bytes: readFileSync(join(realDir, 'pernixd')) },
  }
  c.manifest(v, { target: host, assets })
  const env = { PERNIX_SVC_FAKE: svc }
  t.after(() => {
    spawnSync(join(c.bin, 'pernix'), ['daemon', 'stop'], { env: { ...c.env, ...env }, timeout: 30000 })
  })
  const r = await c.run([], env)
  assert.equal(r.code, 0, r.stdout + r.stderr)
  assert.match(r.stdout, new RegExp(`^pernix: installed ${v.replace(/\./g, '\\.')}`))
  assert.ok(existsSync(join(c.data, 'service.json')))
  spawnSync(join(c.bin, 'pernix'), ['daemon', 'stop'], { env: { ...c.env, ...env }, timeout: 30000 })
  const pidFile = join(c.data, 'run/pernixd.pid')
  if (existsSync(pidFile)) {
    const pid = Number(readFileSync(pidFile, 'utf8').trim())
    let alive = true
    try { process.kill(pid, 0) } catch { alive = false }
    assert.equal(alive, false, `pernixd ${pid} still running after stop`)
  }
})

test('bootstrap_scan sh', () => {
  const text = readFileSync(BOOT, 'utf8')
  const code = text.split('\n').map((l) => l.replace(/^\s*#.*$/, '')).join('\n')
  for (const bad of [/\|\s*sh\b/, /\|\s*bash\b/, /\beval\b/, /\bsudo\b/, /\bsu /, /\bdoas\b/, /\bosascript\b/, /\bsecurity\b/]) {
    assert.doesNotMatch(code, bad, `bootstrap names ${bad}`)
  }
  const rest = code
    .replace(/\[ -[freL] "\$data\/uninstalled" \]/g, '')
    .replace('"cannot read uninstall marker $data/uninstalled; not installing"', '')
    .replace("'skipped: uninstalled by the user'", '')
  assert.doesNotMatch(rest, /uninstalled/)
  assert.ok(statSync(BOOT).mode & 0o111, 'bootstrap is executable')
})
