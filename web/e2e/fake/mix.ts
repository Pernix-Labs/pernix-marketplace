/** Daemon `crates/pernix-api/src/markdown.rs` test consts; `src/annotate/mix.test.ts` guards drift. */
import type { Rendered } from "../../src/api";

export const MIX_TODAY =
  '<div data-l="1-1">\n<h1>H</h1>\n</div>\n<div data-l="3-5">\n<p>para <em>em\nphasis</em> one\nline two</p>\n</div>\n<div data-l="7-9">\n<ul>\n<li>a\n<ul>\n<li>b</li>\n</ul>\n</li>\n<li><input disabled="" type="checkbox" checked=""/>\nc</li>\n</ul>\n</div>\n<div data-l="11-14"><table><thead><tr><th>x</th><th>y</th></tr></thead><tbody>\n<tr><td>1</td><td>2</td></tr>\n<tr><td>3</td><td>4</td></tr>\n</tbody></table>\n</div>\n<div data-l="16-19">\n<pre><code class="language-rust">fn a() {}\nlet b;\n</code></pre>\n</div>\n<div data-l="21-40">\n<blockquote>\n<p>q1\nq2</p>\n<ul>\n<li>qa</li>\n<li>qb</li>\n</ul>\n<hr />\n<blockquote>\n<p>inner</p>\n</blockquote>\n<pre><code>c1\nc2\n</code></pre>\n<h2>qh</h2>\n<table><thead><tr><th>t</th></tr></thead><tbody>\n<tr><td>v</td></tr>\n</tbody></table>\n</blockquote>\n</div>\n<div data-l="42-43">\n<ol>\n<li>one</li>\n<li>two</li>\n</ol>\n</div>\n<div data-l="45-45">\n<p>end</p>\n</div>\n<div data-l="47-48">\n<pre><code>indented\ncode\n</code></pre>\n</div>\n';

export const FRAGMENTS = [
  '<li data-sl="7-8">a\n<ul>\n<li data-sl="8-8">b</li>',
  '<li data-sl="9-9"><input disabled="" type="checkbox" checked=""/>\nc</li>',
  '<thead><tr data-sl="11-11"><th>x</th>',
  '<tr data-sl="13-13"><td>1</td>',
  '<tr data-sl="14-14"><td>3</td>',
  '<code class="language-rust"><span data-sl="17-17">fn a() {}</span>\n<span data-sl="18-18">let b;</span>\n</code>',
  '<blockquote>\n<p data-sl="21-22">q1\nq2</p>\n<ul data-sl="24-25">\n<li data-sl="24-24">qa</li>\n<li data-sl="25-25">qb</li>',
  '<hr data-sl="27-27" />\n<blockquote data-sl="29-29">\n<p data-sl="29-29">inner</p>',
  '<pre><code data-sl="31-34"><span data-sl="32-32">c1</span>\n<span data-sl="33-33">c2</span>\n</code></pre>',
  '<h2 data-sl="36-36">qh</h2>\n<table data-sl="38-40"><thead><tr data-sl="38-38">',
  '<tr data-sl="40-40"><td>v</td></tr>',
  '<li data-sl="42-42">one</li>\n<li data-sl="43-43">two</li>',
  '<pre><code><span data-sl="47-47">indented</span>\n<span data-sl="48-48">code</span>\n</code>',
];

export const unmarked = (html: string) =>
  html
    .replaceAll("</span>", "")
    .replace(/ data-sl="[^"]*"/g, "")
    .replaceAll("<span>", "");

export const MIX_LINES = FRAGMENTS.reduce((h, f) => h.replace(unmarked(f), () => f), MIX_TODAY);
export const MIX_LINE_COUNT = 48;

const div = (to: number, h: string): Rendered => ({
  html: `<div data-l="1-${to}">\n${h}\n</div>\n`,
  lines: to,
});

export const BREAKS = {
  soft: div(3, "<p>a\nb\nc</p>"),
  hard: div(3, "<p>a<br />\nb<br />\nc</p>"),
  inline: div(3, "<p>a <em>b\nc</em> <strong>d\ne</strong> f</p>"),
  link: div(3, '<p><a href="https://x.test">a\nb</a> c\nd</p>'),
  quote: div(3, '<blockquote>\n<p data-sl="1-3">a\nb<br />\nc</p>\n</blockquote>'),
  codeSpan: div(2, "<p>a <code>b c</code> d</p>"),
} satisfies Record<string, Rendered>;

/** Copy k is shifted by 49k lines (one blank line between copies). */
export function mixDoc(mib: number): Rendered {
  const n = Math.ceil((mib * 2 ** 20) / MIX_LINES.length);
  const copy = (k: number) =>
    MIX_LINES.replace(
      /(data-s?l=")(\d+)-(\d+)"/g,
      (_, a, f, t) => `${a}${Number(f) + 49 * k}-${Number(t) + 49 * k}"`,
    );
  return { html: Array.from({ length: n }, (_, k) => copy(k)).join(""), lines: 49 * n - 1 };
}
