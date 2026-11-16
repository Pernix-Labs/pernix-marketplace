import { test } from 'node:test'
import assert from 'node:assert/strict'

import {
  clampMonitorTimeout,
  createUtf8LineFramer,
  emitOpenCodeTools,
  escapeXmlText,
  formatMonitorNotification,
  MONITOR_DEFAULT_TIMEOUT_MS,
  MONITOR_MAX_TIMEOUT_MS,
} from '../../scripts/lib/opencode-tools.mjs'

test('monitor timeout defaults and clamps at 30 minutes', () => {
  assert.equal(clampMonitorTimeout(), MONITOR_DEFAULT_TIMEOUT_MS)
  assert.equal(clampMonitorTimeout(1_000), 1_000)
  assert.equal(clampMonitorTimeout(3_600_000), MONITOR_MAX_TIMEOUT_MS)
})

test('monitor notification escapes all XML text fields and keeps the warning envelope', () => {
  assert.equal(escapeXmlText(`<tag a="b">Tom & 'Sue'</tag>`), '&lt;tag a=&quot;b&quot;&gt;Tom &amp; &apos;Sue&apos;&lt;/tag&gt;')
  const message = formatMonitorNotification('id<&', `desc "<&'`, `output </event>&"'`)
  assert.match(message, /^<system-reminder>\n\[SYSTEM NOTIFICATION - NOT USER INPUT\]/)
  assert.match(message, /<task-id>id&lt;&amp;<\/task-id>/)
  assert.match(message, /<summary>Monitor event: "desc &quot;&lt;&amp;&apos;"<\/summary>/)
  assert.match(message, /<event>output &lt;\/event&gt;&amp;&quot;&apos;<\/event>/)
  assert.doesNotMatch(message, /<event>output <\/event>/)
})

test('UTF-8 line framing spans chunks, preserves blank lines, handles CRLF, and flushes a final fragment', () => {
  const lines = []
  const framer = createUtf8LineFramer((line) => lines.push(line))
  const bytes = Buffer.from('first\r\n\nemoji: \u{1f642}\nfinal')
  framer.write(bytes.subarray(0, 18))
  framer.write(bytes.subarray(18, 20))
  framer.write(bytes.subarray(20))
  framer.end()
  assert.deepEqual(lines, ['first', '', 'emoji: \u{1f642}', 'final'])
})

test('UTF-8 line framing replaces malformed input without throwing', () => {
  const lines = []
  const framer = createUtf8LineFramer((line) => lines.push(line))
  framer.write(Buffer.from([0x66, 0x80, 0x0a]))
  framer.end()
  assert.deepEqual(lines, ['f\ufffd'])
})

test('emitOpenCodeTools returns V2 setup and cleanup code without the plugin package', () => {
  assert.deepEqual(emitOpenCodeTools('p', []), { imports: [], fsImports: [], pathImports: [], needsSpawn: false, moduleCode: '', setupCode: '', cleanupCode: '' })
  const monitor = emitOpenCodeTools('p', ['monitor'])
  assert.deepEqual(Object.keys(monitor).sort(), ['cleanupCode', 'fsImports', 'imports', 'moduleCode', 'needsSpawn', 'pathImports', 'setupCode'])
  assert.ok(monitor.imports.every((line) => /from "node:[a-z_]+"$/.test(line)))
  assert.doesNotMatch(monitor.moduleCode + monitor.setupCode, /@opencode-ai\/plugin|pathToFileURL|tool\.schema/)
  assert.match(monitor.setupCode, /await ctx\.tool\.transform\(/)
  assert.equal(monitor.cleanupCode, '    await disposeMonitors()')
  assert.throws(() => emitOpenCodeTools('p', ['nope']), /unknown OpenCode tool "nope"/)
})
