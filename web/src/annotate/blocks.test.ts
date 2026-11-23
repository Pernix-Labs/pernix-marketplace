import { describe, expect, it } from "vitest";
import { type El, parseBlocks } from "./blocks";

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
