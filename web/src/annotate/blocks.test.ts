import { readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { BREAKS, MIX_LINES } from "../../e2e/fake/mix";
import { type El, type Parse, parseBlocks, parseDoc } from "./blocks";

const el = (tagName: string, l: string | null, innerHTML: string): El => ({
  tagName,
  getAttribute: (n) => (n === "data-l" ? l : null),
  innerHTML,
});

const fixture = [
  el("DIV", "1-1", "<h1>Design</h1>"),
  el("DIV", "3-4", "<p>Each watcher <em>keeps</em> a cursor.</p>"),
  el("P", "5-5", "not a block"),
  el("DIV", null, "no marks"),
  el("DIV", "x-9", "bad marks"),
  el("DIV", "7-9", "<pre><code>$ pernix watch</code></pre>"),
];

describe("parseBlocks", () => {
  it("keeps depth-0 div[data-l] blocks in order with their inner HTML", () => {
    expect(parseBlocks("ignored", () => fixture)).toEqual([
      { from: 1, to: 1, html: "<h1>Design</h1>" },
      { from: 3, to: 4, html: "<p>Each watcher <em>keeps</em> a cursor.</p>" },
      { from: 7, to: 9, html: "<pre><code>$ pernix watch</code></pre>" },
    ]);
  });

  it("passes the html to the parser and yields nothing for an empty document", () => {
    let seen = "";
    expect(
      parseBlocks("<p>x</p>", (h) => {
        seen = h;
        return [];
      }),
    ).toEqual([]);
    expect(seen).toBe("<p>x</p>");
  });
});

const VOID = new Set(["BR", "HR", "INPUT", "IMG"]);
class N {
  parentNode: E | null = null;
  get previousSibling(): N | null {
    const s = this.parentNode?.childNodes ?? [];
    return s[s.indexOf(this) - 1] ?? null;
  }
  replaceWith(...ns: (N | string)[]) {
    const p = this.parentNode as E;
    const kids = ns.map((n) => (typeof n === "string" ? new T(n) : n));
    for (const k of kids) k.parentNode = p;
    p.childNodes.splice(p.childNodes.indexOf(this), 1, ...kids);
  }
}
class T extends N {
  nodeType = 3;
  constructor(public data: string) {
    super();
  }
  get textContent() {
    return this.data;
  }
}
class E extends N {
  nodeType = 1;
  childNodes: N[] = [];
  attrs: [string, string][] = [];
  ownerDocument = { createElement: (t: string) => new E(t.toUpperCase()) };
  constructor(public tagName: string) {
    super();
  }
  get children() {
    return this.childNodes.filter((c): c is E => c instanceof E);
  }
  get parentElement() {
    return this.parentNode;
  }
  contains(n: N): boolean {
    return this.childNodes.some((c) => c === n || (c instanceof E && c.contains(n)));
  }
  querySelectorAll(_: string): E[] {
    return this.children.flatMap((c) => [
      ...(c.getAttribute("data-sl") !== null || c.tagName === "P" ? [c] : []),
      ...c.querySelectorAll(_),
    ]);
  }
  getAttribute(n: string) {
    return this.attrs.find((a) => a[0] === n)?.[1] ?? null;
  }
  setAttribute(n: string, v: string) {
    const a = this.attrs.find((x) => x[0] === n);
    if (a) a[1] = v;
    else this.attrs.push([n, v]);
  }
  get textContent(): string {
    return this.childNodes.map((c) => (c as T | E).textContent).join("");
  }
  set textContent(s: string) {
    this.childNodes = [new T(s)];
    (this.childNodes[0] as T).parentNode = this;
  }
  get innerHTML(): string {
    return this.childNodes
      .map((c) => {
        if (c instanceof T) return c.data;
        const e = c as E;
        const t = e.tagName.toLowerCase();
        const open = `<${t}${e.attrs.map(([k, v]) => ` ${k}="${v}"`).join("")}>`;
        return VOID.has(e.tagName) ? open : `${open}${e.innerHTML}</${t}>`;
      })
      .join("");
  }
}
const fakeParse: Parse = (html) => {
  const body = new E("BODY");
  let at = body;
  for (const m of html.matchAll(/<(\/?)([a-z0-9]+)([^>]*?)\s*\/?>|([^<]+)/g)) {
    if (m[4] !== undefined) {
      const t = new T(m[4]);
      t.parentNode = at;
      at.childNodes.push(t);
    } else if (m[1]) at = at.parentNode as E;
    else {
      const e = new E(m[2].toUpperCase());
      for (const a of m[3].matchAll(/([a-z-]+)(?:="([^"]*)")?/g)) e.setAttribute(a[1], a[2] ?? "");
      e.parentNode = at;
      at.childNodes.push(e);
      if (!VOID.has(e.tagName)) at = e;
    }
  }
  return body.children as unknown as El[];
};
const doc = (html: string) => parseDoc(html, fakeParse);
const ranges = (html: string) => doc(html).units.map((u) => `${u.from}-${u.to}`);

describe("parseDoc", () => {
  it("data-sl lines and paragraph break rule, block range on mismatch", () => {
    expect(ranges(MIX_LINES)).toEqual(
      "1-1 3-3 4-4 5-5 7-8 8-8 9-9 11-11 13-13 14-14 17-17 18-18 21-21 22-22 24-24 25-25 27-27 29-29 32-32 33-33 36-36 38-38 40-40 42-42 43-43 45-45 47-47 48-48".split(
        " ",
      ),
    );
    const lines3 =
      '<p><span data-row="0">a</span><br><span data-row="1">b</span><br><span data-row="2">c</span></p>';
    expect(doc(BREAKS.soft.html).blocks[0].html).toBe(`\n${lines3}\n`);
    expect(doc(BREAKS.hard.html).blocks[0].html).toBe(`\n${lines3}\n`);
    expect(doc(BREAKS.quote.html).blocks[0].html).toBe(
      `\n<blockquote>\n${lines3.replace("<p>", '<p data-sl="1-3">')}\n</blockquote>\n`,
    );
    expect(doc(BREAKS.inline.html).blocks[0].html).toBe(
      '\n<p><span data-row="0">a </span><em><span data-row="0">b</span><br><span data-row="1">c</span></em><span data-row="1"> </span><strong><span data-row="1">d</span><br><span data-row="2">e</span></strong><span data-row="2"> f</span></p>\n',
    );
    expect(ranges(BREAKS.link.html)).toEqual(["1-1", "2-2", "3-3"]);
    const code = doc(BREAKS.codeSpan.html);
    expect(code.units).toEqual([code.blocks[0]]);
    expect(code.blocks[0]).toMatchObject({ from: 1, to: 2, first: 0, count: 1, whole: true });
    expect(ranges('<div data-l="1-3">\n<p>a\n<img src="x">\nb</p>\n</div>\n')).toEqual(["1-3"]);
    expect(
      ranges('<div data-l="2-3">\n<p>a</p>\n</div>\n<div data-l="5-5">\n<hr>\n</div>\n'),
    ).toEqual(["2-3", "5-5"]);
  });

  it("containers drop, li keeps", () => {
    const { blocks, units } = doc(MIX_LINES);
    expect(blocks.map((b) => b.whole)).toEqual(blocks.map((b) => units[b.first] === b));
    expect(blocks.some((b) => !b.whole)).toBe(true);
    expect(blocks.map((b) => [b.from, b.first, b.count])).toEqual([
      [1, 0, 1],
      [3, 1, 3],
      [7, 4, 3],
      [11, 7, 3],
      [16, 10, 2],
      [21, 12, 11],
      [42, 23, 2],
      [45, 25, 1],
      [47, 26, 2],
    ]);
    const list = blocks[2].html;
    expect(list).toContain(
      '<li data-sl="7-8" data-row="4">a\n<ul>\n<li data-sl="8-8" data-row="5">b',
    );
    const quote = blocks[5].html;
    expect(quote).toContain('<ul data-sl="24-25">');
    expect(quote).toContain('<code data-sl="31-34"><span data-sl="32-32" data-row="18">c1');
    expect(quote).toContain('<table data-sl="38-40">');
    expect(units.some((u) => u.from === 24 && u.to === 25)).toBe(false);
  });

  it("malformed or out-of-range data-sl ignored", () => {
    const html = (sl: string[]) =>
      `<div data-l="2-4">\n<ul>\n${sl.map((s) => `<li data-sl="${s}">x</li>`).join("\n")}\n</ul>\n</div>\n`;
    expect(ranges(html(["x-2", "3-2", "1-2", "2-9", " 3-3", "3-3a", "4-4"]))).toEqual(["4-4"]);
    expect(ranges(html(["x-2"]))).toEqual(["2-4"]);
  });

  it("fallback paragraph html byte-identical to parseBlocks", () => {
    const html = [
      BREAKS.codeSpan.html,
      '<div data-l="1-3">\n<p>a\nb</p>\n</div>\n',
      '<div data-l="5-7">\n<p>a\n<img src="x">\nb</p>\n</div>\n',
    ].join("");
    expect(doc(html).blocks.map((b) => b.html)).toEqual(
      parseBlocks(html, fakeParse).map((b) => b.html),
    );
  });

  it("parseDoc is imported only by AnnotateView", () => {
    const src = fileURLToPath(new URL("..", import.meta.url));
    const walk = (d: string): string[] =>
      readdirSync(d, { withFileTypes: true }).flatMap((x) =>
        x.isDirectory() ? walk(join(d, x.name)) : [join(d, x.name)],
      );
    const users = walk(src)
      .filter((f) => /\.tsx?$/.test(f) && !/\.test\.tsx?$/.test(f))
      .filter((f) => /\bparseDoc\b/.test(readFileSync(f, "utf8")))
      .map((f) => relative(src, f).split(sep).join("/"));
    expect(users.sort()).toEqual([
      "annotate/AnnotateView.tsx",
      "annotate/DescriptionNotes.tsx",
      "annotate/blocks.ts",
    ]);
  });

  it("stub elements without children (no DOM) keep one unit per block", () => {
    const { blocks, units } = parseDoc("ignored", () => fixture);
    expect(units).toEqual(blocks);
    expect(blocks.map((b) => [b.from, b.to, b.first, b.count, b.whole])).toEqual([
      [1, 1, 0, 1, true],
      [3, 4, 1, 1, true],
      [7, 9, 2, 1, true],
    ]);
  });
});
