// pernix skill (plugin-skill R1-R4, R9): reads the emitted tree and the CLI sources as text only.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { parseFrontmatter, unquote } from '../../scripts/lib/yaml.mjs'
import { declaredFlags, formOf } from '../helpers/cli-forms.mjs'
import { isolatedEnv, scratchDir } from '../helpers/isolated-env.mjs'

const REPO = fileURLToPath(new URL('../../', import.meta.url))
const read = (rel) => readFileSync(join(REPO, rel), 'utf8')
const SKILLS = ['pernix/skills/pernix/SKILL.md', 'pernix/opencode/skills/pernix/SKILL.md', 'pernix/agy/skills/pernix/SKILL.md']
const SKILL = read(SKILLS[0])
const CLI = 'crates/pernix-cli/src'
const HELP = read(`${CLI}/watch.rs`).match(/pub const HELP: &str = "\\\n([\s\S]*?)\n";/)[1]
const SECTIONS = ['Reach', 'Claim', 'Items', 'Spike', 'Docs', 'Threads', 'Project', 'Role agents', 'Gates', 'Doorbell', 'Messages', 'Experts', 'Exit codes', 'Never']
const FORBIDDEN = /monitor|re-arm|rearm|arm a watch|arm the watch|run_in_background|persistent: true/i
const fm = (key) => unquote(parseFrontmatter(SKILL).entries.find((e) => e.key === key).raw)

function section(name) {
  const m = SKILL.match(new RegExp(`^## ${name}\\n([\\s\\S]*?)(?=^## |(?![\\s\\S]))`, 'm'))
  assert.ok(m, `section ${name}`)
  return m[1]
}
const has = (text, ...needles) => { for (const n of needles) assert.ok(text.includes(n), `missing ${JSON.stringify(n)}`) }

function walk(rel) {
  const abs = join(REPO, rel)
  if (!existsSync(abs)) return []
  if (statSync(abs).isFile()) return [rel]
  return readdirSync(abs).flatMap((e) => walk(`${rel}/${e}`))
}

// Code text: inline spans and fenced block lines.
function codeTexts(md) {
  const out = []
  const rest = md.replace(/^```[^\n]*\n([\s\S]*?)^```$/gm, (_, block) => { out.push(...block.split('\n')); return '' })
  for (const m of rest.matchAll(/`([^`\n]+)`/g)) out.push(m[1])
  return out
}
// Each `pernix <args>` in code text; `"$PERNIX_BIN"` counts as `pernix`.
function commands(md) {
  const out = []
  for (const text of codeTexts(md)) {
    const t = text.replaceAll('"$PERNIX_BIN"', 'pernix')
    // Placeholders may hold `|` (value lists); blank them so the stage split sees only real pipes.
    const u = t.replace(/<[^<>]*>/g, '<x>')
    for (const m of u.matchAll(/(?:^|[\s(])pernix ((?:(?!\bpernix )[^|])*)/g)) out.push(m[1].trim())
  }
  return out
}

test('skill emitted for claude, opencode and agy', () => {
  for (const rel of SKILLS) assert.equal(read(rel), SKILL, rel)
  assert.ok(existsSync(join(REPO, 'src/pernix/skills/pernix/SKILL.src.md')))
  const overrides = readdirSync(join(REPO, 'src/pernix/skills/pernix')).filter((f) => f !== 'SKILL.src.md')
  // experts.md: Experts details beside the skill, for its size cap (foreman ruling msg_9f657296af52).
  assert.deepEqual(overrides.sort(), ['experts.md', 'foreman-resume.md'])
  for (const rel of SKILLS) assert.equal(read(rel.replace('SKILL.md', 'experts.md')), read('src/pernix/skills/pernix/experts.md'), rel)
})

test('build check clean', (t) => {
  const scratch = scratchDir(t, 'pernix-skill-')
  const r = spawnSync(process.execPath, [join(REPO, 'scripts/build.mjs'), '--check'], { cwd: REPO, env: isolatedEnv(scratch), encoding: 'utf8', timeout: 60_000 })
  assert.equal(r.status, 0, r.stderr + r.stdout)
})

test('description names triggers and fits 1024', () => {
  const desc = fm('description')
  assert.ok(desc.length >= 1 && desc.length <= 1024)
  has(desc, 'Orca message from pernix', 'pernix watch --drain', 'it_ plus 10 hex', 'items', 'Spec docs', 'threads', 'approvals', 'reviews', 'QA', 'PRs')
  assert.equal(fm('name'), 'pernix')
})

test('skill is model-invocable', () => {
  const src = read('src/pernix/skills/pernix/SKILL.src.md')
  for (const text of [src, ...SKILLS.map(read)]) {
    assert.doesNotMatch(text, /disable-model-invocation:\s*true/)
    assert.doesNotMatch(text, /^allowed-tools:/m)
  }
})

test('each SKILL.md at most 16384 bytes', () => {
  for (const rel of SKILLS) assert.ok(statSync(join(REPO, rel)).size <= 16384, rel)
})

test('writing is rich markdown with links as [text](url)', () => {
  has(SKILL.split('\n## ')[0], 'in markdown', '`[text](url)`, never bare URLs', 'commands in backticks')
})

test('sections in order', () => {
  assert.deepEqual([...SKILL.matchAll(/^## (.+)$/gm)].map((m) => m[1]), SECTIONS)
})

test('reach section', () => {
  has(section('Reach'), '`pernix`', '`"$PERNIX_BIN"`', '`pernix daemon status`', 'exit 3 (daemon unreachable)', '`pernix daemon start` once', 'report', 'bootstrap installs or upgrades')
})

test('claim section', () => {
  has(section('Claim'), '`ORCA_TERMINAL_HANDLE`', '`ORCA_PANE_KEY`', '`ORCA_WORKTREE_ID`', 'Never set, change or unset', '`PERNIX_AGENT`', '`PERNIX_MODEL`',
    'PERNIX_AGENT=<agent> PERNIX_MODEL=<model> pernix', 'Exit 13', 'Never retry as another identity', 'An Orca restart can give your terminal a new handle', 'needs a new terminal')
})

test('items section', () => {
  has(section('Items'), '`pernix item list --json`', '`pernix item show <id> --json`', '`pernix item create', '`pernix item edit <id>', '`pernix item move <id> --to <status>`',
    '`pernix item dep add <id> <target>`', '`pernix item dep rm <id> <target>`', '`pernix item attach <id> <path>`', '`pernix item notes <id> <attachment>`',
    'Never pass `--auto-approve` or `--auto-merge` to an item create: exit 10, only the human sets them', "create without it and ask the human on the new item's thread",
    '`pernix item edit <id> --type <task|spike>` exits 10 naming `SetAutoApprove`:', 'any own Auto Approve value,', 'Task or Spike to Spec is never refused that way',
    '`--qa <yes|no>`', '`pernix item qa <id> <yes|no>`', '`QaUndeclared`', '`--relates-to <item id>`')
})

test('spike section', () => {
  has(section('Spike'), 'Planned -> In Progress -> Done', '`pernix spike report <id> <file>`', 'voids its acceptance', '`pernix spike accept <id>`', '--relates-to <spike id>',
    '`pernix spike accept <id> --no-follow-up "<reason>"`')
})

test('docs section', () => {
  has(section('Docs'), '`requirements`', '`design`', '`tasks`', 'local files', '`pernix doc upload <id> <doc> <path>`', '`pernix doc submit <id> <doc>`',
    '`pernix item notes <id> <attachment>`', 'Never edit a doc under `.pernix/`')
})

test('threads section', () => {
  has(section('Threads'), 'A new comment opens a new thread', '`pernix thread open <id>', 'A follow-up replies inside its thread', '`pernix thread reply <id> <thread>',
    '`pernix thread resolve <id> <thread>`', '`pernix thread reopen <id> <thread>`', '`pernix thread read <id> <thread>`', '`--needs-reply`', '`--cite <item id>`', '`--body-file <file>`')
})

test('project section', () => {
  const p = section('Project')
  has(p, '`pernix project show --project <key>`', '`pernix project charter --project <key>`', '`pernix project rulings --project <key> --json`', '`pernix project context --project <key>`',
    '`pernix project history --project <key>`', '`--all` adds retired', 'Every agent may read', '`<key>` is the item\'s `project` in `pernix item show <id> --json`', 'never from memory', 'no doorbell',
    'who changed what; not an event feed', 'empty view, exit 0, with `repos` at least 1 and no `unreadable`', 'read no other file', 'never ask the human to migrate', 'exit 16: no such project', 'A read of a known project exits 0', '`repos` 0 or a non-empty `unreadable` in `pernix project show --project <key> --json`: project data is unknown; never treat the rulings as empty',
    'Exit 18: retry at the next wake with the same `--key`', 'Exit 16: fix `<key>`', 'foreman or human only', '`pernix project ruling add --project <key> --quote "<verbatim>"`', '`--quote-file <file>`',
    '`--item <id>`', '`--given <utc>`', '`pernix project context add --project <key> --path <path> --why "<line>"`', '`--link <url>`', '`pernix project context rm --project <key> <id>`',
    '`pernix project charter edit` and `pernix project ruling retire` are human only')
  // Reads of a known project exit 0 (project.rs project_view); exit 18 only on writes.
  for (const l of p.split('\n').filter((l) => /\b[Ee]xit 18\b/.test(l))) has(l, '`pernix project ruling add', '`pernix project context add')
})

test('exit 16 names project entries', () => {
  assert.match(section('Exit codes'), /^\| 16 \| not-found \| no such item, thread, file, project, ruling or context entry \|$/m)
})

test('pernix and pernixd upgraded together', () => {
  has(section('Reach'), 'The session bootstrap installs or upgrades `pernix` and `pernixd` together. You do nothing for it.')
  assert.match(section('Exit codes'), /^\| 4 \| protocol \| CLI and daemon protocols differ: upgrade `pernix` and `pernixd` together; stop and report\. `pernix worker dispose` and `pernix worker rm-worktree`: a live dispatch \|$/m)
  const lines = SKILL.split('\n').filter((l) => /upgrad/i.test(l))
  assert.ok(lines.length >= 2)
  for (const l of lines) has(l, '`pernix`', '`pernixd`')
})

test('gates section', () => {
  has(section('Gates'), 'Auto Approve set waits for the human', 'verbally', '`pernix doc approve <id> <doc> --via verbal --quote "<verbatim>"`', '`--via auto-approve`', 'only the foreman',
    'Never approve, review or QA work you implemented', '`pernix-review` skill, then', '`pernix review record <id>', '`pernix qa run', '`pernix qa waive',
    '`pernix pr ci', '`pernix pr verdict')
})

test('qa commands are run and waive only, by case id', () => {
  const gates = section('Gates')
  assert.doesNotMatch(SKILL, /pernix qa (cases|case-review)|docs\/test-cases\//)
  has(gates, '`CaseMismatch`', '`fail:case` sends `test-cases` back to `changes-requested`')
  has(section('Docs'), '`requirements`, `design`, `test-cases` and `tasks`', '`### TC<n> <title>` heading with a `Covers: R<n>.<n>` line', '`CasesInvalid`')
})

test('doorbell section', () => {
  has(section('Doorbell'), 'Orca message from `pernix`', '`pernix watch --drain`', '`pernix: caught up`', 'exits 0', '`<item> <key>/<group>` are repeats', 'Drop them',
    'OpenCode and agy take the wake at turn end', 'auto-watch', '`pernix watch --item <id> --drain`')
})

test('codex unsupported stated', () => {
  has(section('Doorbell'), 'Codex is not supported for doorbells: its sandbox blocks `orca`, with no workaround.')
})

test('never section', () => {
  has(section('Never'), 'files under `.pernix/` by hand', 'git commands in `.pernix/`', 'claim variables', 'approve, review or QA your own work', 'Monitor', 'background watch',
    'The `.pernix/` guard is a seat belt, not a security boundary: a path built at run time passes.')
})

test('doorbell text equals watch HELP', () => {
  const help = HELP.split('\n').map((l) => l.trim()).filter((l) => /^(subject|body):/.test(l))
  assert.equal(help.length, 2)
  const quoted = section('Doorbell').match(/^```text\n([\s\S]*?)\n```$/m)[1].split('\n')
  assert.deepEqual(quoted, help)
})

test('exit codes match exit.rs', () => {
  const kebab = (s) => s.replace(/([a-z])([A-Z])/g, '$1-$2').toLowerCase()
  const src = new Map([[0, 'ok']])
  for (const m of read(`${CLI}/exit.rs`).matchAll(/(?:Local|ErrorKind)::(\w+) => (\d+)/g)) src.set(Number(m[2]), kebab(m[1]))
  const rows = [...section('Exit codes').matchAll(/^\| (\d+) \| ([a-z-]+) \| .+ \|$/gm)].map((m) => [Number(m[1]), m[2]])
  for (const code of src.keys()) assert.ok(rows.some(([c]) => c === code), `code ${code}`)
  for (const [code, name] of rows) assert.equal(name, src.get(code), `code ${code}`)
  // Exit 3 is the transport failure; `unavailable` is the wire kind of exit 18.
  assert.match(section('Exit codes'), /^\| 3 \| unreachable \| daemon unreachable \|$/m)
})

// Kebab-case serde names of `pub enum <name>` in a pernix-model file; a `V(Inner)` variant gives `v:<inner>`.
function enumValues(file, name) {
  const body = read(`crates/pernix-model/src/${file}`).match(new RegExp(`pub enum ${name} \\{([^}]*)\\}`))[1]
  const kebab = (s) => s.replace(/([a-z])([A-Z])/g, '$1-$2').toLowerCase()
  return body.split('\n').map((l) => l.trim()).filter((l) => /^[A-Z]/.test(l)).flatMap((l) => {
    const [, v, inner] = l.match(/^(\w+)(?:\((\w+)\))?/)
    return inner ? enumValues(file, inner).map((x) => `${kebab(v)}:${x}`) : [kebab(v)]
  })
}

test('enum placeholders list their clap values', () => {
  const cases = [
    [/pernix item create [^`]*--type <([^>]+)>/g, 'status.rs', 'ItemType'],
    [/--until <([^>]+)>/g, 'item.rs', 'Until'],
    [/pernix review record [^`]*--verdict <([^>]+)>/g, 'review.rs', 'Verdict'],
    [/pernix pr ci [^`]*--ci <([^>]+)>/g, 'pr.rs', 'Ci'],
    [/pernix pr verdict <id> <([^>]+)>/g, 'pr.rs', 'PrVerdict'],
    [/--size <([^>]*\|[^>]*)>/g, 'status.rs', 'Size'],
    [/--category <([^>]*\|[^>]*)>/g, 'status.rs', 'Category'],
    [/--priority <([^>]*\|[^>]*)>/g, 'status.rs', 'Priority'],
  ]
  assert.deepEqual(enumValues('pr.rs', 'Ci'), ['pending', 'green', 'red:own', 'red:infra', 'red:flake'])
  for (const [re, file, name] of cases) {
    const hits = [...SKILL.matchAll(re)].map((m) => m[1])
    assert.ok(hits.length >= 1, `no placeholder for ${name}: ${re}`)
    for (const h of hits) assert.deepEqual(h.split('|'), enumValues(file, name), `${name}: <${h}>`)
  }
})

test('qa lines show each --case form', () => {
  const cli = read(`${CLI}/cli.rs`)
  const caseDoc = (struct) => cli.match(new RegExp(`pub struct ${struct} \\{[\\s\\S]*?/// \`([^\`]+)\` \\(repeatable\\)\\.\\n\\s*#\\[arg\\(long = "case"\\)\\]`))[1]
  // The case NAME is the approved test-cases id (R5.3): the manual names it TC<n>.
  const outcomes = caseDoc('QaRun').replace(/^NAME=/, '')
  assert.equal(outcomes, 'pass|blocked|fail:code|fail:case|fail:env')
  const gates = section('Gates')
  has(gates, `\`pernix qa run <id> <file> --head <sha> --case <TC<n>=${outcomes}>\``,
    '`pernix qa waive <id> --run <n> --case <TC<n>> --follow-up <item id> --reason <text>`')
  assert.doesNotMatch(gates, /<case>|<NAME/)
})

test('every command is a CLI form', () => {
  const cmds = commands(SKILL)
  assert.ok(cmds.length > 30)
  for (const cmd of cmds) {
    const words = cmd.split(/\s+/).filter(Boolean)
    if (words.length === 0 || words[0] === '--help' || words[0] === '--version') continue
    assert.ok(formOf(words), `not a CLI form: pernix ${cmd}`)
  }
})

test('every flag is a declared long flag', () => {
  const flags = declaredFlags()
  assert.ok(flags.has('json') && flags.has('drain') && flags.has('description-file'))
  const used = commands(SKILL).flatMap((c) => [...c.matchAll(/(?:^|\s)--([a-z][a-z-]*)/g)].map((m) => m[1]))
  assert.ok(used.length > 20)
  for (const flag of used) assert.ok(flags.has(flag), `undeclared flag --${flag}`)
})

test('no monitor or re-arm words', (t) => {
  const hookFiles = ['pernix/hooks', 'pernix/agy/hooks', 'pernix/agy/hooks.json', 'pernix/opencode/plugin.ts'].flatMap(walk)
  for (const rel of hookFiles) assert.doesNotMatch(read(rel), FORBIDDEN, rel)
  for (const rel of SKILLS) {
    const hits = read(rel).split('\n').filter((l) => FORBIDDEN.test(l))
    assert.deepEqual(hits, ['- Never start a Monitor or a background watch.'], rel)
    assert.ok(section('Never').includes(hits[0]))
  }
  // R4.4: pernix-review exemptions are listed, not failed.
  for (const rel of ['pernix/skills/pernix-review', 'pernix/opencode/skills/pernix-review', 'pernix/agy/skills/pernix-review'].flatMap(walk)) {
    for (const l of read(rel).split('\n').filter((x) => FORBIDDEN.test(x))) t.diagnostic(`exemption ${rel}: ${l}`)
  }
})

test('every pernix watch uses --drain or --help', () => {
  const hits = [...SKILL.matchAll(/pernix watch[^`\n]*/g)].map((m) => m[0])
  assert.ok(hits.length >= 4)
  for (const h of hits) assert.match(h, /--drain|--help/, h)
})

test('no monitor tool and no watch hook', () => {
  assert.doesNotMatch(read('src/pernix/plugin.src.json'), /monitor/i)
  const yaml = read('src/pernix/hooks/hooks.src.yaml')
  assert.doesNotMatch(yaml, /watch/i)
  for (const rel of walk('src/pernix/hooks/bin')) assert.doesNotMatch(read(rel), /\bwatch\b|monitor/i, rel)
})

test('version bumped to 0.0.3', () => {
  const version = read('src/pernix/VERSION').trim()
  assert.ok(version.split('.').map(Number).reduce((c, n, i) => c || n - [0, 0, 3][i], 0) >= 0, `VERSION ${version} below 0.0.3`)
  const manifests = ['pernix/.claude-plugin/plugin.json', 'pernix/agy/plugin.json'].map((rel) => [rel, JSON.parse(read(rel))])
  assert.ok(manifests.some(([, j]) => 'version' in j))
  for (const [rel, j] of manifests) if ('version' in j) assert.equal(j.version, version, rel)
})

// R9-1: the reviewer reads the rulings first; a finding against one is invalid.
test('code review honours rulings', () => {
  for (const s of SKILLS) has(read(s), "Before you review, read the item's rulings (each `ruling` in `history` of `pernix item show <id> --json`) and the active project rulings. A finding that contradicts a ruling is invalid: leave it out of the report and of `--findings`.")
})
