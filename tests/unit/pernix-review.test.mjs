// pernix-review (plugin-skill R8, R4.4): reads the source and emitted trees as text only.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const REPO = fileURLToPath(new URL('../../', import.meta.url))
const read = (rel) => readFileSync(join(REPO, rel), 'utf8')
const SRC = 'src/pernix/skills/pernix-review'
const TREES = ['pernix/skills', 'pernix/opencode/skills', 'pernix/agy/skills']
const FORBIDDEN = /monitor|re-arm|rearm|arm a watch|arm the watch|run_in_background|persistent: true/i
const ORIGIN = 'Origin: developer-common 1.1.0 assisted-review, copied into Pernix as pernix-review.\n\n'
// design.md C3: developer-common 1.1.0 src/developer-common/skills/assisted-review/.
const C3 = {
  'SKILL.src.md': '59571fbff3e5943959e72713bf186ca789cc156cb277236667f54f3d1631fc3c',
  'SKILL.opencode.src.md': '10a0c6a9d87f8f191323aae75b75d7015bf4397422f447839f114ece9726eb27',
  'SKILL.agy.src.md': '42fa07dc87817d48da80c212d214acbf27644e12d7c1d0e950efc5a87e723535',
  'briefs.md': '7b4b0bc4c54d7ab757119133b378775dd8e2dabe04a28c433e2632dfb53e812d',
  'formats.md': '082af117b4241af04702af38c61220762745874922e902d895779857f3ced1c8',
}

function revert(name, text) {
  if (!name.startsWith('SKILL')) return text
  const h1 = '# Assisted review\n\n'
  assert.equal(text.split(h1 + ORIGIN).length, 2, `${name}: one origin line after the H1`)
  let out = text.replace(h1 + ORIGIN, h1)
  if (name === 'SKILL.src.md') {
    assert.ok(out.includes('\nname: pernix-review\n'), name)
    out = out.replace('\nname: pernix-review\n', '\nname: assisted-review\n')
  }
  return out
}

test('copies hash to developer-common 1.1.0 after reverting deviations', () => {
  assert.deepEqual(readdirSync(join(REPO, SRC)).sort(), Object.keys(C3).sort())
  for (const [name, sha] of Object.entries(C3)) {
    const sum = createHash('sha256').update(revert(name, read(`${SRC}/${name}`))).digest('hex')
    assert.equal(sum, sha, name)
  }
})

test('emitted with briefs and formats on all harnesses', () => {
  for (const tree of TREES) {
    const dir = `${tree}/pernix-review`
    assert.deepEqual(readdirSync(join(REPO, dir)).sort(), ['SKILL.md', 'briefs.md', 'formats.md'], dir)
    assert.match(read(`${dir}/SKILL.md`), /^---\nname: pernix-review\n/, dir)
    assert.ok(read(`${dir}/SKILL.md`).includes(ORIGIN), dir)
    for (const f of ['briefs.md', 'formats.md']) assert.equal(read(`${dir}/${f}`), read(`${SRC}/${f}`), `${dir}/${f}`)
  }
})

test('no assisted-review skill in the pernix tree', () => {
  for (const tree of TREES) assert.ok(!existsSync(join(REPO, tree, 'assisted-review')), tree)
})

test('pernix-review has no monitor or re-arm words', (t) => {
  // R4.4: a hit is an exemption to list at closeout, not a failure.
  for (const tree of TREES) {
    for (const f of readdirSync(join(REPO, tree, 'pernix-review'))) {
      const rel = `${tree}/pernix-review/${f}`
      for (const l of read(rel).split('\n').filter((x) => FORBIDDEN.test(x))) t.diagnostic(`exemption ${rel}: ${l}`)
    }
  }
})
