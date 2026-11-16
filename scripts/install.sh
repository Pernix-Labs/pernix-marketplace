#!/bin/sh
# Install/update Claude plugins, generated OpenCode assets, and agy plugins. Claude's
# marketplace checkout is read-only; --dir always selects a writable checkout.
set -eu

# Installer defaults (override with MULTI_HARNESS_REPO_URL or
# MULTI_HARNESS_MARKETPLACE_SOURCE for a different source).
DEFAULT_REPO_URL=https://github.com/Pernix-Labs/pernix-marketplace.git
DEFAULT_MARKETPLACE_SOURCE=Pernix-Labs/pernix-marketplace

die() { printf 'install.sh: %s\n' "$*" >&2; exit 1; }
warn() { printf 'install.sh: %s\n' "$*" >&2; }
usage() {
  printf '%s\n' 'Usage: scripts/install.sh [--plugin NAME]... [--tag REF | --branch REF | --latest] [--dir PATH] [--check-tools]'
}

# When piped to sh, $0 is the shell, not a path to this script.
script_root=
case "$0" in
  */install.sh|install.sh)
    if [ -f "$0" ]; then script_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd); fi ;;
esac
config_root="${XDG_CONFIG_HOME:-$HOME/.config}/opencode"
dir_arg= ref= ref_kind=latest explicit_ref=0 tools_only=0 plugins=
while [ "$#" -gt 0 ]; do
  case "$1" in
    --plugin|--tag|--branch|--dir)
      [ "$#" -ge 2 ] && [ -n "$2" ] || die "missing value for $1"
      case "$1" in
        --plugin)
          case "$2" in *[!a-z0-9-]*|-*|*--*|*-) die "invalid plugin name: $2" ;; esac
          plugins="$plugins $2" ;;
        --dir) dir_arg=$2 ;;
        *) [ "$explicit_ref" -eq 0 ] || die 'choose only one of --tag, --branch, --latest'
           ref_kind=${1#--}; ref=$2; explicit_ref=1 ;;
      esac
      shift 2 ;;
    --latest)
      [ "$explicit_ref" -eq 0 ] || die 'choose only one of --tag, --branch, --latest'
      explicit_ref=1; ref_kind=latest; shift ;;
    --check-tools) tools_only=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done
command -v git >/dev/null 2>&1 || die 'missing tool: git'
command -v jq >/dev/null 2>&1 || die 'missing tool: jq'
if command -v node >/dev/null 2>&1; then runtime=node
elif command -v bun >/dev/null 2>&1; then runtime=bun
else die 'missing tool: node or bun'; fi
# OpenCode version without the optional "opencode " prefix, and its major
# number when the line matches ^(opencode )?v?([0-9]+)\. (empty otherwise).
opencode_version() { opencode --version </dev/null 2>/dev/null | sed '1!d;s/^opencode //'; }
opencode_major() { printf '%s\n' "$1" | sed -n '1s/^v\{0,1\}\([0-9][0-9]*\)\..*/\1/p'; }
if [ "$tools_only" -eq 1 ]; then
  printf 'tools OK (git, %s, jq)\n' "$runtime"
  if command -v opencode >/dev/null 2>&1; then
    oc_version=$(opencode_version) || oc_version=
    printf 'opencode %s\n' "${oc_version:-unknown}"
    oc_major=$(opencode_major "$oc_version")
    if [ -z "$oc_major" ]; then warn "cannot parse opencode version: ${oc_version:-empty}"
    elif [ "$oc_major" -lt 2 ]; then warn "opencode $oc_version is older than 2.0.0; OpenCode 2.x required"; fi
  else
    printf 'opencode: not found\n'
  fi
  if command -v agy >/dev/null 2>&1; then
    agy_version=$(AGY_CLI_DISABLE_AUTO_UPDATE=true agy --version </dev/null 2>/dev/null | sed -n '1p') || agy_version=
    printf 'agy %s\n' "${agy_version:-unknown}"
    # Subagents lose inherited plugins before agy 1.4.4.
    case "$agy_version" in
      0.*|1.[0-3].*|1.4.[0-3]|1.4.[0-3][!0-9]*) warn "agy $agy_version is older than 1.4.4; subagents will not inherit plugins" ;;
      [0-9]*.[0-9]*.[0-9]*) ;;
      *) warn "cannot parse agy version: ${agy_version:-empty}" ;;
    esac
  else
    printf 'agy: not found\n'
  fi
  exit 0
fi

repo_url=${MULTI_HARNESS_REPO_URL:-$DEFAULT_REPO_URL}
# A downloaded script may live inside an unrelated Git worktree. Only use the
# local origin when the script is actually inside a marketplace checkout.
if [ -z "${MULTI_HARNESS_REPO_URL:-}" ] && [ -n "$script_root" ] && [ -e "$script_root/.git" ] && [ -f "$script_root/.claude-plugin/marketplace.json" ]; then
  repo_url=$(git -C "$script_root" remote get-url origin 2>/dev/null || printf '%s' "$repo_url")
fi
repo_basename=${repo_url##*/}; repo_basename=${repo_basename%.git}
case "$repo_basename" in ''|.|..) die "invalid repository basename: $repo_basename" ;; esac
checkout=
if [ -z "$dir_arg" ] && command -v claude >/dev/null 2>&1; then
  marketplace_source=${MULTI_HARNESS_MARKETPLACE_SOURCE:-$DEFAULT_MARKETPLACE_SOURCE}
  printf 'Installing Claude marketplace: %s\n' "$marketplace_source"
  if ! claude plugin marketplace add "$marketplace_source"; then
    warn 'marketplace add failed; checking whether it is already registered'
  fi
  marketplace_info=$("$runtime" --input-type=module - "${CLAUDE_CONFIG_DIR:-$HOME/.claude}" "$repo_url" <<'NODE'
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
const [config, url] = process.argv.slice(2)
const identity = (value) => value.replace(/^git@github\.com:/, 'https://github.com/').replace(/^https?:\/\/github\.com\//, '').replace(/\.git\/?$/, '').replace(/\/$/, '').toLowerCase()
const registry = join(config, 'plugins/known_marketplaces.json')
if (existsSync(registry)) {
  const entries = Object.entries(JSON.parse(readFileSync(registry, 'utf8')))
  for (const [name, entry] of entries) {
    const source = entry.source?.repo ?? entry.source?.url ?? entry.source?.path
    const location = entry.installLocation
    if (typeof source !== 'string' || identity(source) !== identity(url) || typeof location !== 'string') continue
    if (existsSync(join(location, '.claude-plugin/marketplace.json'))) {
      console.log(name)
      console.log(location)
      break
    }
  }
}
NODE
  ) || die 'cannot read Claude marketplace registry'
  marketplace_name=$(printf '%s\n' "$marketplace_info" | sed -n '1p')
  checkout=$(printf '%s\n' "$marketplace_info" | sed -n '2p')
  [ -n "$marketplace_name" ] && [ -n "$checkout" ] || die 'Claude did not register this marketplace'

  claude_plugins=$("$runtime" --input-type=module - "$checkout" $plugins <<'NODE'
import { existsSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
const [root, ...wanted] = process.argv.slice(2)
const src = join(root, 'src')
const all = existsSync(src) ? readdirSync(src).filter((name) => existsSync(join(src, name, 'plugin.src.json'))).sort() : []
const selected = [...new Set(wanted.length ? wanted : all)].sort()
for (const plugin of selected) {
  if (!all.includes(plugin)) throw new Error(`unknown or not-migrated plugin: ${plugin}`)
  console.log(plugin)
}
NODE
  ) || die 'cannot select Claude plugins'
  [ -n "$claude_plugins" ] || die "no migrated plugins in $checkout; update the Claude marketplace or use --dir"
  for plugin in $claude_plugins; do
    printf 'Installing Claude plugin: %s@%s\n' "$plugin" "$marketplace_name"
    claude plugin install "$plugin@$marketplace_name" --scope user || die "Claude plugin install failed: $plugin"
  done
fi

if [ -n "$checkout" ]; then
  printf 'mode: Claude marketplace cache (read-only): %s\n' "$checkout"
  if [ "$explicit_ref" -eq 1 ]; then warn "ignoring --$ref_kind in marketplace-cache mode; --dir selects a writable checkout"; fi
else
  checkout=${dir_arg:-$HOME/.local/share/$repo_basename}
  # Absolute symlink targets remain valid after the installer exits.
  case "$checkout" in /*) ;; *) checkout="$PWD/$checkout" ;; esac
  if [ ! -e "$checkout" ]; then
    mkdir -p "$(dirname -- "$checkout")"
    git clone -- "$repo_url" "$checkout" || die 'clone failed'
  fi
  [ -d "$checkout/.git" ] || [ -f "$checkout/.git" ] || die "$checkout is not a git checkout"
  checkout=$(CDPATH= cd -- "$checkout" && pwd -P)
  [ -z "$(git -C "$checkout" status --porcelain)" ] || die "checkout is dirty: $checkout (nothing built or linked)"
  printf 'mode: clone: %s\n' "$checkout"
  git -C "$checkout" fetch --tags origin || die 'fetch failed (nothing built or linked)'
  case "$ref_kind" in
    latest)
      default_ref=$(git -C "$checkout" ls-remote --symref origin HEAD) || die 'cannot resolve remote default branch'
      ref=$(printf '%s\n' "$default_ref" | sed -n 's/^ref: refs\/heads\/\([^[:space:]]*\)[[:space:]].*/\1/p')
      [ -n "$ref" ] || die 'remote HEAD has no default branch' ;;
    tag) git check-ref-format "refs/tags/$ref" || die "invalid tag: $ref" ;;
    branch) git check-ref-format "refs/heads/$ref" || die "invalid branch: $ref" ;;
  esac
  if [ "$ref_kind" = tag ]; then
    git -C "$checkout" fetch origin "refs/tags/$ref" || die "tag not found: $ref (fetch-only abort)"
  else
    git -C "$checkout" fetch origin "refs/heads/$ref" || die "branch not found: $ref (fetch-only abort)"
  fi
  git -C "$checkout" checkout --detach FETCH_HEAD || die 'checkout failed'
  "$runtime" "$checkout/scripts/build.mjs" || die 'build failed'
  "$runtime" "$checkout/scripts/build.mjs" --check || die 'generated output drifted after build'
fi

# OpenCode assets are linked only when opencode 2.x is installed. Selection is
# validated either way; the ledger is only read and written when linking.
# OpenCode below 2.x is skipped (links untouched); an unparsable version still links.
opencode_found=0 opencode_notice='opencode: not found, skipping'
if command -v opencode >/dev/null 2>&1; then
  oc_version=$(opencode_version) || oc_version=
  oc_major=$(opencode_major "$oc_version")
  if [ -n "$oc_major" ] && [ "$oc_major" -lt 2 ]; then
    opencode_notice="opencode: $oc_version unsupported (OpenCode 2.x required), skipping"
  else
    [ -n "$oc_major" ] || warn "cannot parse opencode version: ${oc_version:-empty}; linking anyway"
    opencode_found=1
  fi
fi
# All collision checks happen before writes. The ledger identifies links this
# installer owns, including dangling links left after upstream file removals.
"$runtime" --input-type=module - "$checkout" "$config_root" "$opencode_found" $plugins <<'NODE'
import { existsSync, lstatSync, mkdirSync, readFileSync, readdirSync, readlinkSync, realpathSync, renameSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { basename, dirname, isAbsolute, join, relative, resolve } from 'node:path'
import { randomUUID } from 'node:crypto'

const [checkoutArg, configArg, opencodeFound, ...wanted] = process.argv.slice(2)
const root = realpathSync(checkoutArg)
const config = resolve(configArg)
const ledgerPath = join(config, '.multi-harness-links.json')
const fail = (message) => { throw new Error(message) }
const stat = (path) => { try { return lstatSync(path) } catch (e) { if (e.code === 'ENOENT') return null; throw e } }
const readJSON = (path) => JSON.parse(readFileSync(path, 'utf8'))
const src = join(root, 'src')
const all = existsSync(src) ? readdirSync(src).filter((p) => p !== 'hooks' && existsSync(join(src, p, 'plugin.src.json'))).sort() : []
const plugins = [...new Set(wanted.length ? wanted : all)].sort()
if (!plugins.length) fail(`no migrated plugins in ${root}; update the checkout or use --dir`)
for (const plugin of plugins) if (!all.includes(plugin)) fail(`unknown or not-migrated plugin: ${plugin}`)
const planned = new Map()
const names = new Map()
function add(path, source, plugin) {
  if (planned.has(path)) fail(`name collision: ${path} in ${planned.get(path).plugin} and ${plugin}`)
  planned.set(path, { plugin, target: source })
}
function walk(dir, callback, prefix = '') {
  for (const entry of readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name < b.name ? -1 : 1)) {
    const path = join(dir, entry.name)
    const rel = prefix + entry.name
    if (entry.isDirectory()) walk(path, callback, rel + '/')
    else if (entry.isFile()) callback(rel, path)
    else fail(`unsupported generated symlink or special file: ${path}`)
  }
}
for (const plugin of plugins) {
  // build.mjs emits no OpenCode tree for a plugin without OpenCode assets (pernix today).
  const oc = join(root, plugin, 'opencode')
  for (const kind of ['skills', 'commands', 'agents']) {
    const dir = join(oc, kind)
    if (!existsSync(dir)) continue
    for (const name of readdirSync(dir)) {
      const key = `${kind === 'agents' ? 'agent' : 'prompt'}:${kind === 'skills' ? name : basename(name, '.md')}`
      if (names.has(key)) fail(`name collision: ${key} in ${names.get(key)} and ${plugin}`)
      names.set(key, plugin)
    }
    walk(dir, (rel, path) => add(`${kind}/${rel}`, path, plugin))
  }
  if (existsSync(join(oc, 'plugin.ts'))) add(`plugins/${plugin}.ts`, join(oc, 'plugin.ts'), plugin)
  console.log(`${plugin} ${readFileSync(join(src, plugin, 'VERSION'), 'utf8').trim()}`)
}
if (opencodeFound === '0') process.exit(0)
const ledger = existsSync(ledgerPath) ? readJSON(ledgerPath) : {}

function safePath(path) {
  if (isAbsolute(path) || path.split('/').includes('..')) fail(`invalid managed link path: ${path}`)
  const dest = resolve(config, path)
  let parent = dirname(dest)
  while (parent !== dirname(config)) {
    const s = stat(parent)
    if (s && (!s.isDirectory() || s.isSymbolicLink())) fail(`link parent is not a real directory: ${parent}`)
    parent = dirname(parent)
  }
  return dest
}
for (const [path, entry] of planned) {
  const dest = safePath(path)
  const old = stat(dest)
  if (!old) continue
  if (!old.isSymbolicLink()) fail(`name collision: refusing to replace user file ${dest}`)
  const target = readlinkSync(dest)
  const owner = ledger[path]
  if (owner && (owner.plugin !== entry.plugin || owner.target !== target)) fail(`name collision: ${dest} belongs to a different plugin or was changed by the user`)
  if (!owner && resolve(dirname(dest), target) !== entry.target) fail(`name collision: unmanaged link ${dest}`)
}
const obsolete = []
for (const [path, entry] of Object.entries(ledger)) {
  if (!plugins.includes(entry.plugin) || planned.has(path)) continue
  const dest = safePath(path)
  const old = stat(dest)
  if (old && (!old.isSymbolicLink() || readlinkSync(dest) !== entry.target)) fail(`managed path changed by user: ${dest}`)
  obsolete.push(path)
}
for (const [path, entry] of planned) {
  const dest = safePath(path)
  mkdirSync(dirname(dest), { recursive: true })
  const temp = `${dest}.${randomUUID()}.tmp`
  try { symlinkSync(entry.target, temp); renameSync(temp, dest) }
  finally { rmSync(temp, { force: true }) }
  ledger[path] = entry
}
for (const path of obsolete) {
  rmSync(join(config, path), { force: true })
  delete ledger[path]
}
mkdirSync(config, { recursive: true })
const temp = `${ledgerPath}.${randomUUID()}.tmp`
try { writeFileSync(temp, JSON.stringify(ledger, null, 2) + '\n'); renameSync(temp, ledgerPath) }
finally { rmSync(temp, { force: true }) }
console.log(`Linked ${planned.size} files into ${config}; removed ${obsolete.length} stale links`)
NODE
[ "$opencode_found" -eq 1 ] || printf '%s\n' "$opencode_notice"

# agy store sync. Same-name installs race inside the store, so one lock covers
# the whole step. Store copies are identified by content hash (exec bit only:
# agy rewrites modes), and the ledger records which copies this installer owns.
agy_step=0
if ! command -v agy >/dev/null 2>&1; then
  printf 'agy: not found, skipping\n'
else
  agy_step=1
  AGY_CLI_DISABLE_AUTO_UPDATE=true "$runtime" --input-type=module - "$checkout" "$HOME" $plugins <<'NODE'
import { spawnSync } from 'node:child_process'
import { createHash, randomUUID } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, rmdirSync, statSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const [checkoutArg, homeArg, ...wanted] = process.argv.slice(2)
const root = resolve(checkoutArg)
const config = join(resolve(homeArg), '.gemini/config')
const lockPath = join(config, '.multi-harness-agy.lock')
const legacyPath = join(config, '.multi-harness-agy.json')
const fail = (message) => { throw new Error(message) }
const readJSON = (path) => JSON.parse(readFileSync(path, 'utf8'))
const isObject = (value) => value !== null && typeof value === 'object' && !Array.isArray(value)
function writeAtomic(path, text) {
  mkdirSync(join(path, '..'), { recursive: true })
  const temp = `${path}.${randomUUID()}.tmp`
  try { writeFileSync(temp, text); renameSync(temp, path) }
  finally { rmSync(temp, { force: true }) }
}
function agy(...args) {
  // stdout is informational only and differs between agy versions; never parse it.
  return spawnSync('agy', ['plugin', ...args], { stdio: ['ignore', 2, 2] }).status === 0
}
function list() {
  const result = spawnSync('agy', ['plugin', 'list', '--json'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] })
  if (result.status !== 0) fail('agy plugin list --json failed')
  const entries = JSON.parse(result.stdout)
  if (!Array.isArray(entries)) fail('agy plugin list --json returned no array')
  return entries
}
function storePath(entries, name) {
  const entry = entries.find((e) => e?.name === name)
  return typeof entry?.path === 'string' ? entry.path : null
}
// sha256 over sorted relpath\0x\0bytes, x = owner exec bit.
function treeHash(dir) {
  const files = []
  const walk = (base, prefix) => {
    for (const name of readdirSync(base)) {
      const path = join(base, name)
      const stat = statSync(path)
      if (stat.isDirectory()) walk(path, prefix + name + '/')
      else if (stat.isFile()) files.push([prefix + name, path, stat.mode & 0o100 ? '1' : '0'])
      else fail(`unsupported special file: ${path}`)
    }
  }
  walk(dir, '')
  files.sort((a, b) => a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0)
  const hash = createHash('sha256')
  for (const [rel, path, x] of files) hash.update(`${rel}\0${x}\0`).update(readFileSync(path))
  return `sha256:${hash.digest('hex')}`
}
const storeHash = (path) => path && existsSync(path) && statSync(path).isDirectory() ? treeHash(path) : null

// Lock: the lock dir only ever appears with its holder's pid inside. A temp dir
// holding the pid is renamed onto the lock path, and rename fails while a lock exists.
// A lock with a dead, missing, empty or non-numeric pid is stale and moved aside before retrying.
mkdirSync(config, { recursive: true })
let locked = false
const held = () => fail(`another install.sh is updating agy (lock: ${lockPath})`)
const readPid = (dir) => {
  try { return readFileSync(join(dir, 'pid'), 'utf8').trim() } catch { return '' }
}
function acquire(retry) {
  const temp = `${lockPath}.${randomUUID()}.tmp`
  try {
    mkdirSync(temp)
    writeFileSync(join(temp, 'pid'), `${process.pid}\n`)
    renameSync(temp, lockPath)
    locked = true
    return
  } catch (e) {
    if (e.code !== 'ENOTEMPTY' && e.code !== 'EEXIST') throw e
  } finally {
    if (!locked) rmSync(temp, { recursive: true, force: true })
  }
  if (!retry) held()
  const text = readPid(lockPath)
  const pid = Number(text)
  if (/^[0-9]+$/.test(text) && Number.isInteger(pid) && pid > 0) {
    let alive = false
    try { process.kill(pid, 0); alive = true } catch (err) { alive = err.code === 'EPERM' }
    if (alive) held()
  }
  const stale = `${lockPath}.${randomUUID()}.stale`
  try { renameSync(lockPath, stale) } catch { held() }
  // Another reclaimer may have replaced the stale lock first: put theirs back and stop.
  if (readPid(stale) !== text) {
    try { renameSync(stale, lockPath) } catch {}
    held()
  }
  rmSync(stale, { recursive: true, force: true })
  return acquire(false)
}
// No signal handlers: spawnSync blocks the event loop, so they could not run mid-body.
// finally releases the lock; a signal-killed holder leaves a dead pid that acquire reclaims.
// The lock is moved aside first so an emptied lock dir is never removed after another installer took it.
const release = () => {
  if (!locked) return
  locked = false
  const gone = `${lockPath}.${randomUUID()}.tmp`
  renameSync(lockPath, gone)
  rmSync(gone, { recursive: true, force: true })
}

try {
  acquire(true)
  const src = join(root, 'src')
  const all = existsSync(src) ? readdirSync(src).filter((p) => p !== 'hooks' && existsSync(join(src, p, 'plugin.src.json'))).sort() : []
  const plugins = [...new Set(wanted.length ? wanted : all)].sort()
  // One ledger per marketplace: the agy store is shared, and a ledger lists only plugins its marketplace may remove.
  const manifest = join(root, '.claude-plugin/marketplace.json')
  const marketplace = existsSync(manifest) ? readJSON(manifest).name : undefined
  if (typeof marketplace !== 'string' || !/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(marketplace)) fail(`missing or invalid marketplace name: ${manifest}`)
  const ledgerPath = join(config, `.multi-harness-agy.${marketplace}.json`)
  const readLedger = (path) => {
    const ledger = existsSync(path) ? readJSON(path) : {}
    if (!isObject(ledger) || (ledger.plugins !== undefined && !isObject(ledger.plugins))) fail(`invalid agy ledger: ${path}`)
    ledger.plugins ??= {}
    return ledger
  }
  const ledger = readLedger(ledgerPath)
  const saveLedger = () => writeAtomic(ledgerPath, JSON.stringify(ledger, null, 2) + '\n')
  // The shared ledger of earlier installers: claim only this checkout's plugins, leave the rest to their marketplace.
  if (existsSync(legacyPath)) {
    const legacy = readLedger(legacyPath)
    const claimed = all.filter((plugin) => legacy.plugins[plugin])
    for (const plugin of claimed) { ledger.plugins[plugin] ??= legacy.plugins[plugin]; delete legacy.plugins[plugin] }
    if (claimed.length) saveLedger()
    if (!Object.keys(legacy.plugins).length) rmSync(legacyPath)
    else if (claimed.length) writeAtomic(legacyPath, JSON.stringify(legacy, null, 2) + '\n')
  }

  // Preflight every selected and removed plugin before any write.
  const entries = list()
  const conflicts = []
  const installs = []
  const adopts = []
  const skipped = []
  for (const plugin of plugins) {
    if (!all.includes(plugin)) fail(`unknown or not-migrated plugin: ${plugin}`)
    const tree = join(root, plugin, 'agy')
    if (!existsSync(join(tree, 'plugin.json'))) {
      // A ref that predates agy has no tree: skip unless install.sh already owns the store copy.
      if (ledger.plugins[plugin]) fail(`missing generated agy tree: ${tree}`)
      warn(`${plugin}: no generated agy tree at this ref, skipping`)
      skipped.push(plugin)
      continue
    }
    if (readJSON(join(tree, 'plugin.json')).name !== plugin) fail(`agy manifest name differs from plugin: ${tree}`)
    const built = treeHash(tree)
    const path = storePath(entries, plugin)
    const current = storeHash(path)
    const owned = ledger.plugins[plugin]
    if (current !== null) {
      if (current !== built && owned && owned.hash !== current) conflicts.push(`${plugin}: store copy changed by user: ${path}`)
      else if (current !== built && !owned) conflicts.push(`${plugin}: store copy not installed by install.sh: ${path}`)
      // Store already holds the built bytes: record it, whether unledgered or a stale ledger hash.
      else if (current === built && owned?.hash !== built) adopts.push([plugin, built])
    }
    if (current !== built) installs.push([plugin, tree, built])
  }
  const removals = []
  for (const [plugin, owned] of Object.entries(ledger.plugins)) {
    if (all.includes(plugin)) continue
    const path = storePath(entries, plugin)
    const current = storeHash(path)
    if (current !== null && current !== owned?.hash) warn(`${plugin}: removed upstream but store copy changed by user, keeping ${path}`)
    else removals.push([plugin, current !== null])
  }
  if (conflicts.length) fail(`agy conflict (resolve with agy plugin uninstall <name>):\n  ${conflicts.join('\n  ')}`)

  for (const [plugin, hash] of adopts) { ledger.plugins[plugin] = { hash }; saveLedger() }
  // Sequential: agy deletes then copies the store dir, so installs never overlap.
  for (const [plugin, tree, built] of installs) {
    const path = agy('install', tree) ? storePath(list(), plugin) : null
    // Success needs exit 0, a listed store path named after the plugin, and the built bytes.
    if (!path?.endsWith(`/${plugin}`) || storeHash(path) !== built) fail(`agy plugin install failed: ${plugin}`)
    ledger.plugins[plugin] = { hash: built }
    saveLedger()
  }
  for (const [plugin, present] of removals) {
    if (present && (!agy('uninstall', plugin) || storePath(list(), plugin) !== null)) fail(`agy plugin uninstall failed: ${plugin}`)
    // Removes only an empty dir; agy leaves plugin_data behind on uninstall.
    try { rmdirSync(join(config, 'plugin_data', plugin)) } catch (e) { if (e.code !== 'ENOENT' && e.code !== 'ENOTEMPTY' && e.code !== 'EEXIST') throw e }
    delete ledger.plugins[plugin]
    saveLedger()
  }
  saveLedger()
  const versions = plugins.filter((p) => !skipped.includes(p)).map((p) => `${p} ${readFileSync(join(src, p, 'VERSION'), 'utf8').trim()}`)
  if (versions.length) console.log(`Installed agy plugins: ${versions.join(', ')} (updated ${installs.length}, removed ${removals.length})`)
} catch (e) {
  console.error(`install.sh: ${e.message}`)
  process.exitCode = 1
} finally {
  release()
}
function warn(message) { console.error(`install.sh: ${message}`) }
NODE
fi
printf '\nNext steps:\n'
if [ "$opencode_found" -eq 1 ]; then printf '  opencode debug config\n'; fi
if [ "$agy_step" -eq 1 ]; then printf '  agy plugin list --json\n'; fi
printf '  claude plugin validate "%s"\n' "$checkout"
case "$opencode_found$agy_step" in
  11) printf 'Restart OpenCode and agy to load the installed assets.\n' ;;
  10) printf 'Restart OpenCode to load the installed assets.\n' ;;
  01) printf 'Restart agy to load the installed assets.\n' ;;
esac
