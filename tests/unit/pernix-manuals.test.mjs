// pernix-foreman agent and pernix-coordinator skill (manuals-on-board R1-R16): reads the emitted tree, src/pernix, MT files and CLI sources as text only.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { parseFrontmatter, unquote } from '../../scripts/lib/yaml.mjs'
import { FORM_WORDS, checkArgs, codeTexts, declaredFlags, exitFamily, formArgs, formFlags, formOf, pernixCommands } from '../helpers/cli-forms.mjs'
import { isolatedEnv, scratchDir } from '../helpers/isolated-env.mjs'

const REPO = fileURLToPath(new URL('../../', import.meta.url))
const read = (rel) => readFileSync(join(REPO, rel), 'utf8')
const raw = (rel) => readFileSync(join(REPO, rel))

const AGENTS = ['pernix/agents/pernix-foreman.md', 'pernix/opencode/agents/pernix-foreman.md', 'pernix/agy/agents/pernix-foreman.md']
const TREES = ['pernix/skills/pernix-coordinator', 'pernix/opencode/skills/pernix-coordinator', 'pernix/agy/skills/pernix-coordinator']
const F = read(AGENTS[0])
const C = read(`${TREES[0]}/SKILL.md`)
const R = read(`${TREES[0]}/resume.md`)
// The foreman's Resume section, moved to the pernix skill dir (it_5e6c8e4d04 review round 1).
const FR_FILES = ['pernix/skills/pernix/foreman-resume.md', 'pernix/opencode/skills/pernix/foreman-resume.md', 'pernix/agy/skills/pernix/foreman-resume.md']
const FR = read(FR_FILES[0])
// Step 7's rarer cases, moved to closeout.md (it_5e6c8e4d04 review round 1).
const CL = read(`${TREES[0]}/closeout.md`)
const MANUALS = { F, C, R, FR, CL }
const MANUAL_FILES = [...AGENTS, ...TREES.flatMap((t) => readdirSync(join(REPO, t)).filter((f) => f !== 'templates').map((f) => `${t}/${f}`))]
const MT = ['docs/test-cases/product/MT-MAN-1-claude.md', 'docs/test-cases/product/MT-MAN-2-opencode.md', 'docs/test-cases/product/MT-MAN-3-agy.md']
const HELP = read('crates/pernix-cli/src/watch.rs').match(/pub const HELP: &str = "\\\n([\s\S]*?)\n";/)[1]

const NEVER_LINE = '- Never start a Monitor or a background watch, and never stream the watch: only `pernix watch --drain` and `pernix watch --help` run; a stream blocks the turn and needs re-arming.'
// DD7, Q7 ruled by the human (thread th_eca0a652d6).
const MERGE_LINE = '- Merge permission: approve a pull request only after the independent Code Review and your own requirement check, always. The daemon merges only with `autoMerge` true or `pr.permission` set in `pernix item show <id> --json`, else after the human\'s grant.'
// spec-workflow-orca 1.5.0 orca-spec-foreman.src.md, verbatim.
const PRODUCT_CHANGE = [
  '- Product change: a new user-visible command, flag, page or output not in the approved requirements. Dropping or weakening an approved requirement or goal. Changing a standing human ruling. A new external dependency or service. Scope beyond the human\'s goal.',
  '- Not a product change: doc gate verdicts, PR verdicts, choices among designs that all meet the approved requirements, test strategy, worker or agent choice, task ordering, rework.',
].join('\n')
// DD14.
const ORCA_ALLOW = ['status', 'open', 'skills get', 'orchestration run-create', 'orchestration run-use', 'orchestration run-current', 'orchestration run-list',
  'orchestration check', 'orchestration inbox', 'orchestration ask', 'orchestration reply', 'orchestration send', 'orchestration task-create', 'orchestration task-list',
  'orchestration worker-start', 'orchestration worker-list', 'orchestration worker-show', 'orchestration worker-stop', 'orchestration dispatch', 'terminal send', 'terminal list', 'repo add']
// `pr merge` is named only in Never lines ('agents never run gh pr merge').
const GH_ALLOW = ['pr view', 'pr diff', 'pr checks', 'pr merge', 'pr create']
// R2.1.
const R21 = /monitor|re-arm|rearm|arm a watch|arm the watch|run_in_background|persistent: true|inbox-watch|orca-inbox-tail|checkpoint|check --wait|bypasssandbox|waitmsbeforeasync/i
// R5.1, plus the *.sh names of 1.5.0 skills/orca-spec-workflow/scripts/dag/ (04f90f9).
const DAG_SH = ['agent-matrix.sh', 'dag-event.sh', 'dash-call.sh', 'dispose-worker.sh', 'inbox-watch.sh', 'journal-append.sh', 'materialize-dag.sh', 'render-task-spec.sh', 'thread-gates.sh', 'validate-dag.sh']
const R51 = ['plan.md', 'registry.md', 'log.md', 'held/', 'journal.md', 'journal-append', 'dash-call.sh', 'dash.mjs', 'ORCA_SPEC_SCRIPTS', 'ORCA_SPEC_MAX_WORKERS', '.orca-spec-foreman', '.claude/orca-spec/runs', 'dag-map.json', ...DAG_SH]
// R14.4, main 6c96d64.
const M1_SHA = {
  'src/pernix/skills/pernix/SKILL.src.md': '150a20f20c54cf28e58344f34d4821feb856fa7d1bf0886116ab581480324266',
  'src/pernix/skills/pernix-review/briefs.md': '7b4b0bc4c54d7ab757119133b378775dd8e2dabe04a28c433e2632dfb53e812d',
  'src/pernix/skills/pernix-review/formats.md': '082af117b4241af04702af38c61220762745874922e902d895779857f3ced1c8',
  'src/pernix/skills/pernix-review/SKILL.agy.src.md': '38595c9b55fb63ff316b95ebae095bb2ab98fd9d3355f9360a99b417e5a344fd',
  'src/pernix/skills/pernix-review/SKILL.opencode.src.md': 'f3c8da0140f0d335b215bd207ee5865a34f3778f95b3467db1bd95a89e8a780f',
  'src/pernix/skills/pernix-review/SKILL.src.md': 'ec1efbb83c4b12880e5ac77f6cb70b3cabe2a5713591c6109211170ec2926d84',
  'src/pernix/hooks/hooks.src.yaml': 'b8dc3b4d7c79e8af97e5773c60e06dca2e20903c38d8606e0c67add854d6baed',
  'src/pernix/hooks/bin/bootstrap.sh': 'abfdfffef552a84bbdd6caaafe5923d24a60a5f9c28b26746eaa1b60569c83df',
  'src/pernix/hooks/bin/no-hand-edits.sh': 'b860a7e4ef012b2ea36ba1565a29f19612bb49c91839698b1bd377468f8374d2',
  'src/pernix/hooks/bin/pernix-bin.sh': 'afaeb080095d7c76556dc385349c7f4526b67d7b42378d576b544de2035afa70',
  'src/pernix/bin/manifest.txt': 'e4c65eeb962d9495d05e129aa4ed16ac213af6817dbe4bc6ad699693c4ceff19',
  'src/pernix/bin/pernix-bootstrap': '02f0af969fef0c85a5598f73083369374c1b5e3238e3f63e5b4abef8da66e7f4',
  'src/pernix/bin/pernix-bootstrap.ps1': '61abc67e86c0c3bd5824de10ff7e859b46c5b4c501300ba37657b5217840c2c7',
}
const IDLE = 'Between wakes, end the turn with nothing running: no sleep, no loop, no polling.'
const HARNESS = 'Claude wakes on the mail. OpenCode and agy take the wake at turn end. Codex gets no doorbell: its sandbox blocks orca. There is no workaround.'
const AGY = 'agy may ask before it runs orca: approve it.'
const RETRY = 'retry each failed post with the same `--key`'

const body = (md) => md.replace(/^---\n[\s\S]*?\n---\n/, '')
const fm = (md, key) => { const e = parseFrontmatter(md).entries.find((x) => x.key === key); return e && unquote(e.raw) }
function section(text, name, level = '##') {
  const m = text.match(new RegExp(`^${level} ${name}\\n([\\s\\S]*?)(?=^#{2,${level.length}} |(?![\\s\\S]))`, 'm'))
  assert.ok(m, `section ${level} ${name}`)
  return m[1]
}
const has = (text, ...needles) => { for (const n of needles) assert.ok(text.includes(n), `missing ${JSON.stringify(n)}`) }
function inOrder(text, ...needles) {
  let at = -1
  for (const n of needles) {
    const i = text.indexOf(n, at + 1)
    assert.ok(i > at, `${JSON.stringify(n)} missing or out of order`)
    at = i
  }
}
// Codes of each "exit <n>[, <n>][ or <n>]" phrase on a line.
const exitCodes = (line) => [...line.matchAll(/\b[Ee]xits? (\d+(?:(?:, | or | and )(?:exit )?\d+)*)/g)].flatMap((m) => m[1].match(/\d+/g).map(Number))
// Subcommand words of each `<bin> <words>` in code text.
function binCommands(md, bin) {
  const out = []
  for (const text of codeTexts(md)) {
    for (const m of text.matchAll(new RegExp(`(?:^|[\\s(])${bin} ((?:[a-z][a-z-]*(?: |$))+)`, 'g'))) out.push(m[1].trim())
  }
  return out
}
const tree = (t) => readdirSync(join(REPO, t)).sort()

// ---- R1

test('manuals emitted for claude, opencode and agy', () => {
  for (const rel of AGENTS) assert.equal(body(read(rel)), body(F), rel)
  for (const rel of FR_FILES) assert.equal(read(rel), FR, rel)
  has(section(F, 'Resume'), 'read `foreman-resume.md` in the pernix skill directory (the base directory of the loaded `pernix` skill) before anything else.')
  for (const t of TREES) {
    assert.deepEqual(tree(t), ['SKILL.md', 'closeout.md', 'pause.md', 'resume.md', 'templates'], t)
    assert.equal(body(read(`${t}/SKILL.md`)), body(C), t)
    assert.equal(read(`${t}/resume.md`), R, t)
    assert.equal(read(`${t}/closeout.md`), CL, t)
  }
  assert.deepEqual(readdirSync(join(REPO, 'src/pernix/agents')).filter((f) => f.startsWith('pernix-foreman')), ['pernix-foreman.src.md'])
  assert.deepEqual(readdirSync(join(REPO, 'src/pernix/skills/pernix-coordinator')).sort(), ['SKILL.src.md', 'closeout.md', 'pause.md', 'resume.md', 'templates'])
})

// F1 of spike it_577f0dd62a: the five built-in roles, under the names crates/pernix-cli/src/role.rs launches.
test('role definitions emitted for every agent', () => {
  for (const role of ['coordinator', 'product', 'architect', 'teamlead', 'qa']) {
    const name = `pernix-${role}`
    assert.ok(existsSync(join(REPO, `src/pernix/agents/${name}.src.md`)), name)
    for (const rel of [`pernix/agents/${name}.md`, `pernix/opencode/agents/${name}.md`, `pernix/agy/agents/${name}.md`]) {
      const fm = parseFrontmatter(read(rel), rel).entries
      const get = (k) => fm.find((e) => e.key === k)?.raw
      if (!rel.includes('/opencode/')) assert.equal(get('name'), name, rel)
      else assert.equal(get('mode'), 'all', rel)
      has(unquote(get('description')), 'Start directly as a primary agent', 'never delegate to it')
    }
  }
  // The coordinator's Role section is its agent body, not a copy.
  assert.ok(!read('src/pernix/skills/pernix-coordinator/SKILL.src.md').includes('You are the coordinator (C)'))
  has(section(C, 'Role'), body(read('pernix/agents/pernix-coordinator.md')).trim())
})

test('build check clean', (t) => {
  const scratch = scratchDir(t, 'pernix-manuals-')
  const r = spawnSync(process.execPath, [join(REPO, 'scripts/build.mjs'), '--check'], { cwd: REPO, env: isolatedEnv(scratch), encoding: 'utf8', timeout: 60_000 })
  assert.equal(r.status, 0, r.stderr + r.stdout)
})

test('foreman description', () => {
  for (const rel of AGENTS) {
    const desc = fm(read(rel), 'description')
    has(desc, "Pernix foreman: the human's single contact across Pernix items.", 'Start directly as a primary agent in Claude Code, OpenCode or Antigravity', 'never delegate to it')
  }
})

test('coordinator description names triggers and fits 1024', () => {
  for (const t of TREES) {
    const md = read(`${t}/SKILL.md`)
    const desc = fm(md, 'description')
    assert.ok(desc.length >= 1 && desc.length <= 1024, `${t} length ${desc.length}`)
    has(desc, 'coordinator (assignee) of a Pernix Spec or Task item', 'starts "You are the coordinator (assignee) of Pernix"', 'requirements, design, tasks and implementation', 'a Task through its worker, review and QA')
    assert.equal(fm(md, 'name'), 'pernix-coordinator')
  }
})

test('coordinator is model-invocable', () => {
  for (const text of [read('src/pernix/skills/pernix-coordinator/SKILL.src.md'), ...TREES.map((t) => read(`${t}/SKILL.md`))]) {
    assert.doesNotMatch(text, /disable-model-invocation:\s*true/)
    assert.doesNotMatch(text, /^allowed-tools:/m)
  }
})

// Foreman only: 28 400 B, the largest emit (agy, 28 399 B) plus 1 B, for the note and role-agent lines of it_0c94d99892 (coordinator O1); before, 28 195 B: the largest emit (agy, 27 895 B) plus 300 B, for the notes and abandoned-dispose rules (it_3402bde059, foreman ruling msg_bc6a5e00f791); before, 27 000 B (foreman ruling 2026-12-15, D4 reboot procedure of it_d9424794d6); before, 26 000 B, the measured largest emit rounded up (foreman size ruling O4, manuals-project-store task 3; review fixes, foreman msg_e1c5aa8369ef; review nits, msg_58cd3011ca57; P119 Task and Spike, foreman msg_b24316cde4f2).
// pernix-coordinator SKILL.md: 26 100 B for the wait and upgrade lines of it_739c2ce8d2 (coordinator ruling msg_132703631d0d). 24 400 B for the R9-1 review-round rules (coordinator ruling msg_9ca9a99f6786); 25 000 B for the one-author-per-doc rules (it_d11dd5437d, coordinator ruling msg_19d90b646a39). 25 500 B: largest emit (claude, 25 469 B) under a cap just above the real size, for the expert rules (foreman ruling msg_bbde525433a2, 2026-12-25: shorten first, then a cap just above the real size). Before: 25 100 B.
// Foreman cap 32500 B: largest emit (agy, 32 481 B) under a cap just above the real size, for the expert steps (foreman ruling msg_bbde525433a2, 2026-12-25). Before: 31482 B: largest emit (agy, 31 481 B) plus 1 B, for the Messages section of it_41b769506c, after cutting repeated words (foreman ruling 2026-12-20). Before: 29480 B, largest emit (agy, 29 479 B) rounded up, for it_f18cf41106 (priority, size and category text, after four cut lines; foreman msg_d300e247aa3a). Before: 29400 B, the largest emit (agy, 29 399 B) rounded up, for it_ed724e9415 and it_0c94d99892 after the merge of main (foreman ruling 2026-12-18).
test('each manual file at most 24000 bytes', () => {
  for (const rel of MANUAL_FILES) assert.ok(raw(rel).length <= (AGENTS.includes(rel) ? 32500 : rel.endsWith('pernix-coordinator/SKILL.md') ? 26100 : 24000), `${rel} ${raw(rel).length} B`)
})

test('reference files named from the skill body', () => {
  for (const t of TREES) for (const f of tree(t).filter((x) => x !== 'SKILL.md')) assert.ok(body(read(`${t}/SKILL.md`)).includes(f), `${t}/${f} not named`)
})

const VERSION = read('src/pernix/VERSION').trim()
const MANIFESTS = ['pernix/.claude-plugin/plugin.json', 'pernix/agy/plugin.json'].map((rel) => [rel, JSON.parse(read(rel))])
function versionIs(v) {
  assert.ok(MANIFESTS.some(([, j]) => 'version' in j))
  for (const [rel, j] of MANIFESTS) if ('version' in j) assert.equal(j.version, v, rel)
}

test('version bumped to 0.0.4', () => {
  assert.ok(VERSION.split('.').map(Number).reduce((c, n, i) => c || n - [0, 0, 4][i], 0) >= 0, `VERSION ${VERSION} below 0.0.4`)
  versionIs(VERSION)
})

test('version bumped to 0.0.5', () => {
  assert.ok(VERSION.split('.').map(Number).reduce((c, n, i) => c || n - [0, 0, 5][i], 0) >= 0, `VERSION ${VERSION} below 0.0.5`)
  versionIs(VERSION)
})

// R10.5: F, C, R and S emitted files.
const FCRS = () => [...MANUAL_FILES, 'pernix/skills/pernix/SKILL.md', 'pernix/opencode/skills/pernix/SKILL.md', 'pernix/agy/skills/pernix/SKILL.md']

test('no default words', () => {
  for (const rel of FCRS()) {
    const text = read(rel)
    for (const w of ['pernix settings', 'autoMergeDefault', 'autoApproveDefault', 'Use default']) assert.ok(!text.includes(w), `${rel}: ${w}`)
    assert.doesNotMatch(text, /\bdefault\b/i, rel)
  }
})

test('no auto flag on a create line', () => {
  for (const rel of FCRS()) {
    for (const cmd of pernixCommands(read(rel))) {
      const form = formOf(cmd.split(/\s+/).filter(Boolean))
      if (form?.join(' ') === 'item create') assert.doesNotMatch(cmd, /--auto-approve|--auto-merge/, `${rel}: pernix ${cmd}`)
    }
  }
})

test('no protocol number', () => {
  for (const rel of FCRS()) assert.doesNotMatch(read(rel), /protocol\s*\d|PROTOCOL\s*=?\s*\d/i, rel)
})

// ---- R2

test('no monitor, watcher, timer or polling words', () => {
  // R13.5: the coordinator tree includes resume.md.
  for (const group of [AGENTS.map((a) => [a]), TREES.map((t) => [`${t}/SKILL.md`, `${t}/resume.md`])].flat()) {
    const hits = group.flatMap((rel) => read(rel).split('\n').filter((l) => R21.test(l)))
    assert.deepEqual(hits, [NEVER_LINE], group.join(', '))
    assert.ok(section(read(group[0]), 'Never').includes(NEVER_LINE), group[0])
  }
})

test('every pernix watch uses --drain or --help', () => {
  for (const rel of MANUAL_FILES) {
    const hits = [...read(rel).matchAll(/pernix watch[^`\n]*/g)].map((m) => m[0])
    for (const h of hits) assert.match(h, /--drain|--help/, `${rel}: ${h}`)
  }
  assert.ok([...F.matchAll(/pernix watch/g)].length >= 4)
})

test('idle between wakes stated', () => {
  for (const md of [F, C]) has(section(md, 'Wakes'), IDLE)
})

test('never section forbids the stream', () => {
  has(NEVER_LINE, 'stream', 'blocks the turn', 're-arming')
  for (const md of [F, C]) has(section(md, 'Never'), NEVER_LINE)
})

// ---- R3

test('wake section has three entries', () => {
  for (const md of [F, C]) assert.deepEqual([...section(md, 'Wakes').matchAll(/^### (.+)$/gm)].map((m) => m[1]), ['Mail wake', 'Doorbell wake', 'Human-started turn'])
})

test('mail wake steps in order', () => {
  for (const md of [F, C]) {
    const mail = section(md, 'Mail wake', '###')
    // F writes "End the turn.", C "Then end the turn.".
    inOrder(mail.toLowerCase(), '`orca orchestration check --full --json`', 'handle every message', 'run it again until it returns none', '`pernix worker sweep --run <run>`', RETRY, 'end the turn')
    assert.match(mail, /`check` fails -> .*Resume.*Restart/i)
  }
})

test('doorbell wake steps and text equal watch HELP', () => {
  const help = HELP.split('\n').map((l) => l.trim()).filter((l) => /^(subject|body):/.test(l))
  assert.equal(help.length, 2)
  for (const md of [F, C]) {
    const bell = section(md, 'Doorbell wake', '###')
    assert.deepEqual(bell.match(/^```text\n([\s\S]*?)\n```$/m)[1].split('\n'), help)
    inOrder(bell.replace(/^```text\n[\s\S]*?\n```$/m, ''), '`pernix watch --drain`', '`<kind>`', '`<item> <key>/<group>` repeats', '`pernix: caught up`', RETRY)
  }
})

test('every acted-on kind has a rule', () => {
  const kinds = read('crates/pernix-model/src/wire.rs').match(/pub enum EventKind \{([^}]*)\}/)[1].split('\n').map((l) => l.trim())
    .filter((l) => /^[A-Z]\w*,$/.test(l)).map((l) => l.slice(0, -1).replace(/([a-z])([A-Z])/g, '$1-$2').toLowerCase())
  const want = {
    F: ['created', 'status', 'assign', 'doc', 'changes-requested', 'thread-open', 'thread-post', 'thread-state', 'review', 'qa', 'pr', 'dag', 'attention'],
    C: ['doc', 'changes-requested', 'thread-open', 'thread-post', 'thread-state', 'dag', 'override', 'attention'],
  }
  for (const [k, list] of Object.entries(want)) {
    const watch = section(MANUALS[k], 'Watch lines')
    const bullets = [...watch.matchAll(/^- `([a-z-]+)`/gm)].map((m) => m[1])
    // Foreman messages are watch lines of their own, not item events.
    const extra = k === 'F' ? ['message', 'message-answer', 'pause'] : ['pause']
    for (const kind of [...list, ...extra]) assert.ok(bullets.includes(kind), `${k} no rule for ${kind}`)
    for (const kind of bullets) assert.ok(kinds.includes(kind) || extra.includes(kind), `${k} ${kind} not an EventKind`)
    assert.equal(watch.trim().split('\n').at(-1), '- Other kinds: read, no action.')
  }
})

test('human-started turn answered in the terminal', () => {
  for (const md of [F, C]) has(section(md, 'Human-started turn', '###'), 'Answer it in the terminal in plain full sentences.', 'Later news goes to an item thread.')
})

test('coordinator checks a new terminal and replaces one without a tab', () => {
  has(section(C, 'Hard rules'), 'Right after each `worker-start` and `pernix role start`, and on `tab-not-open`: `## Terminal check` in `resume.md`.')
  const check = section(R, 'Terminal check')
  has(check, '`orca terminal list --json`', '`orphaned: true`', '`pty:`', 'replace it now', '`orca orchestration worker-stop --dispatch <dispatch> --json`', 'Never make Orca open the tab yourself', 'Never record for the worker.')
  const [rule, exception] = check.split(/^   - (?=Every worker except|Reviewer or QA runner)/m).slice(1).map((t) => t.split(/^4\. /m)[0])
  // A new task id would leave the tasks that depend on the old one waiting forever.
  has(check, '- Doc author: a new author (`## Spec phases` in `SKILL.md`).')
  has(rule, 'Every worker except a doc author, reviewer or QA runner', 'worker-failure rule of `## Implementation`', '`orca orchestration worker-start --task <t> --retry-of <dispatch> <placement> <agent flags> --json`', 'Never `task-create`')
  has(section(C, 'Implementation'), 'Worker failure:', '`orca orchestration worker-start --task <t> --retry-of <d>`')
  // The retry reuses the first worktree, so only the first dispatch can remove it.
  has(rule, '`--worktree new-child --name <name>` -> `--worktree path:<path>`', '`pernix worker rm-worktree` names the first dispatch', 'Left by the first worker')
  assert.doesNotMatch(check.split('then:')[0], /task-create/)
  // On a detached HEAD rm-worktree sees no branch and leaves it behind.
  has(exception, '`orca orchestration task-create --spec "<brief>" --json`', '`orca orchestration worker-start --task <t> <agent flags> --worktree new-child --name <name> --json`', '`git reset --keep <head sha>`', 'never detach', '`pernix worker rm-worktree <dispatch>`')
  assert.doesNotMatch(check, /--detach/)
})

test('turn-end wake and codex stated', () => {
  for (const md of [F, C]) has(section(md, 'Wakes'), HARNESS, AGY)
})

test('board subscription stated', () => {
  has(section(F, 'First action'), '`pernix watch --board --drain`', '`--project <key>`', '`--repo <key>`')
  has(section(C, 'Wakes'), 'You are auto-watched on your item as its assignee. Add nothing.')
  assert.doesNotMatch(C + R, /--board/)
})

// ---- R4

const R21_WORDS = ['monitor', 're-arm', 'rearm', 'arm a watch', 'arm the watch', 'run_in_background', 'persistent: true', 'inbox-watch', 'orca-inbox-tail', 'checkpoint', 'check --wait', 'bypasssandbox', 'waitmsbeforeasync']
// Case-sensitive absent words: design-mandated text holds them in other case ("Hold with", "Dispatched =", "`dispatched` worker").
const CASED = new Set(['HOLD', 'DISPATCHED'])
// file: F foreman, C coordinator SKILL.md, R coordinator resume.md; absent strings are checked over the role's whole file(s).
const DUTIES = [
  { id: 'D1', files: ['F', 'C'], absent: ['inbox-watch', 'orca-inbox-tail'] },
  { id: 'D2', files: ['F', 'C'], absent: ['re-arm', 'armed'] },
  { id: 'D3', files: ['F', 'C'], section: 'Watch lines', present: ['`thread-open`', '`thread-post`', '`thread-state`'], absent: ['thread list --all'] },
  { id: 'D4', files: ['F'], absent: ['task-list --brief'] },
  { id: 'D5', files: ['F', 'C'], section: 'Wakes', present: ['pernix worker sweep --run <run>'], absent: ['checkpoint'] },
  { id: 'D6', files: ['F'], section: 'Starting items', present: ['pernix item list --json', 'pernix item start <id>', 'start sweep'], absent: ['plan start sweep'] },
  { id: 'D6', files: ['F'], section: 'Watch lines', present: ['start sweep'] },
  { id: 'D6', files: ['FR'], section: 'Resume', present: ['start sweep'] },
  { id: 'D7', files: ['F', 'C'], section: 'Wakes', present: [RETRY], absent: ['held/'] },
  { id: 'D8', files: ['FR'], section: 'Resume', present: ['orca status --json'], absent: ['orca unreachable'] },
  { id: 'D8', files: ['R'], section: 'Restart', present: ['orca status --json'], absent: ['orca unreachable'] },
  { id: 'D9', files: ['F', 'C'], section: 'Reaching the human', present: ['pernix daemon start'], absent: ['dash unavailable', 'dash ok'] },
  { id: 'D10', files: ['C'], section: 'Foreman', present: ['orca orchestration ask', 'FOREMAN: answer <msg_id>', 'orca orchestration reply --id <msg> --body "ack" --json'], absent: ['pending-asks', 'ask --resume'] },
  { id: 'D10', files: ['F'], section: 'C traffic', present: ['orca orchestration reply --id <msg_id>', '--subject "FOREMAN: answer <msg_id> re: <question subject>"'], absent: ['ask --resume'] },
  { id: 'D10', files: ['R'], section: 'Compaction', present: ['orca orchestration check --terminal <my handle> --full --json', 'orca orchestration inbox --terminal run:<run> --limit 50 --full', 'FOREMAN: answer <msg_id>'], absent: ['pending-asks'] },
  { id: 'D11', files: ['FR'], section: 'Resume', present: ['pernix watch --drain', 'pernix item list --json'], absent: ['unseen'] },
  { id: 'D11', files: ['R'], section: 'Compaction', present: ['pernix watch --drain', 'pernix item show <id> --json'], absent: ['unseen'] },
  { id: 'D12', files: ['F'], section: 'Board state', present: ['assignment record', 'pernix item show <id> --json'], absent: ['registry'] },
  { id: 'D13', files: ['F'], section: 'Board state', present: ['--status draft', '--status planned', 'pernix item dep add <id> <target> --until', 'pernix item start <id> --human', 'pernix item ruling <id> --quote'], absent: ['NEEDS-GO', 'HOLD', 'DISPATCHED', 'Candidates'] },
  { id: 'D14', files: ['F'], section: 'Board state', present: ['item history'], absent: ['log.md'] },
  { id: 'D15', files: ['F'], section: 'Reaching the human', present: ['pernix thread resolve'], absent: ['foreman: done'] },
  { id: 'D16', files: ['F'], section: 'C traffic', present: ['pernix worker dispose <dispatch>'], absent: ['dispose-worker.sh'] },
  { id: 'D16', files: ['C'], section: 'Hard rules', present: ['pernix worker dispose <dispatch>'], absent: ['dispose-worker.sh'] },
  { id: 'D17', files: ['F'], section: 'Gates', present: ['pernix doc approve <id> <doc> --via auto-approve'], absent: ['gate-create', 'gate-resolve', 'thread-gates.sh'] },
  { id: 'D17', files: ['C'], section: 'Spec phases', present: ['pernix doc submit <id> <doc>'], absent: ['gate-create', 'gate-resolve', 'thread-gates.sh'] },
  { id: 'D18', files: ['C'], section: 'Start', present: ['pernix item show <id> --json', 'assignment record'], absent: ['journal'] },
  { id: 'P4', files: ['C'], section: 'Spec phases', present: ['--templates <skill dir>/templates', '`<skill dir>` is defined in `## Resume`.'] },
  { id: 'D19', files: ['C'], section: 'Spec phases', present: ['pernix spec render --phase', 'pernix spec validate', 'pernix spec materialize <id>'], absent: ['render-task-spec.sh', 'validate-dag.sh', 'materialize-dag.sh'] },
  { id: 'DD16', files: ['R'], section: 'Restart', present: ['orca orchestration run-list --json', 'first match in list order', 'orca orchestration send --type status'], absent: ['newest if several'] },
  { id: 'DD16', files: ['F'], section: 'First action', present: ['orca orchestration run-list --json', 'first match in list order'], absent: ['newest if several'] },
  { id: 'D19', files: ['C'], section: 'Implementation', present: ['pernix spec event <id> impl-done', 'pernix spec event <id> verify-done', 'pernix spec status <id>'], absent: ['dag-event.sh', 'dag-map.json'] },
]

test('duty map placement', () => {
  const whole = { F: [AGENTS[0]], FR: [FR_FILES[0]], C: [`${TREES[0]}/SKILL.md`, `${TREES[0]}/resume.md`], R: [`${TREES[0]}/SKILL.md`, `${TREES[0]}/resume.md`] }
  for (const row of DUTIES) {
    for (const file of row.files) {
      const where = `${row.id} ${file} ${row.section ?? '-'}`
      if (row.section) {
        const sec = section(MANUALS[file], row.section)
        for (const p of row.present) assert.ok(sec.includes(p), `${where}: missing ${JSON.stringify(p)}`)
      }
      // NEVER_LINE is the one allowed R2.1 hit (D2 "re-arm outside NEVER_LINE").
      const text = whole[file].map(read).join('\n').replaceAll(NEVER_LINE, '')
      for (const a of [...(row.absent ?? []), ...R21_WORDS, ...R51]) {
        const hit = CASED.has(a) ? text.includes(a) : text.toLowerCase().includes(a.toLowerCase())
        assert.ok(!hit, `${where}: holds ${JSON.stringify(a)}`)
      }
    }
  }
})

// ---- R5

test('no plan, registry, log, held or old script names', () => {
  for (const rel of MANUAL_FILES) {
    const text = read(rel).toLowerCase()
    for (const w of R51) assert.ok(!text.includes(w.toLowerCase()), `${rel}: ${w}`)
  }
})

test('plan concepts mapped to board forms', () => {
  has(section(F, 'Board state'), '- Create: `pernix item create --type <type> --size <size> --category <category>', '`--status draft` (proposal)', '`--status planned --quote "<verbatim>"`', 'Hold until another item is done or merged: in the same turn `pernix item dep add <id> <target> --until <kind>`, also for a started item.',
    'Dispatched = started item', 'Candidate = Draft item', 'Human-owned = `pernix item move <id> --to planned --quote "<verbatim>"`', '`pernix item ruling <id> --quote "<verbatim>"`', 'Thread field = item thread')
})

test('registry rows are assignment records', () => {
  has(section(F, 'Board state'), 'assignment record `pernix item start` writes', '`pernix item show <id> --json`', 'Never copy dispatch ids, handles or timestamps')
})

test('item history replaces log lines', () => {
  has(section(F, 'Board state'), 'The item history replaces log lines for items.')
})

test('foreman state file is foreman.md only', () => {
  const fmPaths = [...F.matchAll(/\.pernix-foreman\/[^\s`"'),]*/g)].map((m) => m[0])
  assert.ok(fmPaths.length >= 3)
  for (const p of fmPaths) assert.equal(p, '.pernix-foreman/foreman.md')
  const own = new Set(['SKILL.md', 'closeout.md', 'pause.md', 'resume.md'])
  const spec = /^(?:<dir>\/|templates\/)?(?:requirements|design|test-cases|tasks)\.md$/
  for (const [k, md] of Object.entries(MANUALS)) {
    for (const [q] of md.matchAll(/(?:<skill dir>\/)?[\w./<>-]*\.md\b/g)) {
      const p = q.replace(/^<skill dir>\//, '')
      const ok = p === '.pernix-foreman/foreman.md' && (k === 'F' || k === 'FR') || p === 'foreman-resume.md' && k === 'F' || p.startsWith('docs/') || p === '.claude/orca-spec/standards.md' || own.has(p) && k !== 'F' || spec.test(p) && k !== 'F'
      assert.ok(ok, `${k}: ${p}`)
    }
  }
  assert.doesNotMatch(C + R, /\.pernix-foreman/)
})

test('routing table', () => {
  const rows = section(F, 'Routing a request').split('\n').filter((l) => /^\| /.test(l)).slice(2)
  assert.equal(rows.length, 6)
  const vehicles = ['Breakdown first', 'Spec item, started with `pernix item start <id>`', 'Task item, started with `pernix item start <id>`', 'Spike item, started with `pernix item start <id>`', 'Draft item, start nothing', 'Answer from the board']
  vehicles.forEach((v, i) => has(rows[i], v))
  has(rows[3], 'Research, report only')
  has(rows[5], '`pernix item list --json`', '`pernix item show <id> --json`', '`pernix spec status <id>`')
})

test('spec sizing and breakdown', () => {
  has(section(F, 'Spec sizing and breakdown'), '`isBlockedBy`', '`pernix item dep add', 'disjoint files', 'Shared files', 'count as overlap', 'one thread on the parent proposal item listing the breakdown')
})

// ---- R6

test('human reached only on item threads', () => {
  for (const md of [F, C]) {
    has(section(md, 'Reaching the human'), 'No human reads the terminal, orchestration messages, asks or notifications.', 'The only way to reach the human is an item thread', '`pernix thread open`', '`pernix thread reply`', 'Never use a built-in question tool')
    has(section(md, 'Never'), '- Never use a built-in question tool (AskUserQuestion, OpenCode `question`).')
  }
})

test('one topic per thread', () => {
  has(section(F, 'Reaching the human'), 'One topic per thread', "read the item's threads (`pernix item show <id> --json`)", 'reply in an open thread on the same topic', 'a Draft Task', '`pernix item start <id> --human`', '`orca repo add`')
})

test('background opener and needs-reply rule', () => {
  for (const md of [F, C]) has(section(md, 'Reaching the human'), 'Every opener starts `Background:`: 3-5 plain sentences for a reader with no context, no tokens, no data-dir paths.', 'Every post is plain full sentences.', '`--needs-reply` asks the human something, `--no-reply` asks nothing.')
})

test('outcomes not progress', () => {
  has(section(F, 'Reaching the human'), "reply in the item's open topic thread", '`pernix thread open` (`--no-reply`) and `pernix thread resolve` in one turn', 'Never post progress: item history records it.')
})

test('coordinator opens threads only on directive', () => {
  has(section(C, 'Reaching the human'), "only on the foreman's `thread:` directive, and only on your own item", 'Never relay thread content to another channel.')
})

test('product change defined verbatim', () => {
  for (const md of [F, C]) has(section(md, 'Reaching the human'), PRODUCT_CHANGE)
})

test('failed post retry rule', () => {
  for (const md of [F, C]) {
    const reach = section(md, 'Reaching the human')
    const codes = new Set(reach.split('\n').flatMap(exitCodes))
    for (const n of [3, 18, 17, 2, 10, 15]) assert.ok(codes.has(n), `exit ${n}`)
    has(reach, 'exit 3 after one `pernix daemon start`', 'same `--key` and `--body-file`', 'shorten the body', 'fix the command')
  }
})

// ---- R7

test('auto approve rule', () => {
  has(section(F, 'Gates'), '`doc` line `<doc> submitted`', "against the item's description, earlier approved docs, the item's rulings, the active project rulings and the charter", 'Auto Approve set -> `pernix doc approve <id> <doc> --via auto-approve`',
    '`pernix item note <id> <file> --lines <A-B> --body-file <f>`', '`pernix item request-changes <id> <file>`', 'Not in the Auto Approve set -> nothing', '`waiting: human`')
})

test('verbal approval rule', () => {
  has(section(F, 'Gates'), 'A verbal approval from the human in a human-started turn: `pernix doc approve <id> <doc> --via verbal --quote "<verbatim>"`. Never otherwise.')
})

test('foreman never edits human settings', () => {
  for (const cmd of ['pernix item auto-approve', 'pernix item auto-merge', 'pernix item skips']) {
    const lines = F.split('\n').filter((l) => l.includes(cmd))
    assert.ok(lines.length >= 1, cmd)
    for (const l of lines) assert.match(l, /\bNever\b/, `${cmd}: ${l}`)
  }
  // P119 R1.6: a Spike's skips are fixed, so the report-only exception is gone.
  has(section(F, 'Gates'), 'Never run `pernix item auto-approve`, `pernix item auto-merge` or `pernix item skips`.')
})

test('coordinator doc review and submit', () => {
  inOrder(section(C, 'Spec phases'), "On an author's `worker_done`", 'Review the full doc yourself', '`pernix doc upload <id> <doc> <path>`', '`pernix doc submit <id> <doc>`', 'End the turn',
    'arrives as a `doc` or `changes-requested` line')
})

test('changes requested and materialize', () => {
  const watch = section(C, 'Watch lines')
  has(watch.match(/^- `changes-requested`.*$/m)[0], "`read:` command (`pernix item notes <id> <file>`)", "verbatim to the doc's author")
  has(watch.match(/^- `doc`.*$/m)[0], '`tasks` and `test-cases` approved -> commit the frontmatter approval, and once every required doc is approved, `pernix item move <id> --to in-progress`, then `pernix spec materialize <id>`')
  has(section(C, 'Spec phases'), 'On approval of the last required doc (`tasks`, `test-cases`): `pernix item move <id> --to in-progress`', 'then `pernix spec materialize <id>`')
})

test('no gate commands', () => {
  for (const rel of MANUAL_FILES) for (const w of ['gate-create', 'gate-resolve', 'ask --resume', 'status: approved']) assert.ok(!read(rel).includes(w), `${rel}: ${w}`)
})

test('escalation overrides', () => {
  has(section(F, 'Gates'), '`waiting: foreman`', '`pernix item override <id> --reason "<text>"`', '`pernix spec event <id> override --coord <c> --reason "<text>"`', 'only within your authority, with a reason', 'Else a thread to the human.')
})

// ---- R8

test('items started with pernix item start', () => {
  has(section(F, 'Starting items'), 'Start a Spec, Task or Spike item with `pernix item start <id>`.', 'Never `orca orchestration worker-start` for an item.', 'Never `--worktree current` for an item.')
})

test('start exits 20 21 22', () => {
  const exit = read('crates/pernix-cli/src/exit.rs')
  const start = section(F, 'Starting items')
  const variants = [...exit.matchAll(/Start::(\w+) => (\d+)/g)]
  assert.deepEqual(variants.map((m) => Number(m[2])), [20, 21, 22])
  for (const [, name, code] of variants) {
    const words = name.replace(/([a-z])([A-Z])/g, '$1 $2').toLowerCase()
    const line = start.split('\n').find((l) => l.includes(`\`pernix item start\` exit ${code} (`))
    assert.ok(line, `exit ${code}`)
    assert.ok(line.match(/exit \d+ \(([^)]*)\)/)[1].replaceAll(',', '').startsWith(words), `exit ${code} meaning not ${words}: ${line}`)
  }
  has(start, '`--force --reason <text>`', '`--capacity-override <reason>`', 'only on a clear human instruction, an urgent request or a blocker')
})

test('start request line', () => {
  has(section(F, 'Watch lines').match(/^- `assign`.*$/m)[0], '`start requested`', '`pernix item start <id>` unless a rule refuses', 'refused -> reply on the item')
})

test('start sweep', () => {
  const start = section(F, 'Starting items')
  has(start, 'Start sweep: `pernix item list --json`', 'Planned items with no `blocked` flag whose start the human approved', '`pernix item start <id>` each',
    'Run the start sweep on `created` and `status` lines, after every `worker_done` and at every resume.')
  const watch = section(F, 'Watch lines')
  has(watch.match(/^- `created`.*$/m)[0], 'start sweep')
  has(watch.match(/^- `status`.*$/m)[0], 'to Done or Abandoned -> start sweep')
})

test('start order', () => {
  has(section(F, 'Starting items'), 'take Planned items with no `blocked` flag', 'order `priority` (urgent first, none = medium), `size` (tiny first, none last), oldest `statusSince`, unless the human named an order')
})

test('worker_done order', () => {
  inOrder(section(F, 'C traffic'), "`worker_done` of an item's worker, in order", '`pernix worker dispose <dispatch>`', '`pernix item show <id> --json`', 'Report the outcome', 'Start sweep')
})

test('halt rule and mid-run instruction', () => {
  has(section(F, 'C traffic'), '`orca orchestration send --to run:<C run> --type question --subject "FOREMAN: <topic>" --body "<instruction>" --json`', 'C replies `ack`', 'Send fails or no address -> halt rule.',
    'Halt rule: malformed message, board contradicts Orca, C unresponsive', 'a thread to the human with the evidence, wait. No guessing, no takeover.')
})

test('pr verdict', () => {
  has(section(F, 'PR verdict'), '`gh pr view <n>`', '`gh pr diff <n>`', '`gh pr checks <n>`', '`pernix pr verdict <id> <approved|changes>`',
    'Approved -> reply `approved` to C\'s question; C runs `pernix pr merge <id>`', 'C gone -> run `pernix pr merge <id>` yourself.', 'Changes -> reply to C\'s question with your comments verbatim')
})

// PR #81 review F2: an approval before the board records CI green exits 10 `CiNotGreen`; the board lags `gh`.
test('approval waits for board CI green, no loop', () => {
  inOrder(section(F, 'PR verdict'), '`pernix pr verdict <id> <approved|changes>`', '`approved` exit 10 `CiNotGreen`', 'board CI lags `gh`', 'no checks: green 10 minutes after the head',
    '`pernix repo sync <repo>`', 'end the turn', 'retry on the next `pr` line with CI green', 'never loop')
  inOrder(section(C, 'Closeout'), '`gh pr checks <n>`', 'Checks green and the board shows it (`pr.ci` `green` in `pernix item show <id> --json`', 'it lags `gh`',
    'a PR with no checks reads green 10 minutes after its head', '`pernix repo sync <repo>`', 'end the turn', 'never in a loop', 'ask the foreman for the verdict')
  assert.match(read('crates/pernix-engine/src/ci/map.rs'), /pub const ZERO_WAIT: i64 = 10 \* 60 \* 1_000;/)
})

test('merge permission line', () => {
  for (const rel of AGENTS) {
    const lines = read(rel).split('\n').filter((l) => l.startsWith('- Merge permission:'))
    assert.deepEqual(lines, [MERGE_LINE], rel)
  }
  has(section(F, 'PR verdict'), MERGE_LINE)
})

test('fresh worktree and cli only', () => {
  has(section(F, 'Discipline'), 'You write only `.pernix-foreman/foreman.md`.', 'Every spawn gets its own fresh worktree', 'All through the `orca` or `pernix` CLI: no raw `git worktree`, no ad-hoc PTY, no non-Orca subagent.')
})

// ---- R9

test('coordinator role', () => {
  has(section(C, 'Role'), 'you coordinate and delegate', 'has its own author: a new agent in a new terminal', 'Workers write code', 'You never write code, docs or specs yourself.')
})

test('coordinator start', () => {
  const start = section(C, 'Start')
  inOrder(start, 'orca status --json', 'orca orchestration run-create --objective "pernix <id>" --json', 'orca orchestration run-use --id <run> --json', 'pernix item show <id> --json')
  has(start, '`mkdir -p` it')
})

test('one author per doc, open until its approval', () => {
  const phases = section(C, 'Spec phases')
  has(phases, '`requirements` -> `product`, `design` -> `architect`, `test-cases` -> `qa`, `dag` -> `teamlead`. `qa` only writes the cases.', 'dispatch both in the same step: `test-cases` to a case author, `dag` to a tasks author', '`pernix doc submit <id> tasks` only after `test-cases` is approved', 'QA skipped -> no `test-cases` phase', 'pernix spec render --phase <phase> --spec-dir <dir> --templates <skill dir>/templates --goal \'<goal>\' > <brief file>',
    'pernix role start <id> <role> --spec-file <brief file> --json', 'orca orchestration worker-start --task <t> --terminal <handle> --json',
    'never a second doc in its terminal', "Keep an author's terminal open until its doc is approved, then `pernix worker dispose <dispatch>`", 'when an approved doc must change -> a new author')
  has(section(C, 'Hard rules'), 'Except a doc author, open until its doc is approved', 'A doc author takes a slot only while its dispatch runs, none while it waits for approval.')
  has(section(C, 'Mail wake', '###'), '`pernix worker sweep --run <run>` (`kept open`: leave it only for a doc author whose doc is not approved yet; any other: finish its `worker_done` steps, then run the dispose the line names;')
  has(section(C, 'Watch lines'), '- `doc`: approved -> dispose its author,', '- `status`: to Abandoned -> dispose every author')
  has(section(R, 'Compaction'), 'Each `kept open` line', 'its revisions go to that handle', '- Any other worker -> finish its `worker_done` steps')
  has(phases, 'Author failed or gone -> dispose, never `--retry-of`.')
  has(section(C, 'Implementation'), '- Doc author -> a new author (`## Spec phases`).')
  has(section(R, 'Restart'), 'A doc author is never retried')
})

test('tasks validated before submit', () => {
  inOrder(section(C, 'Spec phases'), '`pernix spec validate <dir>/tasks.md` (exit 30: send the errors to its author)', '`pernix doc submit <id> <doc>`')
})

test('revision route', () => {
  has(section(C, 'Spec phases'), 'A decision that changes an approved doc takes the revision route: a new version via a new author, `pernix doc upload <id> <doc> <path>`, `pernix doc submit <id> <doc>`. The daemon resets the approval.')
})

// ---- R10

test('slots and cap', () => {
  has(section(C, 'Implementation'), 'orca orchestration task-list --ready --brief --json', 'While live workers < cap')
  has(section(C, 'Hard rules'), 'The cap is the `Live workers <= <n>` line of the approved `tasks.md` when present, else 2.', 'Impl, verify, rework, closeout, review and QA workers all count.')
})

test('impl worker_done order', () => {
  inOrder(section(C, 'Implementation'), 'Impl `worker_done`', 'pernix worker dispose <dispatch>', 'merge its branch', 'pernix worker rm-worktree <dispatch>', 'pernix spec event <id> impl-done --coord <coord> --sha <sha>', 'when a slot is free')
})

test('verify worker_done and escalation', () => {
  const impl = section(C, 'Implementation')
  inOrder(impl, 'Verify `worker_done`', 'pernix worker dispose <dispatch>', 'pernix spec event <id> verify-done --coord <coord> --verdict approve', '--verdict reject --requests-file <f>', 'requests verbatim',
    '`pernix spec event <id> verify-done` exit 34', '`waiting: foreman`', '`dag` override line')
})

test('worker failure', () => {
  has(section(C, 'Implementation'), '`orca orchestration worker-show --dispatch <d> --json`', '`orca orchestration worker-start --task <t> --retry-of <d>`', '`outcome_unknown` -> `orca orchestration worker-stop`',
    '`pernix worker rm-worktree <dispatch> --abandoned`', 'Third failure on one task -> the foreman')
})

test('loop until status exits 0', () => {
  has(section(C, 'Implementation'), 'Loop until `pernix spec status <id>` exits 0 (exit 35: work remains, continue).')
})

test('standards file', () => {
  has(section(C, 'Implementation'), 'human code-craft feedback -> append it to `.claude/orca-spec/standards.md` and commit it')
})

// ---- R11

test('closeout worker and worktree sweep', () => {
  inOrder(section(C, 'Closeout'), 'After `pernix spec status <id>` exits 0', 'pernix spec render --phase closeout --spec-dir <dir>', '`pernix worker dispose <dispatch>`', '`pernix worker sweep --run <run> --worktrees` clean')
})

test('branch push and code review move', () => {
  inOrder(section(C, 'Closeout'), '`pernix item branch <id> <name>`', 'push the branch', '`pernix item pushed <id> <sha>`', '`pernix item move <id> --to code-review`')
})

test('review and qa agents', () => {
  has(section(C, 'Closeout'), 'names the `pernix` and `pernix-review` skills, then `pernix review record <id> <report> --verdict <pass|changes-requested> --head <sha> --findings <n>`', 'Never you, never a worker that implemented the item.',
    '`pernix qa run`', '`pernix qa waive`', 'then back through Code Review')
  assert.doesNotMatch(C, /pernix qa (cases|case-review)/)
})

test('pr and end', () => {
  inOrder(section(C, 'Closeout'), '`gh pr create`', '`pernix item move <id> --to pr --pr <n>`', '`gh pr checks <n>`', 'The daemon records CI per head', 'ask the foreman for the verdict',
    'the daemon records it', 'orca orchestration send --type worker_done')
})

test('spike has no coordinator', () => {
  has(section(C, 'Role'), 'A Spike has no coordinator.')
  has(F, 'a Spike gets a plain assignee, no coordinator')
  assert.doesNotMatch(section(C, 'Closeout'), /Report-only|report-only/)
})

// P119 R10.1: no `one-off` left in the manuals.
test('no one-off in the manuals', () => {
  for (const rel of MANUAL_FILES) assert.doesNotMatch(read(rel), /one-off|report-only/i, rel)
})

// ---- R12

test('questions to the foreman', () => {
  has(section(C, 'Foreman'), 'an escalation outside your authority, a third worker failure, a suspected product change', 'the PR verdict', 'orca orchestration ask --question')
  has(section(C, 'Hard rules'), 'Every question outside your authority goes to the foreman', 'Keep working on what it does not block.')
})

test('answer wakes by mail', () => {
  has(section(C, 'Foreman'), 'The answer wakes you as mail.', '`FOREMAN: answer <msg_id>`')
  has(section(F, 'C traffic'), 'then wake C: `orca orchestration send --to run:<C run> --type question', '`<C run>` = the first Run in `orca orchestration run-list --json` `.result.runs[]` (newest first) whose objective equals `"pernix <id>"`',
    'none (Spike assignee) -> `dispatch:<d>` of its open assignment while `worker-show` reports it active')
  assert.doesNotMatch(F, /--to dispatch:<C/)
})

test('task reuses closeout', () => {
  const oneOff = section(C, 'Task')
  has(oneOff, '`## Closeout` from step 3', 'worker-failure rules of `## Implementation` only.', 'Skip `## Spec phases`, `## Implementation` and `## Closeout` steps 1-2.')
  has(section(C, 'Mail wake', '###'), 'Task implementation worker -> `## Task`.')
  has(section(C, 'Watch lines'), 'Task: `## Task` step 4')
  const lines = (md) => md.split('\n').map((l) => l.trim().replace(/^\d+\. /, '')).filter((l) => l.length > 20)
  const closeout = lines(section(C, 'Closeout'))
  for (const l of lines(oneOff)) assert.ok(!closeout.includes(l), `copied Closeout line: ${l}`)
  assert.doesNotMatch(oneOff, /gh pr create|pernix item (branch|pushed|move)|pernix review record|pernix qa /)
  has(section(C, 'Closeout'), '--subject "<spec|task> <id> done"')
  has(section(F, 'C traffic'), '(`spec <id> done` or `task <id> done`, PR merged)')
})

test('foreman question acked', () => {
  const foreman = section(C, 'Foreman')
  has(foreman, '`orca orchestration reply --id <msg> --body "ack" --json`, then act on its body', 'A second answer for a `<msg_id>` already acted on -> ack, nothing more.',
    'Any other `question` whose subject starts `FOREMAN:` is the foreman\'s instruction: ack it the same way, then act on it.')
})

test('blocked coords named', () => {
  has(section(C, 'Foreman'), 'Name the coords the question blocks in its text, and dispatch nothing the pending question blocks.', 'blocked coords: X,Y')
})

test('ids from assignment record', () => {
  has(section(C, 'Start'), 'Your own task and dispatch ids are in your open assignment record (`assignments[]` in `pernix item show <id> --json`).')
  has(section(C, 'Closeout'), 'ids from your assignment record', '--task-id <task> --dispatch-id <dispatch>')
})

test('foreman answer mail names msg_id and question subject', () => {
  const sends = codeTexts(section(F, 'C traffic')).filter((t) => t.startsWith('orca orchestration send') && t.includes('FOREMAN: answer'))
  assert.equal(sends.length, 1)
  const subject = sends[0].match(/--subject "([^"]*)"/)[1]
  has(subject, '<msg_id>', '<question subject>')
})

// R7-2: a push in Pr resets the verdict; the foreman judges the new head or sends it back for review.
test('push in Pr needs a new verdict', () => {
  has(section(F, 'PR verdict'), 'A push in Pr resets the verdict: judge the new head.', 'More than a main merge and its conflict fixes -> `pernix item move <id> --to in-progress --reason "<why>"`, never approve.')
  has(section(C, 'Closeout'), 'Any push in PR (a conflict rework too) resets the verdict to pending: once CI is green on the new head, ask again.')
})

// R7-4, R7-5, R7-8: C answers by reply, never re-uploads an approved doc unasked, ticks tasks.md.
test('coordinator reply, approved docs and ticked tasks', () => {
  has(section(C, 'Hard rules'), 'Every question you answer (a worker\'s, the foreman\'s) gets `orca orchestration reply --id <msg> --body "<answer>" --json`, never an `orca orchestration send`.')
  has(section(C, 'Spec phases'), 'Never upload an approved doc again otherwise (no cleanup, no wording fix): only a change request or such a decision reopens it.')
  has(section(C, 'Implementation'), 'Each coord approved (`verify-done --verdict approve`) -> tick its box in `tasks.md` (`- [ ] <n>` -> `- [x] <n>`) on the spec branch and commit it')
})

test('resume compaction recovers answered asks', () => {
  const comp = section(R, 'Compaction')
  inOrder(comp, 'orca orchestration run-use', 'orca orchestration check --terminal <my handle> --full --json', 'orca orchestration inbox', 'FOREMAN: answer <msg_id>')
})

test('run lookup takes first match and reports', () => {
  inOrder(section(R, 'Restart'), 'first match in list order', 'orca orchestration send --type status')
  has(section(F, 'First action'), 'first match in list order')
  for (const rel of MANUAL_FILES) assert.doesNotMatch(read(rel), /newest if several/i, rel)
})

// ---- R13

test('resume compaction', () => {
  const fc = section(FR, 'Resume').match(/^- \*\*Compaction\*\*.*$/m)[0]
  inOrder(fc, '`orca orchestration run-current --json`', '`orca orchestration run-use --id <run> --json`', '`orca orchestration check --terminal <my handle> --full --json`', '`pernix watch --drain`', '`pernix item list --json`',
    '`orca orchestration worker-list --run <run> --json`', 'start sweep', 'Never re-dispatch a `dispatched` worker.')
  const cc = section(R, 'Compaction')
  inOrder(cc, 'orca orchestration run-current --json', 'orca orchestration run-use --id <run> --json', 'pernix watch --drain', 'pernix item show <id> --json', 'pernix spec status <id>',
    'orca orchestration worker-list --run <run> --json', 'Never re-dispatch a worker that is `dispatched`.')
})

test('resume restart', () => {
  inOrder(section(FR, 'Resume'), '**Orca or terminal restart**', '`orca status --json` (not ready -> `orca open --json`)', '`.pernix-foreman/foreman.md`', '`orca orchestration run-use --id <run> --json`',
    '`orca orchestration check --terminal <my handle> --full --json`', '`orca orchestration worker-list --run <run> --json`', '`orca terminal send --terminal <handle> --text "continue" --enter --json`', '`pernix watch --board --drain`')
  has(section(FR, 'Resume'), 'ORCA_PANE_KEY', 'assigneePaneKey', 'processIncarnation', 'no retry', 'NEW terminal')
  inOrder(section(R, 'Restart'), 'orca status --json', 'orca orchestration run-list --json', '"pernix <id>"', 'orca orchestration run-use --id <run> --json', 'orca orchestration check --terminal <my handle> --full --json',
    'orca orchestration worker-list --run <run> --json', 'orca terminal send --terminal <handle> --text "continue" --enter --json', 'pernix watch --drain')
  has(section(R, 'Restart'), 'ORCA_PANE_KEY', 'assigneePaneKey', 'processIncarnation', 'no retry')
})

test('resume reboot', () => {
  has(section(FR, 'Resume'), '**Reboot**: as restart, once the environment the workers need is back.')
  inOrder(section(FR, 'Resume'), '**Reboot**', 'Specifying, In Progress, Code Review, QA or PR', '`orca orchestration dispatch --task <task> --to <handle> --json`', '`orca orchestration worker-start --task <task> --worktree "id:<item\'s repo>::<path>" --agent <agent> --json`',
    'no `--retry-of`', '`pernix item dispatched <id> ', '`FOREMAN: linked`', 'handoff file; none -> branch, status, PR, last review report')
  has(section(F, 'Starting items'), 'Never `orca orchestration worker-start` for an item. One exception: Reboot step 2')
  has(section(FR, 'Resume'), '-> halt rule; after a reboot -> Reboot.')
  inOrder(section(R, 'Reboot'), '`FOREMAN: linked`', 'run no assignee command', 'from the open assignment record', 'the handoff file, or without one the branch, status, PR and last review report', 'As `## Restart`, after the environment the workers need is back')
})

test('lost mail', () => {
  has(section(FR, 'Resume'), '`orca orchestration inbox --terminal run:<run> --limit 50 --full`')
  has(section(R, 'Lost mail'), 'orca orchestration inbox --terminal run:<run> --limit 50 --full')
})

test('run id from foreman.md', () => {
  has(section(F, 'First action'), '`.pernix-foreman/foreman.md` has a `foreman run: <id>` line -> `orca orchestration run-use --id <id> --json`')
  has(section(FR, 'Resume'), 'Run id from `.pernix-foreman/foreman.md`')
})

test('run lookup by objective', () => {
  const objective = (text, re) => { const m = text.match(re); assert.ok(m, String(re)); return m[1] }
  assert.equal(objective(section(C, 'Start'), /run-create --objective "([^"]+)"/), 'pernix <id>')
  assert.equal(objective(section(R, 'Restart'), /objective is exactly `"([^"]+)"`/), 'pernix <id>')
  const first = section(F, 'First action')
  assert.equal(objective(first, /run-create --objective "([^"]+)"/), 'pernix foreman: <cwd name>')
  assert.equal(objective(first, /objective equals `"([^"]+)"` exactly/), 'pernix foreman: <cwd name>')
  for (const l of F.split('\n').filter((x) => x.includes('run-list'))) assert.match(l, /missing|`<C run>` = /, l)
})

// ---- R14

test('pernix skill loaded first', () => {
  for (const md of [F, C]) has(section(md, 'Load first'), 'the `pernix` skill', 'reach, claim, items, docs, threads, project, gates, doorbell and exit codes', 'names only the commands each step runs')
})

test('exit codes match exit.rs families', () => {
  let named = 0
  for (const [k, md] of Object.entries(MANUALS)) {
    let fenced = false
    for (const line of md.split('\n')) {
      if (line.trimStart().startsWith('```')) { fenced = !fenced; continue }
      const codes = exitCodes(line)
      if (codes.length === 0) continue
      const cmds = pernixCommands(fenced ? `\`${line}\`` : line).map((c) => c.split(/\s+/).filter(Boolean))
      assert.ok(cmds.length >= 1, `${k}: exit code with no pernix command: ${line}`)
      for (const n of codes) {
        assert.ok(cmds.some((w) => exitFamily(w).has(n)), `${k}: exit ${n} not in the family of ${cmds.map((w) => w.join(' ')).join(', ')}: ${line}`)
        named++
      }
    }
  }
  assert.ok(named >= 20)
})

test('never section holds M1 rules', () => {
  const m1 = section(read('pernix/skills/pernix/SKILL.md'), 'Never').split('\n').filter((l) => l.startsWith('- '))
  assert.ok(m1.includes('- Never start a Monitor or a background watch.'))
  for (const md of [F, C]) {
    const never = section(md, 'Never')
    has(never, 'files under `.pernix/` by hand', 'git commands in `.pernix/`', 'claim variables', 'approve, review or QA your own work', 'Monitor', 'background watch',
      'The `.pernix/` guard is a seat belt, not a security boundary: a path built at run time passes.')
    // NEVER_LINE replaces M1's Monitor line with a superset.
    for (const l of m1) has(never, l === '- Never start a Monitor or a background watch.' ? NEVER_LINE : l)
    assert.ok(NEVER_LINE.startsWith('- Never start a Monitor or a background watch'))
  }
})

test('M1 files unchanged', () => {
  for (const [rel, sha] of Object.entries(M1_SHA)) assert.equal(createHash('sha256').update(raw(rel)).digest('hex'), sha, rel)
})

// ---- R15

test('every command is a CLI form', () => {
  let n = 0
  for (const [k, md] of Object.entries(MANUALS)) {
    for (const cmd of pernixCommands(md)) {
      const words = cmd.split(/\s+/).filter(Boolean)
      if (words.length === 0 || words[0] === '--help' || words[0] === '--version' || words[0] === 'upgrade:') continue
      assert.ok(formOf(words), `${k}: not a CLI form: pernix ${cmd}`)
      n++
    }
  }
  assert.ok(n > 60)
})

test('every flag is a declared long flag', () => {
  const flags = declaredFlags()
  const used = Object.values(MANUALS).flatMap((md) => pernixCommands(md).flatMap((c) => [...c.matchAll(/(?:^|\s)--([a-z][a-z-]*)/g)].map((m) => m[1])))
  assert.ok(used.length > 30)
  for (const flag of used) assert.ok(flags.has(flag), `undeclared flag --${flag}`)
})

test('orca and gh commands allowlisted', () => {
  for (const [bin, allow] of [['orca', ORCA_ALLOW], ['gh', GH_ALLOW]]) {
    const seen = new Set()
    for (const [k, md] of Object.entries(MANUALS)) {
      for (const lead of binCommands(md, bin)) {
        const entry = allow.find((a) => `${lead} `.startsWith(`${a} `))
        assert.ok(entry, `${k}: ${bin} ${lead} not allowlisted`)
        seen.add(entry)
      }
    }
    assert.ok(seen.size >= allow.length - 2, `${bin}: allowlist entries unused: ${allow.filter((a) => !seen.has(a))}`)
  }
})

// ---- R16

test('checklists exist and are human only', () => {
  MT.forEach((rel, i) => {
    assert.ok(existsSync(join(REPO, rel)), rel)
    const md = read(rel)
    has(md, `- **ID:** MT-MAN-${i + 1}`, '- **Kind:** manual product case, **human only, never run by an agent**', '## Preconditions', '## Steps', '## Expected', '## Record')
  })
})

test('checklists cover cases a-i', () => {
  for (const rel of MT) {
    const md = read(rel)
    for (const s of ['Steps', 'Expected']) for (const c of 'abcdefghi') assert.ok(section(md, s).includes(`**(${c})`), `${rel} ${s} (${c})`)
  }
})

test('turn-end wake in opencode and agy checklists', () => {
  const caseLine = (md, c) => section(md, 'Expected').split(/\n(?=\d+\. )/).find((b) => b.includes(`**(${c})**`))
  for (const rel of MT.slice(1)) {
    const md = read(rel)
    for (const c of 'bcgi') assert.match(caseLine(md, c), /turn end \(LM2\)/, `${rel} (${c})`)
  }
  const agy = read(MT[2])
  for (const c of 'abc') has(caseLine(agy, c), 'agy may ask before running `orca`', '(L5)')
})

// ---- Review round 1

test('restart request line runs the printed command', () => {
  const assign = section(F, 'Watch lines').match(/^- `assign`.*$/m)[0]
  has(assign, '`restart requested`', 'the line\'s `run:` command', '`pernix item start <id> --restart --cause "<text>"`')
})

test('exit 7 only on rm-worktree and sweep --worktrees', () => {
  let n = 0
  for (const [k, md] of Object.entries(MANUALS)) {
    for (const line of md.split('\n').filter((l) => exitCodes(l).includes(7))) {
      const cmds = pernixCommands(line.includes('`') ? line : `\`${line}\``)
      assert.ok(cmds.some((c) => /^worker (?:rm-worktree|sweep .*--worktrees)/.test(c)), `${k}: exit 7 off rm-worktree: ${line}`)
      assert.ok(!/pernix worker dispose[^.;]*exit 7/.test(line.replaceAll('`', '')), `${k}: exit 7 on dispose: ${line}`)
      n++
    }
  }
  assert.ok(n >= 2)
})

test('substitution bodies are scanned', () => {
  const cmds = pernixCommands(C)
  assert.ok(cmds.some((c) => c.startsWith('spec render --phase <x> --spec-dir <x> --templates <x>/templates --goal')), 'spec render --goal not scanned')
  assert.ok(cmds.some((c) => c.startsWith('spec render --phase closeout --spec-dir <x>')), 'closeout render not scanned')
})

test('formOf keeps word order', () => {
  assert.equal(formOf(['thread', '<id>', 'open']), undefined)
  assert.equal(formOf(['item', '<id>', 'start']), undefined)
  assert.deepEqual(formOf(['spec', 'event', '<id>', 'override', '--coord', '<c>']), ['spec', 'event', 'override'])
  assert.deepEqual(formOf(['item', 'start', '<id>', '--restart']), ['item', 'start'])
})

test('coordinator wakes on a human merge', () => {
  has(section(C, 'Watch lines').match(/^- `pr`.*$/m)?.[0] ?? '', 'merged', '`## Closeout` step 10')
  has(section(F, 'PR verdict'), 'reply to C\'s question with the verdict and `merge left to the human`')
})

test('foreman closes the assignment on C\'s final worker_done', () => {
  for (const md of [C, R]) for (const cmd of ['pernix item end', 'pernix item cleanup']) assert.ok(!md.includes(cmd), `coordinator names ${cmd}`)
  // R2-7: the assignment ends as done before dispose, else the system ends it as dropped.
  inOrder(section(F, 'C traffic'), "C's final `worker_done`", 'Report the outcome', '`pernix item end <id> --reason done`', '`pernix worker dispose <dispatch>`', '`pernix worker rm-worktree <dispatch>`', '`--abandoned` only when the item\'s PR is merged',
    'a squash commit is not an ancestor', '`pernix item cleanup <id> --fate <fate>`', '`pernix item move <id> --to done`', 'Start sweep')
})

test('resume after merge runs closeout step 10', () => {
  has(section(R, 'PR verdict first'), '`MERGED` -> run `## Closeout` step 10 in `SKILL.md`')
  assert.ok(!section(R, 'PR verdict first').includes('write nothing to the repo'))
})

// ---- Review round 2

test('coordinator records no CI', () => {
  for (const md of [C, R]) assert.ok(!pernixCommands(md).some((c) => c.startsWith('pr ci')), 'coordinator runs pernix pr ci')
  has(section(C, 'Closeout'), 'The daemon records CI')
})

test('reviewer and QA runner move the item', () => {
  const close = section(C, 'Closeout')
  // R4-9: the reviewer records and moves back on changes; after a pass C moves on (table.rs T9).
  inOrder(close, 'names the `pernix` and `pernix-review` skills', '`pernix review record <id> <report> --verdict <pass|changes-requested> --head <sha> --findings <n>`',
    '`changes-requested` -> its own move `pernix item move <id> --to in-progress`', '`pass` -> no move', 'A `pass` round on the head -> you move it on: `pernix item move <id> --to qa`',
    '`pernix item move <id> --to pr --pr <n>` when QA is skipped')
  // R4-3: the reviewer starts in the same turn as the move to Code Review.
  has(close, '`pernix item move <id> --to code-review`, then step 5 in the same turn')
  assert.match(RULES_SRC('table.rs'), /RowId::T9,[\s\S]*?&\[AS, FM, H\],[\s\S]*?P::ReviewOnHead/)
  inOrder(close, 'one QA runner, never the case author', 'approved `test-cases` doc', '`pernix qa run`', '`pernix qa waive`', '`--case TC<n>=...`', '`pernix item move <id> --to pr --pr <n>`',
    '`fail:code` -> `pernix item move <id> --to in-progress`')
  inOrder(close, '`gh pr create`', '`pernix item move <id> --to code-review`')
})

// R5.4: a fail:case run sends the test-cases doc back; a new version, then a new QA runner.
test('fail:case gets a new test-cases version, then a new QA runner', () => {
  const qa = RULES_SRC('qa.rs')
  assert.match(qa, /if case && !legacy \{[\s\S]*?send_back\(item, DocKind::TestCases, current, st\);/)
  assert.match(qa, /independent\(item, by, true, Action::RecordRun\)/)
  const step7 = section(C, 'Closeout').match(/^7\. .*$/m)?.[0] ?? ''
  has(step7, 'A `fail:case` run, `ReviewNotOnHead`, a reviewer or QA runner gone: read `<skill dir>/closeout.md`.')
  inOrder(section(CL, 'Step 7, rarer cases'), 'Item still in QA after a `fail:case` run', 'a new version via a new case author', 'findings verbatim', '`pernix doc upload <id> test-cases <path>`', '`pernix doc submit <id> test-cases`', 'a new QA runner as in step 6')
  assert.doesNotMatch(section(C, 'Closeout'), /case-review|qa\.phase/)
})

test('task case author runs in parallel with the worker', () => {
  inOrder(section(C, 'Task'), 'QA declared yes', 'start a case author in parallel with the worker', 'never the worker and never you', '`pernix role start <id> qa --spec-file <brief file> --json`', 'the item description verbatim, the QA declaration',
    '`<skill dir>/templates/test-cases.md`', '`pernix doc upload <id> test-cases <path>`', '`pernix doc submit <id> test-cases`', 'QA declared no: no case author')
})

test('in progress before materialize', () => {
  inOrder(section(C, 'Watch lines').match(/^- `doc`.*$/m)[0], '`pernix item move <id> --to in-progress`', '`pernix spec materialize <id>`')
  inOrder(section(C, 'Spec phases'), 'On approval of the last required doc (`tasks`, `test-cases`): `pernix item move <id> --to in-progress`', '`pernix spec materialize <id>`')
})

test('rm-worktree from the item repo, one fate per open record', () => {
  const fin = section(F, 'C traffic')
  inOrder(fin, "C's final `worker_done`", 'a checkout of the item\'s repo', '`assignments[]`', 'no `worktreeFate`', '`pernix worker rm-worktree <dispatch>`',
    '`pernix item cleanup <id> --fate <fate>`', 'one `--fate` per record', '`removed` when its rm-worktree exited 0, else `kept:<why>`')
  has(fin.match(/^- `pernix worker rm-worktree <dispatch>` exit.*$/m)[0], 'Exit 2', 'checkout of the item\'s repo')
  assert.ok(!fin.includes('`pernix item cleanup <id> --fate removed`'), 'single fixed fate')
})

test('planned needs agent, model and the human quote', () => {
  const board = section(F, 'Board state')
  has(board, '`pernix item create --type <type> --size <size> --category <category> --title <title> --project <project> --repo <repo> --description-file <f> --agent <agent> --model <model>` plus `--status draft` (proposal)',
    '`--status planned --quote "<verbatim>"`')
  has(section(F, 'Spec sizing and breakdown'), '`pernix item move <id> --to planned --quote "<verbatim>"`')
})

test('merged item moved to done', () => {
  // PF25: Done refuses every thread reply and resolve, so the outcome goes first.
  inOrder(section(F, 'C traffic'), "C's final `worker_done`", 'Report the outcome', 'Done refuses thread posts and resolves', '`pernix item end <id> --reason done`', '`pernix item move <id> --to done`')
})

test('no FOREMAN mail after C\'s final worker_done', () => {
  // PF31: C's terminal is gone, Orca escalates undeliverable mail.
  has(section(F, 'C traffic'), "C's final `worker_done` (`spec <id> done` or `task <id> done`, PR merged), or a Spike's after `pernix spike accept`, in order. Only you can record cleanup and end the assignment. Send C no `FOREMAN:` mail after it: it cannot be delivered.")
})

test('QA runner gone: C moves QA to PR, the foreman as fallback', () => {
  // R2-11 (#81): QA -> PR is QA, AS, FM or H (table.rs T12).
  assert.match(RULES_SRC('table.rs'), /RowId::T12,[\s\S]*?&\[QA, AS, FM, H\]/)
  has(section(F, 'Gates'), '- QA runner gone, every case passed or waived: `pernix item move <id> --to pr --pr <n>`, `<n>` from C\'s ask.')
  const step7 = section(C, 'Closeout').match(/^7\. .*$/m)?.[0] ?? ''
  has(step7, 'a reviewer or QA runner gone: read `<skill dir>/closeout.md`.')
  has(section(CL, 'Step 7, rarer cases'), 'Out of Code Review you run only that move, and out of QA only this one: the QA runner gone before its move, every case passed or waived -> `pernix item move <id> --to pr --pr <n>` yourself; refused -> ask the foreman, naming the PR number `<n>`, who moves it to PR.')
  assert.ok(!step7.includes('You run no move out of Code Review or QA'))
})

test('rm-worktree step runs from the item repo checkout', () => {
  has(section(F, 'C traffic'), "4. From a checkout of the item's repo (`cd` there first), for each record")
})

test('item end after dispose still ends as done', () => {
  // R2-7 (#81): FM's done over the system's dropped end, when the dispatch succeeded.
  assert.match(RULES_SRC('assignment.rs'), /fn system_dropped\([\s\S]*?EndReason::Done[\s\S]*?Role::FM[\s\S]*?EndReason::Dropped/)
  has(section(F, 'C traffic'), "`pernix item end <id> --reason done` (after dispose too: it corrects the system's `dropped` if C's dispatch succeeded).")
  assert.ok(!F.includes('ends as dropped'))
})

test('dispose exit 6 after C\'s final worker_done sends C no mail', () => {
  const exit6 = section(F, 'C traffic').match(/^- `pernix worker dispose <dispatch>` exit.*$/m)?.[0] ?? ''
  has(exit6, "Exit 6 (C's worktree still hosts C's workers): tell C, retry; after C's final `worker_done`, a thread naming the occupants.")
  assert.ok(!exit6.includes('dispose the finished ones'), 'occupants are unsettled: disposing them exits 4')
})

test('merged Pr item with cleanup done and no open assignment reaches Done', () => {
  // A lost outcome post (compaction) left the item in Pr: the sweep finishes C's final sequence.
  has(section(F, 'Starting items'), "- The sweep also takes Pr items with `pr.merged` and every `assignments[]` record ended with a `worktreeFate`: report the outcome unless its threads (`pernix item show <id> --json`) hold it, then `pernix item move <id> --to done`.",
    'Run the start sweep on `created` and `status` lines, after every `worker_done` and at every resume.')
  const resume = section(FR, 'Resume')
  has(resume.match(/^- \*\*Compaction\*\*.*$/m)?.[0] ?? '', 'start sweep')
  has(resume.match(/^ {2}5\. .*$/m)?.[0] ?? '', 'start sweep')
})

test('tasks approval commits the frontmatter; no doc phase after tasks', () => {
  has(section(C, 'Spec phases'), 'then dispatch the next phase. After `tasks` and `test-cases` no doc phase follows: implementation starts (below), so neither stays `pending-review`.')
})

test('merge confirm copy matches Needs: checks are green', () => {
  const ui = read('web/src/item/confirm.tsx')
  has(ui, ': checks are green. The foreman merges pull request #{v.pr?.number}.')
  has(read('web/e2e/confirm.spec.ts'), '“Merge fixture”: checks are green. The foreman merges pull request #42.')
  has(read('web/src/needs/NeedsPage.tsx'), 'The foreman merges: checks are green.')
  assert.ok(!ui.includes('once its checks pass'))
})

test('move to Done waits for the outcome post', () => {
  // PF25: a failed post retried after the move to Done is refused.
  has(section(F, 'C traffic'), '6. Once step 1 posted, now or on its retry: `pernix item move <id> --to done`.')
})

test('mid-run instruction only when waiting costs real work', () => {
  has(section(F, 'C traffic'), "- Mid-run instruction, when waiting for C's next question costs real work (redirect, stop, priority):")
})

test('gates survive compaction, repo changes go through items', () => {
  has(section(F, 'Reaching the human'), 'a compaction before the retry loses them. Gates are board state, not lost.')
  has(section(F, 'Discipline'), '- You write only `.pernix-foreman/foreman.md`. Repo changes go through started items.')
})

test('board is the source of doc approval', () => {
  // PF28: committed docs kept pending-review frontmatter after board approval.
  has(section(C, 'Watch lines'), "- `doc`: approved -> dispose its author, commit the doc's frontmatter approval, then dispatch the next phase (`## Spec phases`);")
  has(section(C, 'Spec phases'), 'The board is the source of doc approval, never the doc\'s frontmatter `status`. On a `doc` approved line, set the doc\'s frontmatter `status` to `approved` and `approvedAt` (ISO 8601 UTC) on the spec branch and commit it, then dispatch the next phase.')
})

test('foreman resolves only threads it opened', () => {
  has(section(F, 'Reaching the human'), 'Close a thread you opened: `pernix thread resolve <id> <thread>`')
})

test('flags checked per form', () => {
  const flags = formFlags()
  for (const f of FORM_WORDS.filter((w) => w[0] !== 'help' && !w[0].startsWith('-'))) assert.ok(flags.has(f.join(' ')), `form without flags entry: ${f.join(' ')}`)
  assert.ok(!flags.get('worker dispose').has('abandoned'))
  assert.ok(flags.get('worker rm-worktree').has('abandoned'))
  assert.ok(flags.get('item move').has('quote') && !flags.get('item move').has('agent'))
  let n = 0
  for (const [k, md] of Object.entries(MANUALS)) {
    for (const cmd of pernixCommands(md)) {
      const words = cmd.split(/\s+/).filter(Boolean)
      const form = formOf(words)
      if (!form) continue
      const own = flags.get(form.join(' '))
      for (const m of cmd.matchAll(/(?:^|\s)--([a-z][a-z-]*)/g)) { assert.ok(own.has(m[1]), `${k}: --${m[1]} not a flag of pernix ${form.join(' ')}: ${cmd}`); n++ }
    }
  }
  assert.ok(n > 30)
})

test('formArgs reads clap requirements', () => {
  const args = formArgs()
  const required = (form) => [...args.get(form).flags].filter(([, a]) => a.required).map(([n]) => n).sort()
  assert.deepEqual(required('project context add'), ['why'])
  assert.deepEqual(args.get('project context add').groups, [['path', 'link']])
  assert.deepEqual(required('project charter edit'), ['base', 'file'])
  assert.deepEqual(args.get('project ruling add').groups, [['quote', 'quote-file']])
  assert.deepEqual(required('item create'), ['project', 'repo', 'title', 'type'])
  assert.deepEqual(args.get('item show').positional, { min: 1, max: 1 })
  assert.deepEqual(args.get('item notes').positional, { min: 1, max: 2 })
  assert.deepEqual(args.get('spec event verify-done').positional, { min: 1, max: 1 })
  assert.deepEqual(required('spec event verify-done'), ['coord', 'verdict'])
  const project = [...args.keys()].filter((k) => k.startsWith('project '))
  assert.ok(project.length > 8)
  for (const k of project) assert.ok(args.get(k).flags.has('project'), `${k} without --project`)
  assert.ok(checkArgs('project context add --project <x> --path <x>').some((p) => p.includes('--why')))
  assert.ok(checkArgs('doc submit <x>').some((p) => p.includes('positionals')))
  assert.deepEqual(checkArgs('item show'), [])
})

test('required args per form', () => {
  const S = read('pernix/skills/pernix/SKILL.md')
  let n = 0
  const SX = read('pernix/skills/pernix/experts.md')
  for (const [k, md] of Object.entries({ ...MANUALS, S, SX })) {
    for (const cmd of pernixCommands(md)) { if (cmd.startsWith('upgrade:')) continue; assert.deepEqual(checkArgs(cmd), [], `${k}: pernix ${cmd}`); n++ }
  }
  assert.ok(n > 150)
  const flags = formFlags()
  for (const cmd of pernixCommands(S)) {
    const form = formOf(cmd.split(/\s+/).filter(Boolean))
    if (!form) continue
    for (const m of cmd.matchAll(/(?:^|\s)--([a-z][a-z-]*)/g)) assert.ok(flags.get(form.join(' ')).has(m[1]), `S: --${m[1]} not a flag of pernix ${form.join(' ')}: ${cmd}`)
  }
})

// Role table: every state-changing pernix command the manuals assign, as (manual, role, command, status), checked
// against crates/pernix-rules read as text. F = foreman (FM), C = coordinator (AS) plus the Code Review (RV) and QA (QA)
// agent briefs it writes. `cmd` is pernixCommands' normalized text (placeholders `<x>`, quoted args `""`), matched as a prefix.
const RULES_SRC = (f) => read(`crates/pernix-rules/src/${f}`)
const KEBAB = { Draft: 'draft', Planned: 'planned', Specifying: 'specifying', InProgress: 'in-progress', CodeReview: 'code-review', Qa: 'qa', Pr: 'pr', Done: 'done', Abandoned: 'abandoned' }
const kebabStatus = (s) => KEBAB[s] ?? assert.fail(`unknown status ${s}`)

// Role::X names in `text`, expanding RoleSet consts of `file` (`const H_FM: RoleSet = RoleSet::of(Role::H).with(Role::FM);`).
function rolesIn(file, text, seen = new Set()) {
  const src = RULES_SRC(file)
  const out = new Set([...text.matchAll(/Role::(\w+)/g)].map((m) => m[1]))
  for (const [, c] of text.matchAll(/\b([A-Z][A-Z_]{2,})\b/g)) {
    if (seen.has(c)) continue
    seen.add(c)
    const def = src.match(new RegExp(`const ${c}: RoleSet = ([^;]+);`))
    if (def) for (const r of rolesIn(file, def[1], seen)) out.add(r)
  }
  return out
}

function transitions() {
  const src = RULES_SRC('table.rs')
  const list = (s) => [...s.matchAll(/\b([A-Z]\w*)\b/g)].map((m) => m[1])
  const active = list(src.match(/const ACTIVE: &\[Status\] = &\[([^\]]*)\]/)[1])
  const pres = (t) => list((t.trim() === 'PLANNED_PRES' ? src.match(/const PLANNED_PRES: &\[Pre\] = &\[([\s\S]*?)\];/)[1] : t).replaceAll('P::', ''))
  const from = (t) => {
    if (t.includes('StatusSet::EMPTY')) return []
    const s = [...(t.includes('active()') ? active : []), ...[...t.matchAll(/set\(&\[([^\]]*)\]\)/g)].flatMap((m) => list(m[1])), ...[...t.matchAll(/\.with\((\w+)\)/g)].map((m) => m[1])]
    return s.map(kebabStatus)
  }
  const next = {}
  for (const [, f, body] of src.match(/pub fn next_stage[\s\S]*?\n\}/)[0].matchAll(/([A-Z]\w*) => &\[([\s\S]*?)\],\n/g)) next[kebabStatus(f)] = [...body.matchAll(/\((\w+), /g)].map((m) => kebabStatus(m[1]))
  const rows = [...src.matchAll(/row\(\s*RowId::(T\d+),\s*([\s\S]*?),\s*Target::(?:Fixed\((\w+)\)|NextStage),\s*(\w+(?: \| \w+)*),\s*&\[([^\]]*)\],\s*([\s\S]*?),\s*Inputs::/g)]
    .map(([, id, f, to, , actors, p]) => ({ id, from: from(f), to: to ? [kebabStatus(to)] : null, actors: list(actors), pres: pres(p) }))
  for (const r of rows) r.to ??= [...new Set(r.from.flatMap((s) => next[s] ?? []))]
  assert.equal(rows.length, 19)
  return { rows, next }
}

// Non-transition commands: the rule text that grants roles (`who`, Role names or RoleSet consts), optional `grants` when
// that text names no Role (an independence check), and the stage guard (`stage`, its Status names).
const GUARDS = {
  'expert add': { path: 'src/pernix/agents/pernix-foreman.src.md', who: /pernix expert add/, grants: ['FM'] },
  'expert edit': { path: 'src/pernix/agents/pernix-foreman.src.md', who: /pernix expert edit/, grants: ['FM'] },
  'doc upload': { file: 'docs.rs', who: /let author = [^\n]*/ },
  'doc submit': { file: 'docs.rs', who: /let author = [^\n]*/ },
  'doc approve <x> <x> --via verbal': { file: 'docs.rs', who: /\(false, true, Via::Verbal\) => Approver::Human/, grants: ['FM'] },
  'doc approve <x> <x> --via auto-approve': { file: 'docs.rs', who: /let fm = by\.roles\.contains\(Role::FM\);\s*if by\.roles\.contains\(Role::H\) \|\| \(fm && item\.auto_approve\.contains\(doc\)\)/ },
  'item note': { file: 'notes.rs', who: /C::AddNote \{[\s\S]*?Plan::Add \{/, grants: ['FM', 'AS', 'RV', 'QA'], none: /Role::/ },
  'item attach': { file: 'attachments.rs', who: /let _ = by;/, grants: ['FM'] },
  'item wait': { file: 'wait.rs', who: /C::Wait \{ \.\. \} => \(Action::Wait, Role::AS\)/ },
  'doc decide': { file: 'docs.rs', who: /allow\(by\.roles\.contains\(Role::AS\), by, Action::DecideDoc\)/ },
  'item request-changes': { file: 'notes.rs', who: /may_approve\(item, d, by, Action::RequestChanges\)/, grants: ['FM'] },
  'item ruling': { file: 'fields.rs', who: /C::RecordRuling \{ quote \} => \{\s*allow\(by, \w+/ },
  'item skips': { file: 'fields.rs', who: /human_only\(human, Action::SetSkips\)/, grants: ['H'] },
  'item qa': { file: 'fields.rs', who: /C::DeclareQa \{ needs \} => \{[\s\S]*?allow\(by, \w+/ },
  'spike accept': { file: 'spike.rs', who: /\(Action::AcceptSpike, RoleSet::of\(Role::\w+\)[^\n]*/ },
  'item auto-approve': { file: 'fields.rs', who: /C::SetAutoApprove \{[\s\S]*?human_only\(human/, grants: ['H'] },
  'item auto-merge': { file: 'fields.rs', who: /C::SetAutoMerge \{[\s\S]*?human_only\(human/, grants: ['H'] },
  'item dep add': { file: 'deps.rs', who: /fn actor_check[\s\S]*?by\.roles\.contains\(Role::\w+\)/ },
  'item dep rm': { file: 'deps.rs', who: /fn actor_check[\s\S]*?by\.roles\.contains\(Role::\w+\)/ },
  'item override': { file: 'transition.rs', who: /fn check_override[\s\S]*?by\.roles\.contains\(Role::\w+\)/ },
  'item start <x> --restart': { file: 'restart.rs', who: /!RESTART_BY\.intersects/, stage: /fn check_target[\s\S]*?matches!\(item\.status, ([^)]*)\)/ },
  'item branch': { file: 'assignment.rs', who: /C::RecordBranch \{ \.\. \} => [^\n]*/ },
  'item pushed': { file: 'assignment.rs', who: /C::RecordPush \{ \.\. \} => \([^)]*\)/ },
  'item dispatched': { file: 'assignment.rs', who: /fn check_dispatch[\s\S]*?allowed\(by, &\[[^\]]*\]/ },
  'item end': { file: 'assignment.rs', who: /C::EndAssignment \{ \.\. \} => [^\n]*/ },
  'item cleanup': { file: 'pr.rs', who: /C::RecordCleanup \{ \.\. \} => [^\n]*|fm_too && by\.roles\.contains\(Role::\w+\)/g },
  'pr ci': { file: 'pr.rs', who: /C::RecordCi \{ \.\. \} => [^\n]*/ },
  'pr merge': { file: 'pr.rs', who: /C::RequestMerge => \(Action::RequestMerge, Role::\w+, false\)|fm_too && by\.roles\.contains\(Role::\w+\)/g, stage: { file: 'table.rs', re: /pub fn live_pr\(item: &Item\)[^}]*item\.status == Status::(\w+)/ } },
  'pr verdict': { file: 'pr.rs', who: /C::RecordVerdict \{ \.\. \} => [^\n]*/, stage: { file: 'table.rs', re: /pub fn live_pr\(item: &Item\)[^}]*item\.status == Status::(\w+)/ } },
  'spec materialize': { file: 'dag.rs', who: /pub const DAG_BY: [^\n]*/, stage: /if item\.status != Status::(\w+) \{\s*return Err\(RuleError::WrongStage/ },
  'spec event <x> impl-done': { file: 'dag.rs', who: /pub const DAG_BY: [^\n]*/, stage: /if item\.status != Status::(\w+) \{\s*return Err\(RuleError::WrongStage/ },
  'spec event <x> verify-done': { file: 'dag.rs', who: /pub const DAG_BY: [^\n]*/, stage: /if item\.status != Status::(\w+) \{\s*return Err\(RuleError::WrongStage/ },
  'spec event <x> override': { file: 'dag.rs', who: /pub const OVERRIDE_BY: [^\n]*/, stage: /if item\.status != Status::(\w+) \{\s*return Err\(RuleError::WrongStage/ },
  'review record': { file: 'review.rs', who: /independent\(item, by, false, Action::RecordReview\)/, grants: ['RV', 'QA', 'FM'], stage: /\.filter\(\|_\| item\.status == Status::(\w+)\)/ },
  'qa run': { file: 'qa.rs', who: /independent\(item, by, true, Action::RecordRun\)/, grants: ['QA', 'FM'], stage: /let in_qa = item\.status == Status::(\w+);/ },
  'qa waive': { file: 'qa.rs', who: /C::WaiveCase \{[\s\S]*?let allowed = [^\n]*/, stage: /let in_qa = item\.status == Status::(\w+);/ },
  'thread open': { file: 'threads.rs', who: /C::OpenThread\(p\) => \{[\s\S]*?Plan::Open/, grants: ['FM', 'AS', 'RV', 'QA'], none: /Role::/ },
  'thread reply': { file: 'threads.rs', who: /C::Reply \{ thread, post \} => \{[\s\S]*?Plan::Reply/, grants: ['FM', 'AS', 'RV', 'QA'], none: /Role::/ },
  // The opener or H: the manual resolves only threads it opened ('foreman resolves only threads it opened').
  'thread resolve': { file: 'threads.rs', who: /!by\.roles\.contains\(Role::H\) && \(by\.aref\.is_none\(\) \|\| by\.aref != author\)/, grants: ['FM'] },
  // Project store (manuals-project-store DD10 role rows): `path` = source outside crates/pernix-rules, rolesIn skipped.
  'project ruling add': { file: 'project.rs', who: /C::AddRuling \{ \.\. \} => \(false, Action::AddRuling\),[\s\S]*?if !roles\.contains\(Role::FM\)/ },
  'project context add': { file: 'project.rs', who: /C::AddContext \{ \.\. \} \| C::RemoveContext \{ \.\. \} => \(false, Action::EditContext\),[\s\S]*?if !roles\.contains\(Role::FM\)/ },
  'project context rm': { file: 'project.rs', who: /C::AddContext \{ \.\. \} \| C::RemoveContext \{ \.\. \} => \(false, Action::EditContext\),[\s\S]*?if !roles\.contains\(Role::FM\)/ },
  'project charter edit': { file: 'project.rs', who: /C::SaveCharter \{ \.\. \} => \(true, Action::EditCharter\),[\s\S]*?if human_only && !roles\.contains\(Role::H\)/ },
  'project ruling retire': { file: 'project.rs', who: /C::RetireRuling \{ \.\. \} => \(true, Action::RetireRuling\),[\s\S]*?if human_only && !roles\.contains\(Role::H\)/ },
  'item role-agent': { file: 'role_agent.rs', who: /if !\(human \|\| by\.roles\.contains\(Role::FM\) \|\| below\)/ },
  'role start': { file: 'role_agent.rs', who: /if role != AgentRole::Coordinator && by\.roles\.contains\(Role::AS\)/ },
  'migrate': { path: 'crates/pernix-api/src/migrate.rs', who: /who\?\.human_only\(Action::Create\)/, grants: ['H'] },
  'pr grant-merge': { file: 'pr.rs', who: /C::GrantMerge => \(Action::GrantMerge, Role::\w+, true\)/ },
  'pr revoke-merge': { file: 'pr.rs', who: /C::RevokeMerge => \(Action::RevokeMerge, Role::\w+, true\)/ },
  'item edit': { file: 'fields.rs', who: /C::EditType \{ ty, size \} => \{\s*planning_only\(item, Field::Type\)\?;\s*allow\(by, \w+/ },
}
// Forms that change no item: local Orca and git work, reads, the daemon and the watch.
const NO_ITEM_RULE = ['daemon start', 'item list', 'item show', 'item notes', 'spec render', 'spec validate', 'spec status', 'watch', 'repo sync', 'worker dispose', 'worker sweep', 'worker rm-worktree',
  'message list', 'message show', 'message ask', 'message finish', 'limit', 'limit set', 'chat list', 'chat read', 'chat search', 'chat setup',
  'project show', 'project charter', 'project rulings', 'project context', 'project context show', 'project history', 'project pause', 'project resume',
  'expert show', 'expert draft']

const ROLE_TABLE = [
  // Foreman
  ['F', 'FM', 'item create --type <x> --size <x> --category <x> --title <x> --project <x> --repo <x> --description-file <x> --agent <x> --model <x>', 'new', 'draft'],
  ['F', 'FM', 'item edit <x> --priority <x> --quote ""', '-'],
  ['F', 'FM', 'item edit <x> --size <x> --category <x>', '-'],
  ['F', 'FM', 'item move <x> --to planned --quote ""', 'draft'],
  ['F', 'FM', 'item move <x> --to abandoned --reason "" --quote ""', 'planned'],
  // F5: a legacy pass on an older head; recording the push again opens a new round.
  ['F', 'FM', 'item pushed <x> <x>', 'code-review'],
  // Reboot: links a resumed or new coordinator, whose terminal becomes the assignee.
  ['FR', 'FM', 'item dispatched <x> --dispatch <x> --task <x> --worktree <x> --handle <x> --agent <x> --model <x>', 'code-review'],
  ['F', 'FM', 'item dep add <x> <x> --until', 'draft'],
  ['F', 'FM', 'item dep rm <x> <x>', 'in-progress'],
  ['F', 'FM', 'item start <x>', 'planned', 'specifying'],
  ['F', 'FM', 'item start <x> --human --quote ""', 'planned', 'in-progress'],
  ['F', 'FM', 'item start <x> --restart --cause ""', 'in-progress'],
  ['F', 'FM', 'item ruling <x> --quote ""', 'specifying'],
  ['F', 'FM', 'doc approve <x> <x> --via auto-approve', 'specifying'],
  ['F', 'FM', 'doc approve <x> <x> --via verbal --quote ""', 'specifying'],
  ['F', 'FM', 'item note <x> <x> --lines <x> --body-file <x>', 'specifying'],
  ['F', 'FM', 'item request-changes <x> <x>', 'specifying'],
  // Images of a foreman message.
  ['F', 'FM', 'item attach <x> <x>', '-'],
  ['F', 'FM', 'item override <x> --reason ""', 'code-review'],
  ['F', 'FM', 'spec event <x> override --coord <x> --reason ""', 'in-progress'],
  ['F', 'FM', 'pr verdict <x> <x>', 'pr'],
  ['F', 'FM', 'pr merge <x>', 'pr'],
  ['F', 'FM', 'item cleanup <x> --fate <x>', 'pr'],
  ['F', 'FM', 'item end <x> --reason done', 'pr'],
  ['F', 'FM', 'item move <x> --to done', 'pr'],
  // T19: closed without a PR, on the human's word (in-progress allowed; the coordinator is refused).
  ['F', 'FM', 'item move <x> --to done --reason "" --quote ""', 'in-progress'],
  ['F', 'FM', 'item move <x> --to pr --pr <x>', 'qa'],
  ['F', 'FM', 'item move <x> --to in-progress --reason ""', 'pr'],
  ['F', '!FM', 'item skips', 'planned'],
  ['F', 'FM', 'item qa <x> <x>', 'planned'],
  ['F', 'FM', 'thread open <x> --title <x> --body-file <x>', 'planned'],
  // Human-owned Task (G3): Draft plus a --needs-reply thread; `item start --human` waits for the quoted move to Planned.
  ['F', 'FM', 'thread open <x> --title <x> --body-file <x> --needs-reply --key <x>', 'draft'],
  ['F', '!FM', 'item start <x> --human', 'draft', 'in-progress'],
  ['F', 'FM', 'thread reply <x> <x> --body-file <x> --no-reply --key <x>', 'planned'],
  ['F', 'FM', 'thread resolve <x> <x>', 'planned'],
  // Named under Never: the rules refuse the foreman.
  ['F', '!FM', 'item auto-approve', 'planned'],
  ['F', '!FM', 'item auto-merge', 'planned'],
  // Project store and human-only list (manuals-project-store R10.4); `-`: no stage guard.
  ['F', 'FM', 'project ruling add --project <x> --quote ""', '-'],
  ['F', 'FM', 'project context add', '-'],
  ['F', 'FM', 'project context rm', '-'],
  ['F', 'FM', 'expert add <x> --about "" --persona-file <x> --reason ""', '-'],
  ['F', 'FM', 'expert edit <x> --name <x>', '-'],
  ['F', '!FM', 'project charter edit', '-'],
  ['F', '!FM', 'project ruling retire', '-'],
  ['F', '!FM', 'migrate', '-'],
  ['F', '!FM', 'pr grant-merge', '-'],
  ['F', '!FM', 'pr revoke-merge', '-'],
  ['F', 'FM', 'item edit <x> --type <x>', '-'],
  // Any role's agent on an item (it_59e90fcbf6).
  ['F', 'FM', 'item role-agent', '-'],
  // Spikes (P119 R2.2): FM or H accepts.
  ['F', 'FM', 'spike accept <x>', 'in-progress'],
  // Coordinator
  // Named under Never: the project store refuses the assignee (manuals-project-store R10.4).
  ['C', '!AS', 'project ruling add', '-'],
  ['C', '!AS', 'project context add', '-'],
  ['C', '!AS', 'project context rm', '-'],
  ['C', 'AS', 'role start <x> <x> --spec-file <x>', '-'],
  ['C', 'AS', 'role start <x> qa --spec-file <x>', '-'],
  ['C', 'AS', 'doc upload <x> <x> <x>', 'specifying'],
  ['C', 'AS', 'doc submit <x> <x>', 'specifying'],
  ['C', 'AS', 'doc upload <x> test-cases <x>', 'in-progress'],
  ['C', 'AS', 'doc submit <x> test-cases', 'qa'],
  // R4-2: on a Spec with QA, tasks are submitted after test-cases is approved.
  ['C', 'AS', 'doc submit <x> tasks', 'specifying'],
  ['C', 'AS', 'doc decide <x> <x> --fits', 'specifying'],
  ['C', 'AS', 'item wait <x> --for', 'in-progress'],
  ['C', 'AS', 'item move <x> --to in-progress', 'specifying'],
  ['C', 'AS', 'spec materialize <x>', 'in-progress'],
  ['C', 'AS', 'spec event <x> impl-done --coord <x> --sha <x>', 'in-progress'],
  ['C', 'AS', 'spec event <x> verify-done', 'in-progress'],
  ['C', 'AS', 'item branch <x> <x>', 'in-progress'],
  ['C', 'AS', 'item pushed <x> <x>', 'in-progress'],
  ['C', 'AS', 'item pushed <x> <x>', 'pr'],
  ['C', 'AS', 'item move <x> --to code-review', 'in-progress'],
  ['C', 'AS', 'pr merge <x>', 'pr'],
  // R2-11: the assignee moves QA to PR when the QA runner is gone (table.rs T12).
  ['C', 'AS', 'item move <x> --to pr --pr <x>', 'qa'],
  ['C', 'AS', 'thread open <x> --title <x> --body-file <x> --needs-reply --key <x>', 'in-progress'],
  ['C', 'AS', 'thread reply <x> <x> --body-file <x> --no-reply --key <x>', 'in-progress'],
  // Code Review agent brief
  ['C', 'RV', 'review record <x> <x> --verdict <x> --head <x> --findings <x>', 'code-review'],
  // R4-9: after a passed round on the head the assignee moves Code Review on (table.rs T9).
  ['C', 'AS', 'item move <x> --to qa', 'code-review'],
  ['C', 'AS', 'item move <x> --to pr --pr <x>', 'code-review'],
  ['C', 'RV', 'item move <x> --to in-progress', 'code-review'],
  // QA runner brief: the run, waivers and the move
  ['C', 'QA', 'qa run', 'qa'],
  ['C', 'QA', 'qa waive', 'qa'],
  ['C', 'QA', 'item move <x> --to pr --pr <x>', 'qa'],
  ['C', 'QA', 'item move <x> --to in-progress', 'qa'],
]

const formKey = (cmd) => {
  const words = cmd.split(/\s+/).filter(Boolean)
  const f = formOf(words)?.join(' ')
  if (!f) return undefined
  const lead = f.startsWith('spec event') ? `spec event <x> ${f.split(' ')[2]}` : f
  if (f === 'doc approve') return `${lead} <x> <x> --via ${cmd.match(/--via (\S+)/)?.[1]}`
  if (f === 'item start' && words.includes('--restart')) return 'item start <x> --restart'
  return lead
}

test('role table: each command allowed for its role and status', () => {
  const { rows } = transitions()
  for (const [m, role, cmd, at, startTo] of ROLE_TABLE) {
    const label = `${m} ${role} pernix ${cmd} @${at}`
    assert.ok(pernixCommands(MANUALS[m]).some((c) => c.startsWith(cmd)), `${label}: not in the manual`)
    const key = formKey(cmd)
    const move = key === 'item move' || key === 'item create' || key === 'item start'
    if (move) {
      const to = startTo ?? cmd.match(/--(?:to|status) (\S+)/)[1]
      const from = at === 'new' ? [] : [at]
      const match = (r) => (from.length === 0 ? r.from.length === 0 : r.from.includes(at)) && r.to.includes(to)
      if (role.startsWith('!')) {
        // Refused: no row lets the role make this move, a RuleError the CLI exits 10 on.
        assert.ok(!rows.some((r) => match(r) && r.actors.includes(role.slice(1))), `${label}: a row allows ${role.slice(1)}`)
        assert.match(read('crates/pernix-cli/src/exit.rs'), /ErrorKind::Rule => 10,/)
        continue
      }
      const row = rows.find(match)
      assert.ok(row, `${label}: no transition ${at} -> ${to}`)
      assert.ok(row.actors.includes(role), `${label}: ${row.id} allows ${row.actors.join('|')}`)
      const need = { HumanQuote: '--quote', AgentSet: '--agent', ModelSet: '--model', Reason: '--reason', SupersededBy: '--superseded-by' }
      for (const p of row.pres) if (need[p] && (at === 'new' || p === 'HumanQuote' || p === 'Reason')) assert.ok(cmd.includes(need[p]), `${label}: ${row.id} needs ${need[p]} (${p})`)
      if (to === 'pr') assert.ok(cmd.includes('--pr '), `${label}: a move to pr needs --pr (PrRef)`)
      continue
    }
    const g = GUARDS[key]
    assert.ok(g, `${label}: no guard for ${key}`)
    const src = g.path ? read(g.path) : RULES_SRC(g.file)
    const hits = [...src.matchAll(new RegExp(g.who.source, 'g'))].map((x) => x[0])
    assert.ok(hits.length > 0, `${label}: rule text ${g.who} not in ${g.path ?? g.file}`)
    if (g.none) for (const h of hits) assert.ok(!g.none.test(h), `${label}: ${g.file} now checks a role: ${h}`)
    const granted = new Set([...(g.grants ?? []), ...(g.path ? [] : hits.flatMap((h) => [...rolesIn(g.file, h)]))])
    if (role.startsWith('!')) assert.ok(!granted.has(role.slice(1)), `${label}: ${g.file} allows ${role.slice(1)}`)
    else assert.ok(granted.has(role), `${label}: ${g.file} allows ${[...granted].join('|')}`)
    if (g.stage) {
      const s = g.stage.re ? RULES_SRC(g.stage.file).match(g.stage.re) : src.match(g.stage)
      assert.ok(s, `${label}: stage guard not found`)
      const allowed = [...s[1].matchAll(/Status::(\w+)|^(\w+)$/g)].map((x) => kebabStatus(x[1] ?? x[2]))
      assert.ok(allowed.includes(at), `${label}: runs only in ${allowed.join('|')}`)
    }
  }
})

test('human-owned task starts only after the quoted move to planned', () => {
  const move = 'pernix item move <id> --to planned --quote "<verbatim>"'
  const bullets = F.split(/\n(?=- |\d+\. |\n)/).filter((b) => b.includes('pernix item start <id> --human'))
  assert.ok(bullets.length > 0)
  for (const b of bullets) {
    const at = b.indexOf(move)
    assert.ok(at >= 0 && at < b.indexOf('pernix item start <id> --human'), `--human start before the quoted move: ${b}`)
  }
  has(section(F, 'Reaching the human'), 'a Draft Task ([Board state](#board-state), Create)', '--needs-reply --key <k>', 'after the human answered in that thread')
})

test('role table covers every state-changing command', () => {
  let n = 0
  for (const [m, md] of [['F', F], ['C', C], ['R', R]]) {
    for (const cmd of pernixCommands(md)) {
      const key = formKey(cmd)
      if (!key || NO_ITEM_RULE.includes(key)) continue
      const mine = ROLE_TABLE.filter((r) => r[0] === (m === 'R' ? 'C' : m))
      assert.ok(mine.some(([, , c]) => cmd.startsWith(c) || c.startsWith(cmd)), `${m}: pernix ${cmd} has no role table row`)
      n++
    }
  }
  assert.ok(n > 40)
})

// PR #37: the recorder's merged line, read from the engine source.
const KIND_RS = read('crates/pernix-engine/src/kind.rs')
const MERGED_KIND = KIND_RS.match(/Op::Merged\(_\)[^=]*?=> K::(\w+)/)[1].replace(/([a-z])([A-Z])/g, '$1-$2').toLowerCase()
const MERGED_SUMMARY = `${KIND_RS.match(/Op::Merged\(sha\) => write!\(out, "([^"{]*)\{:\.7\}"/)[1]}<sha7>`
const prRule = (md) => section(md, 'Watch lines').match(new RegExp(`^- \`${MERGED_KIND}\`.*$`, 'm'))?.[0] ?? ''

test('merged signal matches the recorder', () => {
  assert.equal(MERGED_KIND, 'pr')
  assert.equal(MERGED_SUMMARY, 'merged at <sha7>')
  for (const md of [F, C]) has(prRule(md), `\`${MERGED_SUMMARY}\``, '`by=system`')
  has(read('docs/architecture/ci-recorder.md'), `by=system <title>: ${MERGED_SUMMARY}`)
})

test('merged line runs the final sequence, nothing moves to done by itself', () => {
  has(prRule(F), `\`${MERGED_SUMMARY}\``, "C's final `worker_done`", 'Only it and the start sweep move it to Done.')
  assert.ok(!prRule(F).includes('Nothing else moves the item to Done'))
  has(prRule(C), '`## Closeout` step 10')
  has(section(C, 'Closeout'), 'The foreman then ends your assignment, removes your worktree, records the cleanup and moves the item to Done')
})

test('PR closed without merge: nothing recorded, the human is asked', () => {
  has(section(F, 'PR verdict'), 'A PR closed without merge: the watch prints the `pr` line `pr closed unmerged` and the item stays in Pr.',
    'Reply on the item\'s open topic thread asking the human what to do', 'On the human\'s word, close it: `pernix item move <id> --to done --reason "<reason>" --quote "<verbatim>"`.')
})

test('until merge gates the merge, not the start', () => {
  for (const s of [section(F, 'Board state'), section(F, 'Spec sizing and breakdown')]) assert.doesNotMatch(s, /start condition[^\n]*merge/)
  has(section(F, 'Spec sizing and breakdown'), '`--until merge` gates only the item\'s own merge, not its start', 'an open `--until merge` edge does not block the start')
})

// ---- manuals-project-store (F)

const PROJECT_DATA = () => section(F, 'Project data')

test('foreman reads project data per item', () => {
  inOrder(F, '## Board state', '## Project data', '## Spec sizing and breakdown')
  has(PROJECT_DATA(), "the `pernix` skill, Project", "`<key>` = the item's `project` in `pernix item show <id> --json`", 'never from memory', 'no doorbell',
    'Doc gate, PR verdict, start, thread decision, answer to C: `pernix project rulings --project <key> --json`', '`pernix project charter --project <key>`', '`pernix project context --project <key>`',
    '`pernix project rulings --project <key> --json` and `pernix project show --project <key> --json`',
    "`repos` 0 or a non-empty `unreadable` -> project data unknown: say so in any verdict and once on the item's thread")
})

test('unknown project data holds Auto gates', () => {
  // N4, foreman msg_58cd3011ca57: no Auto Approve approval or Auto Merge merge while unknown.
  has(PROJECT_DATA(), 'no Auto Approve approval, no Auto Merge merge (an unread ruling may forbid it): leave the gate waiting, read again on the next wake.',
    'A human approval or merge grant is unaffected.')
  has(section(F, 'Gates'), '- Project data unknown -> no auto-approve ([Project data](#project-data)).')
  has(section(F, 'PR verdict'), '- Project data unknown -> no merge on `autoMerge` ([Project data](#project-data)).')
})

test('no manual says a project read exits 18', () => {
  // project_view (pernix-engine project.rs) answers a known project with exit 0; exit 18 comes only from writes.
  for (const md of [...Object.values(MANUALS), read('pernix/skills/pernix/SKILL.md')]) {
    for (const l of md.split('\n').filter((l) => /\b[Ee]xit 18\b/.test(l) && /pernix project/.test(l))) assert.match(l, /pernix project (?:ruling add|context add|context rm)/, l)
  }
})

test('gates read against project rulings and charter', () => {
  has(section(F, 'Gates'), "read the doc against the item's description, earlier approved docs, the item's rulings, the active project rulings and the charter")
})

test('standing human ruling defined', () => {
  for (const md of [F, C]) has(section(md, 'Reaching the human'), "or a reversal of a standing human ruling (an active project ruling or a ruling in the item's history).\n" + PRODUCT_CHANGE)
})

test('charter conflict goes to the human', () => {
  has(PROJECT_DATA(), '- Charter conflict shown in `pernix project show --project <key>` -> a thread to the human. Never resolve it.')
})

test('rulings recorded by scope', () => {
  has(section(F, 'Watch lines').match(/^- `thread-open`.*$/m)[0], 'a decision -> `pernix item ruling <id> --quote "<verbatim>"`, or [Project data](#project-data) when it outlasts the item; act on it')
  has(PROJECT_DATA(), 'Ruling that outlasts items: `pernix project ruling add --project <key> --quote "<verbatim>" --key <k>`', "`--item <id>` when given on that item's thread, none in a human-started turn",
    'Already active -> skip.', 'Contradicts an active one -> record it, quote the old one on the topic thread, ask the human whether to retire it, act on neither point until answered.')
  // DD5: `--quote` follows `--project` on every ruling add (role table prefix match).
  for (const cmd of pernixCommands(F).filter((c) => c.startsWith('project ruling add'))) assert.ok(cmd.startsWith('project ruling add --project <x> --quote ""'), cmd)
})

test('context add and rm', () => {
  has(PROJECT_DATA(), '`pernix project context add`', '`pernix project context rm`')
})

test('foreman.md holds only the run id', () => {
  const board = section(F, 'Board state')
  const block = board.match(/^ *```markdown\n([\s\S]*?)^ *```$/m)[1]
  assert.equal(block.replace(/^ +/gm, ''), '# Pernix foreman\nforeman run: <run id>\n')
  has(board, 'Nothing else: no charter, ruling, item, spawn or plan state.')
  assert.doesNotMatch(board, /charter: <|## Standing rulings/)
  for (const step of ['3. ', '4. ']) has(section(F, 'First action').split('\n').find((l) => l.startsWith(step)), '`.pernix-foreman/foreman.md` (keep its other lines)')
})

test('legacy foreman.md lines copied once, never edited', () => {
  const legacy = PROJECT_DATA().slice(PROJECT_DATA().indexOf('- Legacy'))
  inOrder(legacy, '`charter: <path>`', '## Standing rulings', 'never edit or delete them', 'counts as active', '`pernix item list --json`', 'several -> ask the human on one `--needs-reply` thread', 'none -> nothing this wake',
    'rulings --project <key> --all --json', 'active or retired -> copied, skip', '--given <date>T00:00:00Z', 'no date -> no `--given`', 'original date unknown', '`charter:` line', 'save that file as the charter')
  // DD4 gate condition: compare after trimming outer whitespace; add the trimmed text.
  has(legacy, 'Trim outer whitespace of the quote and of each `quote` in `pernix project rulings --project <key> --all --json`, then compare', 'add the trimmed text, inside unchanged')
  for (const [name, re] of [['First action', /^2\. .*$/m], ['Resume', /^ {2}2\. .*$/m]]) has(section(name === 'Resume' ? FR : F, name).match(re)[0], 'Legacy lines: [Project data](#project-data).')
})

const HUMAN_ONLY = ['pernix project charter edit', 'pernix project ruling retire', 'pernix migrate', 'pernix pr grant-merge', 'pernix pr revoke-merge', 'pernix item auto-approve', 'pernix item auto-merge', 'pernix item skips']

test('human-only actions listed and never run', () => {
  const bullet = section(F, 'Reaching the human').match(/^- Human only, never run them: .*$/m)[0]
  has(bullet, '`orca repo add`', 'a restart', 'a Windows run', ...HUMAN_ONLY.slice(0, 5).map((c) => `\`${c}\``), 'the [Gates](#gates) Auto Approve, Auto Merge and skips commands', 'upgrading `pernix` and `pernixd`')
  has(section(F, 'Reaching the human'), 'For a human-only action, also open')
  const S = read('pernix/skills/pernix/SKILL.md')
  for (const [k, md] of Object.entries({ F, C, S })) {
    for (const l of md.split('\n').filter((x) => HUMAN_ONLY.some((c) => new RegExp(`${c}(?![\\w-])`).test(x)))) assert.match(l, /\bNever\b|human only/i, `${k}: ${l}`)
  }
})

test('agents never run gh pr merge (R8.1, R8.10)', () => {
  const S = read('pernix/skills/pernix/SKILL.md')
  for (const [k, md] of Object.entries({ ...MANUALS, S })) {
    for (const l of md.split('\n').filter((x) => x.includes('gh pr merge'))) assert.equal(l, '- Never run `gh pr merge`: the daemon merges.', `${k}: ${l}`)
  }
  for (const md of [F, C, S]) has(section(md, 'Never'), '- Never run `gh pr merge`: the daemon merges.')
  has(section(C, 'Closeout').match(/^9\. .*$/m)[0], '`approved` -> `pernix pr merge <id>`, end the turn', 'the merge arrives as a `pr` line', 'An `attention` line with `merge-refused`')
  has(section(F, 'PR verdict'), 'C gone -> run `pernix pr merge <id>` yourself.', '`merge left to the human`', 'once project data is known, run `pernix pr merge <id>` yourself')
  has(section(read('pernix/skills/pernix/SKILL.md'), 'Gates'), '`pernix pr merge <id>`')
})

test('auto values read only from item json', () => {
  for (const [k, md] of Object.entries(MANUALS)) {
    for (const name of md.split(/^(?=## )/m)) {
      for (const l of name.split('\n').filter((x) => /autoApprove|autoMerge/.test(x))) {
        assert.ok(l.includes('pernix item show <id> --json') || name.includes('pernix item show <id> --json'), `${k}: ${l}`)
        assert.ok(!l.includes('pernix item list'), `${k}: ${l}`)
      }
    }
  }
})

test('create and retype refusals stated', () => {
  // Size ruling O4: the rule text is in the pernix skill, Items; F keeps one trigger + pointer line per rule.
  const board = section(F, 'Board state')
  has(board, "- Never pass `--auto-approve` or `--auto-merge` to `pernix item create`: exit 10, the `pernix` skill, Items; name the asked value on the new item's thread.",
    '- `pernix item edit <id> --type <task|spike>` exit 10 naming `SetAutoApprove`: the `pernix` skill, Items.')
  const items = read('pernix/skills/pernix/SKILL.md').match(/^## Items\n([\s\S]*?)^## /m)[1]
  has(items, "Never pass `--auto-approve` or `--auto-merge` to an item create: exit 10, only the human sets them. Asked for one, create without it and ask the human on the new item's thread.")
  // DD6, R9.5, from fields.rs EditType: any own Auto Approve value; Auto Merge is carried; Task or Spike -> Spec never refused that way.
  has(items, '- On a Spec with any own Auto Approve value, `pernix item edit <id> --type <task|spike>` exits 10 naming `SetAutoApprove`: the human set it.',
    "Keep the type, tell the human on the item's thread, wait. Task or Spike to Spec is never refused that way.")
  has(read('crates/pernix-rules/src/fields.rs'), 'item.ty == ItemType::Spec\n                && *ty != ItemType::Spec\n                && item.auto_approve.is_some()\n')
})

test('pending doc picked up by the start sweep', () => {
  inOrder(section(F, 'Starting items'), 'The sweep also takes entries with a `waiting-foreman` flag and a `pending-review` gate: `pernix item show <id> --json`, each pending doc now in `autoApprove` -> [Gates](#gates).',
    'Run the start sweep on `created` and `status` lines')
})

test('pernix and pernixd upgraded together', () => {
  has(section(F, 'Reaching the human'), '- `pernix item list --json` or any `pernix` command exit 4, except `pernix worker dispose` and `pernix worker rm-worktree` (live dispatch, [C traffic](#c-traffic)): the `pernix` skill, Exit codes; a thread asking the human to upgrade `pernix` and `pernixd` together. No retry, no install.')
  has(read('pernix/skills/pernix/SKILL.md'), '| 4 | protocol | CLI and daemon protocols differ: upgrade `pernix` and `pernixd` together; stop and report. `pernix worker dispose` and `pernix worker rm-worktree`: a live dispatch |')
  const lines = F.split('\n').filter((l) => /upgrad/i.test(l))
  assert.ok(lines.length >= 2)
  has(F, '- A line that starts `pernix upgrade:`: new rules, follow them from now on.')
})

// ---- manuals-project-store (C)

// DD7.
const GOAL_LINE = 'End every `--goal` with `Doc approval lives on the board: never set the frontmatter status to approved yourself. Read the active project rulings first: pernix project rulings --project <key> --json`, then `Read the item and its rulings: pernix item show <id> --json`.'
const C_NEVER_STORE = '- Never run `pernix project ruling add`, `pernix project context add` or `pernix project context rm`: you write nothing to the project store.'

test('coordinator reads rulings and charter', () => {
  const start = section(C, 'Start')
  inOrder(start, 'pernix item show <id> --json', 'pernix project rulings --project <key> --json', 'pernix project charter --project <key>', 'pernix project show --project <key> --json')
  has(start, 'Read them again before each review: project changes ring no doorbell.')
  has(section(C, 'Spec phases'), "against the goal, the approved docs, the item's rulings, the active project rulings and the charter")
  // N3, foreman msg_58cd3011ca57.
  has(section(C, 'Spec phases'), 'Project rulings unknown (`repos` 0 or a non-empty `unreadable`) -> say so in your review note.')
})

test('author goal names the item and the project rulings', () => {
  has(section(C, 'Spec phases'), GOAL_LINE)
})

test('cap ruling from the project or the item', () => {
  has(section(C, 'Hard rules'), 'A human ruling on the item (history in `pernix item show <id> --json`) or an active project ruling wins.')
})

test('coordinator writes nothing to the project store', () => {
  has(section(C, 'Never'), C_NEVER_STORE)
  for (const md of [C, R]) {
    for (const l of md.split('\n').filter((x) => /project (ruling add|context add|context rm)/.test(x))) assert.equal(l, C_NEVER_STORE)
  }
  has(section(C, 'Foreman'), 'a human ruling you learn of')
})

test('dag override by foreman or human', () => {
  has(section(C, 'Watch lines').match(/^- `dag`.*$/m)[0], 'by the foreman or the human')
})

// R3-4: code review raises no finding against approved docs; a doc problem is a doc revision.
test('approved docs out of review scope', () => {
  for (const t of TREES) has(section(read(`${t}/SKILL.md`), 'Closeout'), 'The brief also says: approved docs are out of scope, so a problem in one is no finding; the reviewer names it in its `worker_done` and you take it as a doc revision.')
  for (const hook of ['pernix/hooks/bin/no-hand-edits.sh', 'pernix/agy/hooks/bin/no-hand-edits.sh']) assert.doesNotMatch(read(hook), /pending-review|status flip/)
})

// R5-6: the coordinator states its plugin version and the CLI it needs, checks it first and
// loads skills by name, never from the plugin cache.
test('coordinator states its version and checks pernix --version first', () => {
  const cli = read('src/pernix/bin/manifest.txt').match(/^version (\S+)$/m)[1]
  for (const t of TREES) {
    const c = body(read(`${t}/SKILL.md`))
    has(c, `Plugin ${VERSION}. Requires pernix ${cli}.`)
    const load = section(c, 'Load first')
    assert.ok(load.trimStart().startsWith(`- Run \`pernix --version\` first. It prints a version older than ${cli} -> stop: ask the foreman`), t)
    // F3: bootstrap keeps a newer CLI; only an older one stops.
    has(load, 'do nothing else until the answer. Equal or newer -> continue.')
    assert.ok(!load.includes('version other than'), t)
    has(load, 'Never search or read the plugin cache')
  }
})

// R5-4, R5-5: questions only through orchestration ask; the reviewer records, C never does.
test('questions through ask; reviewer records, C disposes after the verdict', () => {
  const hard = section(C, 'Hard rules')
  has(hard, '6. Every question you ask goes through `orca orchestration ask`', 'never terminal text only')
  has(hard, '7. The reviewer records its own verdict before its `worker_done`. You never run `pernix review record`.', 'dispose only once its round shows the verdict')
  has(section(C, 'Closeout'), 'a legacy round: you, never the reviewer, run `pernix item pushed <id> <sha>`')
})

// R8-1: the Task QA step keys on `qa.phase`, which reads `skipped` when QA is declared no.
test('Task QA step keys on qa.phase skipped', () => {
  const task = section(C, 'Task')
  has(task, '5. QA declared yes (`qa.phase` not `skipped`, `pernix item show <id> --json`):')
})

// R9-1: the reviewer brief carries the rulings; a finding against one is invalid. A round of only
// invalid findings on an unchanged head reopens without rework: C moves on from In Progress (T7),
// C asks the foreman for both moves out of Code Review (T8 is RV, FM, H; coordinator ruling: no foreman manual line).
test('rulings bind the reviewer; an invalid round reopens on the same head', () => {
  for (const t of TREES) {
    const close = section(read(`${t}/SKILL.md`), 'Closeout')
    has(close, "Its brief quotes the item's and the active project rulings verbatim: a finding against a ruling is invalid.")
    inOrder(close, 'Every finding against a ruling, head unchanged -> no rework', 'In Progress -> `pernix item move <id> --to code-review` (next round, same head), then step 5',
      'still in Code Review -> ask the foreman for both moves, naming each finding and its ruling.')
  }
  assert.match(RULES_SRC('table.rs'), /RowId::T7,\s*set\(&\[InProgress\]\),\s*Target::NextStage,\s*SPEC_TASK,\s*&\[AS, FM, H\]/)
  assert.doesNotMatch(RULES_SRC('table.rs').match(/RowId::T7,[\s\S]*?row\(/)[0], /HeadChanged/)
  assert.match(RULES_SRC('table.rs'), /RowId::T8,\s*set\(&\[CodeReview\]\),\s*Target::Fixed\(InProgress\),\s*SPEC_TASK,\s*&\[RV, FM, H\]/)
})
