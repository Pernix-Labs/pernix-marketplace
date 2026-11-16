import { test } from 'node:test'
import assert from 'node:assert/strict'

import { parseFrontmatter, parseListDocument, parseBool } from '../../scripts/lib/yaml.mjs'

test('parseFrontmatter returns entries and verbatim body', () => {
  const text = '---\nname: my-skill\ndescription: A skill: with colons\n---\n# Body\n\ntext\n'
  const fm = parseFrontmatter(text, 'f.md')
  assert.deepEqual(
    fm.entries.map((e) => [e.key, e.raw]),
    [
      ['name', 'my-skill'],
      ['description', 'A skill: with colons'],
    ],
  )
  assert.equal(fm.body, '# Body\n\ntext\n')
})

test('parseFrontmatter keeps raw scalar bytes for re-emission', () => {
  const raw = 'Deploy — fast, "quoted" bits: allowed'
  const fm = parseFrontmatter(`---\ndescription: ${raw}\n---\nbody`, 'f.md')
  assert.equal(fm.entries[0].raw, raw)
})

test('parseFrontmatter rejects missing opening marker', () => {
  assert.throws(() => parseFrontmatter('name: x\n', 'f.md'), /must start with/)
})

test('parseFrontmatter rejects unclosed frontmatter', () => {
  assert.throws(() => parseFrontmatter('---\nname: x\n', 'f.md'), /no closing/)
})

test('parseFrontmatter rejects blank lines inside frontmatter', () => {
  assert.throws(() => parseFrontmatter('---\nname: x\n\ndescription: y\n---\nb', 'f.md'), /blank line/)
})

test('parseFrontmatter rejects duplicate keys', () => {
  assert.throws(() => parseFrontmatter('---\nname: a\nname: b\n---\nb', 'f.md'), /duplicate/)
})

test('parseListDocument parses hooks.src.yaml entries', () => {
  const items = parseListDocument(
    '- id: block-rm\n  intent: pre-tool-guard\n  matcher: Bash\n- id: ctx\n  intent: startup-context\n',
    'h.yaml',
  )
  assert.equal(items.length, 2)
  assert.deepEqual(
    items[0].map((e) => [e.key, e.raw]),
    [
      ['id', 'block-rm'],
      ['intent', 'pre-tool-guard'],
      ['matcher', 'Bash'],
    ],
  )
  assert.equal(items[1].length, 2)
})

test('parseListDocument rejects duplicate keys within an item', () => {
  assert.throws(
    () => parseListDocument('- id: a\n  id: b\n', 'h.yaml'),
    /duplicate key 'id'/,
  )
})

test('parseListDocument rejects malformed lines', () => {
  assert.throws(() => parseListDocument('id: a\n', 'h.yaml'), /not a list item/)
  assert.throws(() => parseListDocument('- id\n', 'h.yaml'), /not a '- key: value' entry/)
})

test('parseBool accepts only true/false', () => {
  assert.equal(parseBool('true', 'f.md', 'k'), true)
  assert.equal(parseBool('false', 'f.md', 'k'), false)
  assert.throws(() => parseBool('yes', 'f.md', 'k'), /must be true or false/)
})
