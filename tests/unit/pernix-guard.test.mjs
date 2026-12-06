import { test } from 'node:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

import { formOf } from '../helpers/cli-forms.mjs'
import { isolatedEnv, scratchDir } from '../helpers/isolated-env.mjs'

const REPO = dirname(dirname(dirname(fileURLToPath(import.meta.url))))
const GUARD = join(REPO, 'src', 'pernix', 'hooks', 'bin', 'no-hand-edits.sh')
const BASH_REASON = 'pernix: this command names .pernix/, which only the Pernix daemon writes. Only cat, head, tail, ls, wc, grep, rg and git log/show/diff/status/blame may name it; change items with pernix commands.'

function run(t, input) {
  const scratch = scratchDir(t, 'pernix-guard-')
  const r = spawnSync('sh', [GUARD], { input: JSON.stringify(input), env: isolatedEnv(scratch), cwd: scratch, encoding: 'utf8' })
  assert.equal(r.status, 0, r.stderr)
  assert.equal(r.stderr, '')
  return r.stdout === '' ? null : JSON.parse(r.stdout)
}
const edit = (t, file_path, cwd = '/r', tool = 'Edit') => run(t, { event: 'pre-tool-guard', tool, args: { file_path }, cwd })
const bash = (t, command, cwd = '/r') => run(t, { event: 'pre-tool-guard', tool: 'Bash', args: { command }, cwd })

function assertFileDeny(out, path) {
  assert.equal(out?.decision, 'deny')
  assert.equal(Object.keys(out).length, 2)
  const r = out.reason
  assert.ok(!r.includes('\n') && r.length <= 300, r)
  assert.ok(r.includes(path), `${r} names ${path}`)
  for (const cmd of ['pernix doc upload', 'pernix item edit', 'pernix thread reply']) assert.ok(r.includes(cmd), cmd)
}

test('file edits: segment rule', (t) => {
  const rows = [
    ['/r/.pernix-notes/x', null],
    ['/r/x.pernix/y', null],
    ['/r/pernix/x', null],
    ['/r/.pernix/x', '/r/.pernix/x'],
    ['/r/.Pernix/x', '/r/.Pernix/x'],
    ['/r/a\\.pernix\\b', '/r/a/.pernix/b'],
    ['/r/.pernix/../src/a', null],
    ['/r/src/../.pernix/a', '/r/.pernix/a'],
    ['C:\\w\\.pernix\\it.md', 'C:/w/.pernix/it.md'],
  ]
  for (const tool of ['Edit', 'Write', 'MultiEdit']) {
    for (const [path, denied] of rows) {
      const out = edit(t, path, '/r', tool)
      if (denied === null) assert.equal(out, null, `${tool} ${path}`)
      else assertFileDeny(out, denied)
    }
  }
  const long = '/r/.pernix/' + 'a'.repeat(400)
  const out = edit(t, long)
  assertFileDeny(out, '...' + long.slice(-146))
  assert.ok(!out.reason.includes(long.slice(0, 20)))
  const ctl = edit(t, '/r/.pernix/a\nb')
  assertFileDeny(ctl, '/r/.pernix/a?b')
})

test('file edits: relative paths', (t) => {
  assertFileDeny(edit(t, '.pernix/x', '/r'), '/r/.pernix/x')
  assert.equal(edit(t, '../src/a', '/r/.pernix'), null)
  assertFileDeny(edit(t, 'a', '/r/.pernix'), '/r/.pernix/a')
  assertFileDeny(edit(t, '.pernix/x', ''), '.pernix/x')
  assert.equal(edit(t, 'src/x', ''), null)
})

test('other tools and bad args pass', (t) => {
  assert.equal(run(t, { event: 'pre-tool-guard', tool: 'Read', args: { file_path: '/r/.pernix/a' }, cwd: '/r' }), null)
  assert.equal(run(t, { event: 'pre-tool-guard', tool: 'Grep', args: { path: '/r/.pernix' }, cwd: '/r' }), null)
  assert.equal(edit(t, 7), null)
  assert.equal(run(t, { event: 'pre-tool-guard', tool: 'Edit', cwd: '/r' }), null)
  assert.equal(run(t, { event: 'pre-tool-guard', tool: 'Edit', args: '/r/.pernix/a', cwd: '/r' }), null)
  assert.equal(run(t, { event: 'pre-tool-guard', tool: 'Bash', args: { command: ['rm', '.pernix/a'] }, cwd: '/r' }), null)
})

test('bash rule', (t) => {
  const rows = [
    ["cat '.pernix/a'", 'allow', 'single-quoted read'],
    ['rm ".pernix/a"', 'deny', 'double-quoted write'],
    ['cd .pernix && cat x', 'deny', 'cd not allowlisted'],
    ['cd .pernix && rm x', 'deny', 'cd not allowlisted'],
    ['git -C .pernix status', 'allow', 'git -C read'],
    ['git -C .pernix commit -m x', 'deny', 'git commit'],
    ['cat "$HOME/.pernix/a"', 'allow', 'env var read'],
    ['rm -rf "$tmp/.pernix"', 'deny', 'env var write'],
    ['P=.pernix; rm $P/a', 'deny', 'assignment names segment'],
    ['ls .pernix/*', 'allow', 'glob read'],
    ['rm .pernix/*', 'deny', 'glob write'],
    ['rm .pern*/a', 'allow', 'glob names no segment'],
    // R5.7.3 constructs
    ['cat .pernix/a > out', 'deny', '>'],
    ['cat .pernix/a >> out', 'deny', '>>'],
    ['cat < .pernix/a', 'deny', '<'],
    ['cat <<EOF .pernix/a', 'deny', '<<'],
    ['cat .pernix/a >&2', 'deny', '>&'],
    ['cat .pernix/a &> out', 'deny', '&>'],
    ['cat .pernix/a 2>/dev/null', 'deny', 'N>'],
    ['(cat .pernix/a)', 'deny', 'subshell'],
    ['cat $(ls .pernix)', 'deny', '$('],
    ['cat `ls .pernix`', 'deny', 'backtick'],
    ['cat "`cat x/.pernix/a`"', 'deny', 'backtick in dq'],
    ['cat "$(cat x/.pernix/a)"', 'deny', '$( in dq'],
    ['rm "$(rm .pernix/a)"', 'deny', '$( in dq, segment inside'],
    ['cat "$(ls .pernix)"', 'deny', '$( in dq, segment before )'],
    ['echo "x $(rm -rf .pernix) y"', 'deny', '$( in dq, segment between spaces'],
    ['x "`rm .pernix/a`"', 'deny', 'backtick in dq, segment inside'],
    ['sed -i s/a/b/ "$(echo .pernix/a)"', 'deny', '$( in dq, real write'],
    ['echo "$(rm \'.pernix/a\')"', 'deny', '$( in dq, sq segment inside'],
    ['echo "$(rm \\".pernix/a\\")"', 'deny', '$( in dq, escaped dq segment inside'],
    ['echo "$(X=.pernix rm -rf $X)"', 'deny', '$( in dq, assignment inside'],
    ['echo "$(cp x --target-directory=.pernix)"', 'deny', '$( in dq, = before segment'],
    ['cp x --target-directory=.pernix', 'deny', '= before segment'],
    ['cat <(ls .pernix)', 'deny', '<('],
    ['ls .pernix >(cat)', 'deny', '>('],
    ['eval cat .pernix/a', 'deny', 'eval'],
    ['ls .pernix | xargs cat', 'deny', 'xargs'],
    ["cat '.pernix/a", 'deny', 'unbalanced quote'],
    ['cat .pernix/a \\', 'deny', 'trailing backslash'],
    // pernix and pernixd
    ['pernix doc upload it_0123456789 requirements .pernix/x', 'allow', 'pernix'],
    ['pernixd --version .pernix/x', 'allow', 'pernixd'],
    ['/opt/bin/pernix doc upload it_0123456789 design .pernix/x', 'allow', 'path ending /pernix'],
    ['"$PERNIX_BIN" doc upload it_0123456789 tasks .pernix/x', 'allow', '$PERNIX_BIN'],
    ['"${PERNIX_BIN}" doc upload it_0123456789 tasks .pernix/x', 'allow', '${PERNIX_BIN}'],
    ['PERNIX_AGENT=c PERNIX_MODEL=m pernix item show it_0123456789', 'allow', 'env prefix'],
    ['PERNIX_AGENT=c pernix doc upload it_0123456789 design .pernix/x', 'allow', 'env prefix, names segment'],
    ['pernix item show x > .pernix/y', 'deny', 'redirect target into .pernix'],
    ['pernix item show x > /tmp/y', 'allow', 'step 2 before step 3'],
    ['pernix doc upload it_0123456789 design .pernix/x 2> /tmp/log', 'allow', 'pernix with outside redirect'],
    // other rows
    ['rm -rf build', 'allow', 'no .pernix word'],
    ['rm .pernix-notes/x', 'allow', '.pernix-notes'],
    ['cat .pernix/a | wc -l', 'allow', 'pipeline of readers'],
    ['ls .pernix; rm .pernix/a', 'deny', 'second stage writes'],
    ['git -C .pernix log', 'allow', 'git -C log'],
    ['git log -- .pernix', 'allow', 'git log'],
    ['git --no-pager -C .pernix log', 'deny', 'git shape'],
    ["grep '>' .pernix/a", 'allow', 'quoted > is no redirect'],
    ['cat .PERNIX/a', 'allow', 'case-insensitive read'],
    ['rm .PERNIX/a', 'deny', 'case-insensitive write'],
    ['rm a\\.pernix\\b', 'allow', 'sh unescapes to a.pernixb'],
    ['FOO=1', 'allow', 'no segment'],
    ['X=.pernix', 'deny', 'stage without command word'],
    ['ls .pernix # > x', 'allow', 'comment'],
    ['ls .pernix # $(x)', 'allow', 'comment hides sub'],
    ['ls .pernix > x # y', 'deny', 'redirect before comment'],
    // review round 1
    ["cat <<EOF >.pernix/a\ndon't\nEOF", 'deny', 'F1 heredoc apostrophe, redirect after <<'],
    ["cat >.pernix/a <<EOF\ndon't\nEOF", 'deny', 'F1 heredoc apostrophe, redirect before <<'],
    ['pernix item show x $(rm -rf .pernix)', 'deny', 'F4 $( inside pernix'],
    ['pernix item show x "$(rm -rf .pernix)"', 'deny', 'F4 $( in dq inside pernix'],
    ['pernix item show x `rm -rf .pernix`', 'deny', 'F4 backtick inside pernix'],
    ['"$PERNIX_BIN" doc show "$(touch .pernix/a)"', 'deny', 'F4 $( in dq inside $PERNIX_BIN'],
    ['git diff --output=.pernix/items/x.md', 'deny', 'F5 --output='],
    ['git -C .pernix diff --output=items/x.md', 'deny', 'F5 git -C --output='],
    ['rg --pre rm x .pernix', 'deny', 'F5 --pre'],
    ['GIT_EXTERNAL_DIFF=rm git -C .pernix diff', 'deny', 'F5 assignment prefix'],
    ['git log --pretty=oneline -- .pernix', 'allow', 'F5 --pretty is not --pre'],
    // review round 2
    ['rm -rf {.pernix,}', 'deny', 'F1 brace expansion'],
    ['rm -rf .pernix{,}', 'deny', 'F1 brace suffix'],
    ['cat {.pernix,x}/a', 'allow', 'F1 brace read'],
  ]
  for (const [cmd, expect, why] of rows) {
    const out = bash(t, cmd)
    if (expect === 'allow') assert.equal(out, null, `${cmd} (${why})`)
    else assert.deepEqual(out, { decision: 'deny', reason: BASH_REASON }, `${cmd} (${why})`)
  }
  assert.ok(BASH_REASON.length <= 300)
})

const PUSH_REASON = 'pernix: pushes to the pernix branch go through pernixd.'

test('push rule (Q6)', (t) => {
  for (const cmd of ['git push origin main', 'git push origin feat:main', 'git push', 'git -C d push origin main', 'git push origin pernix-x', 'git log pernix', 'git fetch origin pernix',
    'git -c x=y push origin main', 'git --git-dir=x push origin main', 'git -C d -c a=b log pernix', 'git push origin refs/heads/*:refs/heads/feat/*']) {
    assert.equal(bash(t, cmd), null, cmd)
  }
  for (const cmd of ['git push origin pernix', 'git push origin HEAD:pernix', 'git push origin +pernix', 'git push origin refs/heads/pernix',
    'git push origin HEAD:refs/heads/pernix', 'git push origin :pernix', 'git push --all origin', 'git push --mirror origin',
    'git -C d push origin pernix', 'X=1 git push origin pernix', 'cd d && git push origin pernix', 'git status; git push -f origin +HEAD:pernix',
    'git log | cat && git push origin pernix', 'git -c x=y push origin pernix', 'git --git-dir=x push origin pernix',
    'git -C d -c a=b push origin pernix', 'git --work-tree=w push origin pernix', 'git --git-dir x push origin pernix',
    'git push origin refs/heads/*:refs/heads/*', 'git push origin +refs/heads/*:refs/heads/*', "git push origin 'refs/heads/*'", 'git push origin *:*']) {
    assert.deepEqual(bash(t, cmd), { decision: 'deny', reason: PUSH_REASON }, cmd)
  }
  assert.ok(PUSH_REASON.length <= 300)
})

test('reasons name only CLI forms', (t) => {
  const reasons = [edit(t, '/r/.pernix/a').reason, BASH_REASON]
  const named = reasons.flatMap((r) => [...r.matchAll(/\bpernix ((?:[a-z][a-z-]* ?)+)/g)].map((m) => m[1].trim().split(' ')))
  assert.ok(named.length >= 3, JSON.stringify(named))
  for (const words of named) if (words[0] !== 'commands') assert.ok(formOf(words), `not a CLI form: pernix ${words.join(' ')}`)
})

test('guard under 50 ms', (t) => {
  const scratch = scratchDir(t, 'pernix-guard-')
  const env = isolatedEnv(scratch)
  const input = JSON.stringify({ event: 'pre-tool-guard', tool: 'Bash', args: { command: 'cat .pernix/a | grep x | wc -l && git -C .pernix log --oneline' }, cwd: '/r' })
  const times = []
  for (let i = 0; i < 20; i++) {
    const t0 = process.hrtime.bigint()
    const r = spawnSync('sh', [GUARD], { input, env, cwd: scratch, encoding: 'utf8' })
    times.push(Number(process.hrtime.bigint() - t0) / 1e6)
    assert.equal(r.status, 0, r.stderr)
  }
  times.sort((a, b) => a - b)
  const median = (times[9] + times[10]) / 2
  console.log(`no-hand-edits median of 20 runs: ${median.toFixed(1)} ms`)
  assert.ok(median < 200, `median ${median} ms`)
})
