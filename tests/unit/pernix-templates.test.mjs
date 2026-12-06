// pernix-coordinator spec doc templates (p119 R7.1-R7.6, Q5): required and dropped headings, read as text only.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const DIR = fileURLToPath(new URL('../../src/pernix/skills/pernix-coordinator/templates/', import.meta.url))
const read = (f) => readFileSync(join(DIR, f), 'utf8')
const headings = (md) => md.split('\n').filter((l) => /^#{1,6} /.test(l)).map((l) => l.replace(/^#+ /, ''))

const REQUIRED = {
  'requirements.md': ['Introduction', 'Facts', 'Goals', 'Non-goals', 'Requirements', 'Constraints', 'Open questions', 'Changelog'],
  'design.md': ['Overview', 'Code reuse', 'Components and interfaces', 'Data and wire changes', 'Error handling', 'Unit tests', 'Integration tests', 'Open questions', 'Changelog'],
  'tasks.md': ['All tasks', 'Tasks', 'Changelog'],
  'test-cases.md': ['Preconditions', 'Cases', 'Changelog'],
}
const DROPPED = [/user story/i, /alignment with product vision/i, /modular design principles/i, /task outline/i, /data models/i, /non-functional requirements/i]
// R7.4: the fixed NFR subsections became one constraints list.
const NFR = /^(performance|security|reliability|usability)$/i

test('template set is the four spec docs', () => {
  assert.deepEqual(readdirSync(DIR).sort(), Object.keys(REQUIRED).sort())
})

test('templates hold the kept headings and none of the dropped ones', () => {
  for (const [f, want] of Object.entries(REQUIRED)) {
    const md = read(f)
    const hs = headings(md)
    for (const h of want) assert.ok(hs.includes(h), `${f}: missing ## ${h}`)
    for (const re of DROPPED) assert.doesNotMatch(md, re, f)
    assert.ok(!hs.some((h) => NFR.test(h)), `${f}: NFR subsection`)
    assert.match(md, /^---\nstatus: draft\ncreatedAt: .+\nupdatedAt: .+\napprovedAt: null\n---\n/, `${f}: frontmatter`)
  }
})

test('every template states the fold-history rule (R7.2)', () => {
  for (const f of Object.keys(REQUIRED)) {
    const md = read(f)
    assert.ok(md.includes('a ruled open question collapses to one line (ruling + short reason)'), f)
    assert.ok(md.includes('A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.'), f)
  }
})

test('requirements: EARS criteria, R-ids, file:line facts, one constraints list with no none lines', () => {
  const md = read('requirements.md')
  assert.match(md, /WHEN .+ THEN .+ SHALL /)
  assert.match(md, /`R<n>\.<m>`/)
  assert.match(md, /`[\w/.]+:\d+`/)
  const constraints = md.split('## Constraints')[1].split('\n## ')[0]
  assert.doesNotMatch(constraints, /^###/m)
  assert.doesNotMatch(constraints, /^- *none\b/im)
})

test('design: end-to-end tests only when the item has no QA', () => {
  const md = read('design.md')
  assert.match(md.split('## End-to-end tests')[1].split('\n## ')[0], /Only when the item has no QA/)
})

test('tasks: All tasks once, before the first task, then the grammar', () => {
  const md = read('tasks.md')
  const lines = md.split('\n')
  const all = lines.indexOf('## All tasks')
  const first = lines.findIndex((l) => l.startsWith('- ['))
  assert.equal(lines.filter((l) => l === '## All tasks').length, 1)
  assert.ok(all > 0 && all < first)
  assert.match(md, /^- \[ \] 1 .+\n {2}- Files: .+\n {2}- Agent: .+\n {2}- Verify: .+/m)
  assert.match(md, /^ {2}- Deps: 1$/m)
  assert.match(md, /`Gate:` body line only where it differs/)
})

test('test-cases: TC ids with Covers lines, shared preconditions once, no restated criteria (R7.1)', () => {
  const md = read('test-cases.md')
  const cases = md.split('\n### ').slice(1)
  assert.ok(cases.length >= 2)
  for (const c of cases) {
    assert.match(c, /^TC\d+ /)
    assert.match(c, /\nCovers: R\d+\.\d+(-R\d+\.\d+)?\n/)
    assert.doesNotMatch(c, /SHALL/)
  }
  assert.equal(md.split('\n').filter((l) => l === '## Preconditions').length, 1)
  for (const rule of ['one case per user-visible flow', '`### TC<n> <title>`', '`Covers: R1.1-R1.3`', 'Shared preconditions once per file', 'Never restate acceptance-criteria text']) {
    assert.ok(md.includes(rule), rule)
  }
})
