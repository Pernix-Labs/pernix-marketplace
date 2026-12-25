#!/usr/bin/env node
// scripts/build.mjs — builds Claude Code, OpenCode, and agy plugin trees from the
// canonical sources under src/. Zero runtime dependencies.
//
// Usage:
//   scripts/build.mjs [--check] [--src-root DIR] [--out-root DIR]
//
//   --check      rebuild in memory and diff against the committed trees;
//                exit 1 naming every drifted/missing/extra file (CI gate)
//   --src-root   canonical source root (default: <repo>/src)
//   --out-root   output root (default: repo root)
//
// Ownership rule: the build writes ONLY <out-root>/<plugin>/ dirs that have a
// <src-root>/<plugin>/ source tree. Every other dir stays untouched.
//
// Generated output is deterministic: sorted keys, trailing newlines, stable
// file ordering — byte-identical across machines.

import {
  existsSync,
  chmodSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  realpathSync,
  lstatSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { basename, dirname, join, resolve, relative, isAbsolute } from 'node:path'
import { fileURLToPath } from 'node:url'

import { loadMarkdownSource, loadHooksYaml, validateSkillBody, ValidationError } from './lib/frontmatter.mjs'
import {
  emitAgent,
  emitClaudePluginJson,
  emitCommandClaudeSkill,
  emitCommandOpenCode,
  emitSkill,
} from './lib/emit.mjs'
import { emitClaudeHooksJson, emitOpenCodePluginTs, emitWrapClaudeSh } from './lib/hooks.mjs'
import { emitAgyAgent, emitAgyPluginJson } from './lib/agy.mjs'
import { emitAgyHooksJson, emitWrapAgySh, planAgyHooks } from './lib/agy-hooks.mjs'
import { SUPPORTED_HARNESSES } from './lib/harnesses.mjs'
import { KNOWN_OPENCODE_TOOLS } from './lib/opencode-tools.mjs'

const SCRIPT_DIR = dirname(realpathSync(fileURLToPath(import.meta.url)))
const REPO_ROOT = dirname(SCRIPT_DIR)

// OS junk never counts as generated content (checked or pruned).
const IGNORED_FILES = new Set(['.DS_Store'])
const SEMVER_RE = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/
const KEBAB_RE = /^[a-z0-9]+(-[a-z0-9]+)*$/

// Generated component directories to remove when they become empty.
const MANAGED_SUBTREES = ['.claude-plugin', 'skills', 'agents', 'hooks', 'opencode', 'agy', 'bin']
// Harnesses that accept a body-only agent override <name>.<h>.src.md.
const AGENT_OVERRIDE_HARNESSES = ['opencode', 'agy']

class BuildError extends Error {
  constructor(message) {
    super(message)
    this.name = 'BuildError'
  }
}

// --------------------------- source loading ---------------------------

function fail(message) {
  throw new BuildError(message)
}

function readText(path) {
  return readFileSync(path, 'utf8')
}

function listDir(path) {
  return readdirSync(path, { withFileTypes: true })
    .filter((e) => !IGNORED_FILES.has(e.name))
    .sort((a, b) => (a.name < b.name ? -1 : 1))
}

function walkFiles(root, rel = '') {
  const out = []
  if (!existsSync(root)) return out
  if (lstatSync(root).isSymbolicLink()) fail(`${root}: symlinks are not supported in build trees`)
  for (const entry of listDir(root)) {
    const relPath = rel ? `${rel}/${entry.name}` : entry.name
    if (entry.isDirectory()) {
      out.push(...walkFiles(join(root, entry.name), relPath))
    } else if (entry.isFile()) {
      out.push(relPath)
    } else {
      fail(`${join(root, entry.name)}: unsupported file type (symlinks are not supported)`)
    }
  }
  return out
}

function loadPluginMeta(srcRoot, name) {
  const dir = join(srcRoot, name)
  const metaFile = join(dir, 'plugin.src.json')
  let meta
  try {
    meta = JSON.parse(readText(metaFile))
  } catch (err) {
    fail(`src/${name}/plugin.src.json: invalid JSON (${err.message})`)
  }
  if (!meta || typeof meta !== 'object' || Array.isArray(meta)) fail(`src/${name}/plugin.src.json: metadata must be an object`)
  if (meta.name !== name) {
    fail(`src/${name}/plugin.src.json: name ${JSON.stringify(meta.name)} does not match directory name ${JSON.stringify(name)}`)
  }
  if (typeof meta.description !== 'string' || meta.description.trim() === '') {
    fail(`src/${name}/plugin.src.json: description must be a non-empty string`)
  }
  if (meta.author !== undefined && (typeof meta.author !== 'object' || meta.author === null || typeof meta.author.name !== 'string')) {
    fail(`src/${name}/plugin.src.json: author must be an object with a name string`)
  }
  const opencodeTools = meta.opencodeTools ?? []
  if (!Array.isArray(opencodeTools) || !opencodeTools.every((tool) => typeof tool === 'string')) {
    fail(`src/${name}/plugin.src.json: opencodeTools must be an array of strings`)
  }
  const seenTools = new Set()
  for (const tool of opencodeTools) {
    if (seenTools.has(tool)) fail(`src/${name}/plugin.src.json: duplicate OpenCode tool ${JSON.stringify(tool)}`)
    if (!KNOWN_OPENCODE_TOOLS.has(tool)) fail(`src/${name}/plugin.src.json: unknown OpenCode tool ${JSON.stringify(tool)}`)
    seenTools.add(tool)
  }
  const versionFile = join(dir, 'VERSION')
  if (!existsSync(versionFile)) fail(`src/${name}/VERSION: missing (single-line semver, the plugin's version source)`)
  const version = readText(versionFile).replace(/\r?\n$/, '')
  if (!SEMVER_RE.test(version)) {
    fail(`src/${name}/VERSION: must be a single-line semver string (e.g. 1.0.1), got ${JSON.stringify(version)}`)
  }
  const claudeMeta = { ...meta }
  delete claudeMeta.opencodeTools
  return { meta: claudeMeta, version, opencodeTools: [...opencodeTools] }
}

// Load one owned plugin's canonical sources. Returns a descriptor with all
// validated content; emission happens separately (and purely).
export function loadPlugin(srcRoot, name, sharedLibDir) {
  const dir = join(srcRoot, name)
  const rel = (p) => `src/${name}/${p}`
  const { meta, version, opencodeTools } = loadPluginMeta(srcRoot, name)
  // A skill body names its plugin version and the pinned CLI version (R5-6).
  const manifest = join(dir, 'bin', 'manifest.txt')
  const cli = existsSync(manifest) ? readText(manifest).match(/^version (\S+)$/m)?.[1] : undefined
  const stamp = (text) => text.replaceAll('{{PLUGIN_VERSION}}', version).replaceAll('{{CLI_VERSION}}', cli ?? '{{CLI_VERSION}}')

  // Skills: SKILL.src.md owns shared metadata and the default body. Optional
  // harness bodies replace it; other sibling files are copied to every target harness tree.
  const skills = []
  const skillsDir = join(dir, 'skills')
  if (existsSync(skillsDir)) {
    for (const entry of listDir(skillsDir)) {
      if (!entry.isDirectory()) fail(`${rel('skills')}: unexpected non-directory entry ${JSON.stringify(entry.name)}`)
      const skillDir = join(skillsDir, entry.name)
      const srcFile = join(skillDir, 'SKILL.src.md')
      if (!existsSync(srcFile)) {
        fail(`${rel(`skills/${entry.name}`)}: missing SKILL.src.md (skill dir names must carry one)`)
      }
      const source = loadMarkdownSource('skill', `src/${name}/skills/${entry.name}/SKILL.src.md`, stamp(readText(srcFile)))
      if (source.name !== entry.name) {
        fail(`src/${name}/skills/${entry.name}/SKILL.src.md: name ${JSON.stringify(source.name)} must equal the directory name`)
      }
      const targets = source.harnesses ?? SUPPORTED_HARNESSES
      const bodies = {}
      const overrideFiles = SUPPORTED_HARNESSES.map((harness) => `SKILL.${harness}.src.md`)
      for (const harness of SUPPORTED_HARNESSES) {
        const filename = `SKILL.${harness}.src.md`
        const file = join(skillDir, filename)
        if (!existsSync(file)) continue
        if (!targets.includes(harness)) {
          fail(`${rel(`skills/${entry.name}/${filename}`)}: override for harness "${harness}" not listed in harnesses (unused source)`)
        }
        const body = stamp(readText(file))
        if (/^\uFEFF?---[ \t]*(?:\r?\n|$)/.test(body)) fail(`${rel(`skills/${entry.name}/${filename}`)}: override must be body-only (no frontmatter)`)
        validateSkillBody(rel(`skills/${entry.name}/${filename}`), body)
        bodies[harness] = body
      }
      if (targets.every((harness) => bodies[harness] !== undefined) && source.body.trim()) {
        fail(`${rel(`skills/${entry.name}/SKILL.src.md`)}: default body is unused when all harness overrides exist`)
      }
      const assets = walkFiles(skillDir).filter((f) => f !== 'SKILL.src.md' && !overrideFiles.includes(f))
      skills.push({ source, bodies, assets, dir: skillDir })
    }
  }

  // Commands: single-file prompt templates; $ARGUMENTS/$N allowed in body.
  const commands = []
  const commandsDir = join(dir, 'commands')
  if (existsSync(commandsDir)) {
    for (const entry of listDir(commandsDir)) {
      if (!entry.isFile() || !entry.name.endsWith('.src.md')) {
        fail(`${rel('commands')}: unexpected entry ${JSON.stringify(entry.name)} (expected <name>.src.md)`)
      }
      const stem = entry.name.slice(0, -'.src.md'.length)
      const file = join(commandsDir, entry.name)
      const source = loadMarkdownSource('command', `src/${name}/commands/${entry.name}`, readText(file))
      if (source.name !== stem) {
        fail(`src/${name}/commands/${entry.name}: name ${JSON.stringify(source.name)} must equal the file name stem ${JSON.stringify(stem)}`)
      }
      commands.push({ source })
    }
  }

  // Agents: canonical file name must equal the frontmatter name.
  // <name>.<h>.src.md is a body-only override of agent <name> for harness h.
  const agents = []
  const agentsDir = join(dir, 'agents')
  if (existsSync(agentsDir)) {
    const overrides = []
    for (const entry of listDir(agentsDir)) {
      if (!entry.isFile() || !entry.name.endsWith('.src.md')) {
        fail(`${rel('agents')}: unexpected entry ${JSON.stringify(entry.name)} (expected <name>.src.md)`)
      }
      const file = join(agentsDir, entry.name)
      const harness = AGENT_OVERRIDE_HARNESSES.find((h) => entry.name.endsWith(`.${h}.src.md`))
      if (harness !== undefined) {
        const body = readText(file)
        if (/^\uFEFF?---[ \t]*(?:\r?\n|$)/.test(body)) fail(`${rel(`agents/${entry.name}`)}: override must be body-only (no frontmatter)`)
        overrides.push({ harness, stem: entry.name.slice(0, -`.${harness}.src.md`.length), body })
        continue
      }
      const stem = entry.name.slice(0, -'.src.md'.length)
      const source = loadMarkdownSource('agent', `src/${name}/agents/${entry.name}`, readText(file))
      if (source.name !== stem) {
        fail(`src/${name}/agents/${entry.name}: name ${JSON.stringify(source.name)} must equal the file name stem ${JSON.stringify(stem)}`)
      }
      agents.push({ source, bodies: {} })
    }
    for (const { harness, stem, body } of overrides) {
      const agent = agents.find(({ source }) => source.name === stem)
      if (!agent) fail(`${rel(`agents/${stem}.${harness}.src.md`)}: override has no matching agent ${stem}.src.md`)
      agent.bodies[harness] = body
    }
  }

  // {{AGENT_BODY:<name>}} in a skill body is that agent's body: text both carry keeps one source.
  const withAgents = (file, text) => text.replace(/\{\{AGENT_BODY:([^}]*)\}\}/g, (_, n) => {
    const agent = agents.find(({ source }) => source.name === n)
    if (!agent) fail(`${file}: {{AGENT_BODY:${n}}} names no agent in ${rel('agents')}`)
    return agent.source.body
  })
  for (const { source, bodies } of skills) {
    source.body = withAgents(source.file, source.body)
    for (const h of Object.keys(bodies)) bodies[h] = withAgents(source.file, bodies[h])
  }

  // agy-only plain files: src/<plugin>/agy/bin/ (flat, regular files) is the
  // only accepted entry; other harnesses ignore it.
  let agyBin = null
  const agyDir = join(dir, 'agy')
  if (existsSync(agyDir)) {
    if (lstatSync(agyDir).isSymbolicLink() || !lstatSync(agyDir).isDirectory()) fail(`${rel('agy')}: must be a directory`)
    for (const entry of listDir(agyDir)) {
      if (entry.name !== 'bin' || !entry.isDirectory()) {
        fail(`${rel(`agy/${entry.name}`)}: unexpected entry (only agy/bin/ is supported)`)
      }
    }
    const binDir = join(agyDir, 'bin')
    if (existsSync(binDir)) {
      const files = []
      for (const entry of listDir(binDir)) {
        if (!entry.isFile()) fail(`${rel(`agy/bin/${entry.name}`)}: agy/bin/ must be flat regular files`)
        files.push(entry.name)
      }
      agyBin = { dir: binDir, files }
    }
  }

  // Plain plugin files: src/<plugin>/bin/ (flat, regular files) ships to every
  // harness tree that runs hooks (<p>/bin/ and <p>/agy/bin/).
  let bin = null
  const pluginBinDir = join(dir, 'bin')
  if (existsSync(pluginBinDir)) {
    if (lstatSync(pluginBinDir).isSymbolicLink() || !lstatSync(pluginBinDir).isDirectory()) fail(`${rel('bin')}: must be a directory`)
    const files = []
    for (const entry of listDir(pluginBinDir)) {
      if (!entry.isFile()) fail(`${rel(`bin/${entry.name}`)}: bin/ must be flat regular files`)
      if (agyBin?.files.includes(entry.name)) fail(`${rel(`bin/${entry.name}`)}: also in ${rel('agy/bin/')}`)
      const mode = lstatSync(join(pluginBinDir, entry.name)).mode & 0o111 ? 0o755 : 0o644
      files.push({ name: entry.name, mode })
    }
    bin = { dir: pluginBinDir, files }
  }

  // Hooks: declarations + bin scripts + the shared lib (copied per emitting
  // plugin from src/hooks/lib/).
  let hooks = null
  const hooksDir = join(dir, 'hooks')
  if (existsSync(hooksDir)) {
    const declFile = join(hooksDir, 'hooks.src.yaml')
    if (!existsSync(declFile)) fail(`${rel('hooks')}: directory exists but hooks.src.yaml is missing`)
    hooks = loadHooksYaml(`src/${name}/hooks/hooks.src.yaml`, readText(declFile))
    const binDir = join(hooksDir, 'bin')
    if (!existsSync(binDir)) fail(`${rel('hooks')}: bin/ missing (each declared hook id needs bin/<id>.sh)`)
    const binFiles = walkFiles(binDir)
    const declared = new Set(hooks.map((h) => `${h.id}.sh`))
    for (const f of binFiles) {
      if (f.includes('/')) fail(`${rel(`hooks/bin/${f}`)}: bin/ must be flat (one script per hook id)`)
      if (!declared.has(f)) fail(`${rel(`hooks/bin/${f}`)}: not declared in hooks.src.yaml (every bin script must be a declared hook)`)
    }
    for (const h of hooks) {
      if (!binFiles.includes(`${h.id}.sh`)) {
        fail(`${rel('hooks/hooks.src.yaml')}: hook '${h.id}' has no bin/${h.id}.sh`)
      }
    }
    hooks = {
      declarations: hooks,
      binDir,
      libFiles: existsSync(sharedLibDir) ? walkFiles(sharedLibDir) : [],
      libDir: sharedLibDir,
    }
  }

  const readmeFile = join(dir, 'README.md')
  const readme = existsSync(readmeFile) ? readFileSync(readmeFile) : null

  return { name, meta, version, opencodeTools, skills, commands, agents, agyBin, bin, hooks, readme }
}

// --------------------------- validation (cross-plugin) ---------------------------

function validateNamespaces(plugins) {
  const seen = new Map() // skill/command name -> file (Claude skills/ + OpenCode global namespace)
  const agents = new Map()
  for (const plugin of plugins) {
    for (const { source } of plugin.skills) {
      const prev = seen.get(source.name)
      if (prev) fail(`name collision: '${source.name}' defined in both ${prev} and ${source.file}`)
      seen.set(source.name, source.file)
    }
    for (const { source } of plugin.commands) {
      const prev = seen.get(source.name)
      if (prev) fail(`name collision: '${source.name}' defined in both ${prev} and ${source.file}`)
      seen.set(source.name, source.file)
    }
    // Agents have their own namespace in every harness, as in scripts/install.sh: a skill and an agent may share a name.
    for (const { source } of plugin.agents) {
      const prev = agents.get(source.name)
      if (prev) fail(`agent name collision: '${source.name}' defined in both ${prev} and ${source.file}`)
      agents.set(source.name, source.file)
    }
  }
}

export { validateNamespaces, discoverPlugins, diffManifest, BuildError }

// --------------------------- emission ---------------------------

// Skill output root per harness, relative to the plugin dir.
const SKILL_ROOT = { claude: 'skills', opencode: 'opencode/skills', agy: 'agy/skills' }

// Build the full output manifest: Map<outRoot-relative path, string|Buffer>.
// Pure — no writes; both --check and the write path share it. agy omission
// notices are collected on manifest.notices for the CLI to print once.
export function buildManifest(srcRoot, plugins) {
  const manifest = new Map()
  manifest.modes = new Map()
  manifest.notices = []
  const put = (path, content, mode = 0o644) => {
    if (manifest.has(path)) fail(`internal error: duplicate manifest path ${path}`)
    manifest.set(path, content)
    manifest.modes.set(path, mode)
  }

  for (const plugin of plugins) {
    const p = plugin.name
    put(`${p}/.claude-plugin/plugin.json`, emitClaudePluginJson(plugin.meta, plugin.version))
    if (plugin.readme !== null) put(`${p}/README.md`, plugin.readme)

    for (const { source, bodies, assets, dir } of plugin.skills) {
      const targets = source.harnesses ?? SUPPORTED_HARNESSES
      for (const harness of targets) {
        put(`${p}/${SKILL_ROOT[harness]}/${source.name}/SKILL.md`, emitSkill(source, harness, bodies[harness] ?? source.body))
      }
      for (const asset of assets) {
        const bytes = readFileSync(join(dir, asset))
        const mode = lstatSync(join(dir, asset)).mode & 0o111 ? 0o755 : 0o644
        for (const harness of targets) put(`${p}/${SKILL_ROOT[harness]}/${source.name}/${asset}`, bytes, mode)
      }
    }

    for (const { source } of plugin.commands) {
      put(`${p}/skills/${source.name}/SKILL.md`, emitCommandClaudeSkill(source))
      put(`${p}/opencode/commands/${source.name}.md`, emitCommandOpenCode(source))
      manifest.notices.push(`build.mjs: agy: ${p}/commands/${source.name} not emitted (agy loads no commands)`)
    }

    for (const { source, bodies } of plugin.agents) {
      put(`${p}/agents/${source.name}.md`, emitAgent(source, 'claude'))
      put(`${p}/opencode/agents/${source.name}.md`, emitAgent(source, 'opencode', bodies.opencode ?? source.body))
      put(`${p}/agy/agents/${source.name}.md`, emitAgyAgent(source, bodies.agy ?? source.body))
    }

    if (plugin.hooks) {
      put(`${p}/hooks/hooks.json`, emitClaudeHooksJson(p, plugin.hooks.declarations))
      put(`${p}/hooks/wrap-claude.sh`, emitWrapClaudeSh(p, plugin.hooks.declarations))
      for (const h of plugin.hooks.declarations) {
        put(`${p}/hooks/bin/${h.id}.sh`, readFileSync(join(plugin.hooks.binDir, `${h.id}.sh`)))
      }
      for (const lib of plugin.hooks.libFiles) {
        put(`${p}/hooks/lib/${lib}`, readFileSync(join(plugin.hooks.libDir, lib)))
      }
    }
    if (plugin.hooks || plugin.opencodeTools.length > 0) {
      put(`${p}/opencode/plugin.ts`, emitOpenCodePluginTs(p, plugin.hooks?.declarations ?? [], plugin.opencodeTools))
    }

    put(`${p}/agy/plugin.json`, emitAgyPluginJson(plugin.meta))
    if (plugin.hooks) {
      const { wired, dropped, partial } = planAgyHooks(p, plugin.hooks.declarations)
      for (const { id, matcher } of dropped) {
        manifest.notices.push(`build.mjs: agy: ${p}/hooks/${id} not wired (matcher ${JSON.stringify(matcher)} maps to no agy tool)`)
      }
      for (const { id, matcher, tools } of partial) {
        manifest.notices.push(`build.mjs: agy: ${p}/hooks/${id} matcher ${JSON.stringify(matcher)} drops ${tools.join(', ')} (no agy tool)`)
      }
      put(`${p}/agy/hooks.json`, emitAgyHooksJson(p, wired))
      put(`${p}/agy/hooks/wrap-agy.sh`, emitWrapAgySh(p, wired), 0o755)
      for (const h of wired) {
        put(`${p}/agy/hooks/bin/${h.id}.sh`, readFileSync(join(plugin.hooks.binDir, `${h.id}.sh`)), 0o755)
      }
      for (const lib of plugin.hooks.libFiles) {
        put(`${p}/agy/hooks/lib/${lib}`, readFileSync(join(plugin.hooks.libDir, lib)))
      }
    }
    for (const file of plugin.agyBin?.files ?? []) {
      put(`${p}/agy/bin/${file}`, readFileSync(join(plugin.agyBin.dir, file)), 0o755)
    }
    for (const { name, mode } of plugin.bin?.files ?? []) {
      const bytes = readFileSync(join(plugin.bin.dir, name))
      put(`${p}/bin/${name}`, bytes, mode)
      put(`${p}/agy/bin/${name}`, bytes, mode)
    }
  }
  return manifest
}

// --------------------------- check / write ---------------------------

function onDiskFiles(outRoot, plugin) {
  return new Set(walkFiles(join(outRoot, plugin)).map((f) => `${plugin}/${f}`))
}

function diffManifest(manifest, outRoot, pluginNames) {
  const problems = []
  for (const plugin of pluginNames) {
    const disk = onDiskFiles(outRoot, plugin)
    const expected = new Set([...manifest.keys()].filter((k) => k.startsWith(`${plugin}/`)))
    for (const path of [...expected].sort()) {
      const abs = join(outRoot, path)
      if (!existsSync(abs)) {
        problems.push(`missing: ${path}`)
        continue
      }
      const want = manifest.get(path)
      const have = readFileSync(abs)
      const wantBytes = typeof want === 'string' ? Buffer.from(want, 'utf8') : want
      if (!wantBytes.equals(have)) problems.push(`drifted: ${path}`)
      if ((lstatSync(abs).mode & 0o111) !== ((manifest.modes.get(path) ?? 0o644) & 0o111)) problems.push(`mode drifted: ${path}`)
    }
    for (const path of [...disk].sort()) {
      if (!expected.has(path)) problems.push(`extra: ${path}`)
    }
  }
  return problems
}

function materialize(manifest, outRoot, pluginNames) {
  let written = 0
  for (const path of [...manifest.keys()].sort()) {
    const abs = join(outRoot, path)
    const content = manifest.get(path)
    const bytes = typeof content === 'string' ? Buffer.from(content, 'utf8') : content
    mkdirSync(dirname(abs), { recursive: true })
    if (!existsSync(abs) || !bytes.equals(readFileSync(abs))) {
      writeFileSync(abs, bytes)
      written++
    }
    const mode = manifest.modes.get(path) ?? 0o644
    if ((lstatSync(abs).mode & 0o777) !== mode) chmodSync(abs, mode)
  }
  // Prune: remove files inside managed subtrees that the build no longer
  // emits, then remove now-empty managed directories bottom-up.
  let pruned = 0
  for (const plugin of pluginNames) {
    for (const path of [...onDiskFiles(outRoot, plugin)].sort()) {
      if (!manifest.has(path)) {
        rmSync(join(outRoot, path))
        pruned++
      }
    }
    for (const sub of [...MANAGED_SUBTREES].reverse()) {
      const root = join(outRoot, plugin, sub)
      removeIfEmpty(root)
    }
  }
  return { written, pruned }
}

function removeIfEmpty(dir) {
  if (!existsSync(dir)) return
  let allEmpty = true
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (IGNORED_FILES.has(entry.name)) continue
    if (entry.isDirectory()) {
      removeIfEmpty(join(dir, entry.name))
      if (existsSync(join(dir, entry.name))) allEmpty = false
    } else {
      allEmpty = false
    }
  }
  if (allEmpty) rmSync(dir, { recursive: true })
}

// --------------------------- CLI ---------------------------

function parseArgs(argv) {
  const args = { check: false, srcRoot: null, outRoot: null }
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]
    if (arg === '--check') args.check = true
    else if (arg === '--src-root' || arg === '--out-root') {
      const value = argv[++i]
      if (!value || value.startsWith('--')) fail(`${arg}: missing directory value`)
      args[arg === '--src-root' ? 'srcRoot' : 'outRoot'] = value
    }
    else if (arg.startsWith('--src-root=')) args.srcRoot = arg.slice('--src-root='.length)
    else if (arg.startsWith('--out-root=')) args.outRoot = arg.slice('--out-root='.length)
    else {
      console.error(`build.mjs: unknown argument ${JSON.stringify(arg)}`)
      process.exit(2)
    }
  }
  return args
}

function discoverPlugins(srcRoot) {
  if (!existsSync(srcRoot)) return []
  const plugins = []
  for (const entry of listDir(srcRoot)) {
    if (!entry.isDirectory()) continue
    if (entry.name === 'hooks') continue
    if (!KEBAB_RE.test(entry.name)) fail(`${srcRoot}/${entry.name}: invalid plugin directory name`)
    if (!existsSync(join(srcRoot, entry.name, 'plugin.src.json'))) {
      fail(`${srcRoot}/${entry.name}/plugin.src.json: missing metadata for owned plugin`)
    }
    plugins.push(entry.name)
  }
  return plugins.sort()
}

function main() {
  const args = parseArgs(process.argv.slice(2))
  const physicalPath = (path) => existsSync(path) ? realpathSync(path) : join(physicalPath(dirname(path)), basename(path))
  const srcRoot = physicalPath(resolve(args.srcRoot ?? join(REPO_ROOT, 'src')))
  const outRoot = physicalPath(resolve(args.outRoot ?? REPO_ROOT))

  const pluginNames = discoverPlugins(srcRoot)
  for (const name of pluginNames) {
    const target = join(outRoot, name)
    if (existsSync(target) && lstatSync(target).isSymbolicLink()) fail(`${target}: output plugin must not be a symlink`)
    const inside = relative(target, srcRoot)
    const reverse = relative(srcRoot, target)
    if ((!isAbsolute(inside) && !inside.startsWith('..')) || (!isAbsolute(reverse) && !reverse.startsWith('..'))) {
      fail(`${target}: output would overwrite canonical sources`)
    }
    onDiskFiles(outRoot, name)
  }
  const sharedLibDir = join(srcRoot, 'hooks', 'lib')
  const plugins = pluginNames.map((name) => loadPlugin(srcRoot, name, sharedLibDir))
  validateNamespaces(plugins)

  const manifest = buildManifest(srcRoot, plugins)
  for (const notice of manifest.notices) console.error(notice)

  if (args.check) {
    const problems = diffManifest(manifest, outRoot, pluginNames)
    if (problems.length > 0) {
      console.error(`build.mjs --check: generated output has drifted from src/ (${problems.length} problem(s)):`)
      for (const problem of problems) console.error(`  ${problem}`)
      console.error('Run: node scripts/build.mjs')
      process.exitCode = 1
      return
    }
    console.log(`build.mjs --check: clean (${pluginNames.length} owned plugin(s), ${manifest.size} generated file(s))`)
    return
  }

  const { written, pruned } = materialize(manifest, outRoot, pluginNames)
  console.log(
    `build.mjs: ${pluginNames.length} plugin(s) → ${manifest.size} file(s)` +
      ` (wrote ${written}, pruned ${pruned})` +
      (pluginNames.length ? ` [${pluginNames.join(', ')}]` : ' (no owned plugins)'),
  )
}

// CLI entry — guarded so tests can import this module without side effects.
const invokedAsCli =
  process.argv[1] && existsSync(process.argv[1]) && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)

if (invokedAsCli) {
  try {
    main()
  } catch (err) {
    if (err instanceof BuildError || err instanceof ValidationError) {
      console.error(`build.mjs: ${err.message}`)
      process.exit(1)
    }
    throw err
  }
}
