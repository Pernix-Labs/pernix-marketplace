import { renderToString } from "preact-render-to-string";
import { afterEach, expect, test, vi } from "vitest";
import { AT, docBody, oneOff } from "../../e2e/fake/fixtures";
import type { ItemView } from "../api";
import type { Range } from "./range";

const H = vi.hoisted(() => ({ range: null as Range | null }));
vi.mock("preact/hooks", async (orig) => ({
  ...(await orig<typeof import("preact/hooks")>()),
  useState: (init: unknown) => [init === null ? H.range : init, () => {}],
}));
vi.mock("../docs/rendered", () => ({
  useRendered: () => ({ state: "ok", html: docBody("plan.md"), lines: 12 }),
}));
vi.mock("../ui/media", () => ({ useMobile: () => false, isMac: () => false }));
vi.stubGlobal(
  "DOMParser",
  class {
    parseFromString(html: string) {
      const children = [...html.matchAll(/<div data-l="([^"]*)">([\s\S]*?)<\/div>\n/g)].map(
        (m) => ({ tagName: "DIV", getAttribute: () => m[1], innerHTML: m[2] }),
      );
      return { body: { children } };
    }
  },
);
class El {
  constructor(
    public attrs: Record<string, string>,
    public parentElement: El | null = null,
  ) {}
  closest(sel: string): El | null {
    const name = sel.slice(1, -1);
    return name in this.attrs ? this : (this.parentElement?.closest(sel) ?? null);
  }
  getAttribute(n: string) {
    return this.attrs[n] ?? null;
  }
}
vi.stubGlobal("Element", El);
const { AnnotateView } = await import("./AnnotateView");
const { AddPlus, domRange, onEscape, gutterKey, settleTo } = await import("./Selection");

const B = [
  { from: 1, to: 1, html: "" },
  { from: 3, to: 4, html: "" },
  { from: 6, to: 8, html: "" },
  { from: 10, to: 12, html: "" },
];
const k = (key: string, shiftKey = false) => ({ key, shiftKey });
const view = (v: ItemView) =>
  renderToString(<AnnotateView view={v} at={AT.file} set={() => {}} fresh={async () => null} />);

afterEach(() => {
  H.range = null;
});

test("keyboard: Enter/Space select the block, Shift+Arrow extends, Enter in range adds", () => {
  expect(gutterKey(null, B, 1, k("Enter"))).toEqual({ start: 3, end: 4 });
  expect(gutterKey(null, B, 2, k(" "))).toEqual({ start: 6, end: 8 });
  expect(gutterKey(null, B, 1, k("ArrowDown", true))).toEqual({ start: 3, end: 8 });
  expect(gutterKey({ start: 3, end: 8 }, B, 2, k("ArrowUp", true))).toEqual({ start: 1, end: 8 });
  expect(gutterKey({ start: 1, end: 12 }, B, 3, k("ArrowDown", true))).toEqual({
    start: 1,
    end: 12,
  });
  expect(gutterKey({ start: 3, end: 8 }, B, 2, k("Enter"))).toBe("add");
  expect(gutterKey({ start: 3, end: 8 }, B, 3, k("Enter"))).toEqual({ start: 10, end: 12 });
  expect(gutterKey(null, B, 1, k("ArrowDown"))).toBeNull();
  expect(gutterKey(null, B, 1, k("a"))).toBeNull();
});

test("Escape clears the range and the DOM selection; other keys do nothing", () => {
  const removeAllRanges = vi.fn();
  vi.stubGlobal("getSelection", () => ({ removeAllRanges }));
  const set = vi.fn();
  onEscape(set)(k("a"));
  expect(set).not.toHaveBeenCalled();
  onEscape(set)(k("Escape"));
  expect(set).toHaveBeenCalledWith(null);
  expect(removeAllRanges).toHaveBeenCalledOnce();
});

test("settleTo: a pointer or key collapse in the text clears, buttons keep the range", () => {
  const r = { start: 3, end: 4 };
  const ev = (type: string, target: El | null) => ({ type, target }) as unknown as Event;
  const textEl = new El({ "data-row": "1" });
  const btn = new El({ "data-row": "1" }, null);
  btn.closest = (sel: string) => (sel === "button" ? btn : null);
  expect(settleTo(r, ev("pointerup", textEl))).toBe(r);
  expect(settleTo(null, ev("pointerup", textEl))).toBeNull();
  expect(settleTo(null, ev("touchend", textEl))).toBeNull();
  expect(settleTo(null, ev("pointerup", btn))).toBeUndefined();
  // R5.4: ArrowLeft/ArrowRight after a drag collapses the selection; a gutter key keeps the range.
  expect(settleTo(null, ev("keyup", textEl))).toBeNull();
  expect(settleTo(null, ev("keyup", null))).toBeNull();
  expect(settleTo(null, ev("keyup", btn))).toBeUndefined();
  expect(settleTo(r, ev("keyup", textEl))).toBe(r);
});

test("domRange snaps to line units, block fallback", () => {
  const blocks = [
    { from: 1, to: 1, html: "", first: 0, count: 1, whole: true },
    { from: 3, to: 5, html: "", first: 1, count: 3, whole: false },
    { from: 7, to: 9, html: "", first: 4, count: 2, whole: false },
  ];
  const units = [blocks[0], ...[3, 4, 5].map((n) => ({ from: n, to: n })), { from: 7, to: 8 }];
  units.push({ from: 8, to: 8 });
  const d = { blocks, units };
  const outside = new El({ "data-row": "1" });
  const doc = { contains: (n: unknown) => n !== outside } as unknown as Element;
  const block = (i: number) => new El({ "data-block": String(i) });
  const unit = (i: number, b: number) => new El({ "data-row": String(i) }, block(b));
  const text = (parent: El) => new El({}, parent);
  const sel = (a: El, f: El, isCollapsed = false) =>
    ({ anchorNode: a, focusNode: f, isCollapsed }) as unknown as Selection;
  expect(domRange(d, doc, sel(text(unit(2, 1)), text(unit(2, 1))))).toEqual({ start: 4, end: 4 });
  expect(domRange(d, doc, sel(text(unit(5, 2)), text(unit(1, 1))))).toEqual({ start: 3, end: 8 });
  expect(domRange(d, doc, sel(text(unit(4, 2)), text(unit(4, 2))))).toEqual({ start: 7, end: 8 });
  expect(domRange(d, doc, sel(text(block(1)), text(unit(3, 1))))).toEqual({ start: 3, end: 5 });
  expect(domRange(d, doc, sel(text(block(0)), text(unit(1, 1))))).toEqual({ start: 1, end: 3 });
  expect(domRange(d, doc, sel(text(unit(1, 1)), text(unit(1, 1)), true))).toBeNull();
  expect(domRange(d, doc, sel(text(unit(1, 1)), outside))).toBeNull();
  expect(domRange(d, doc, sel(new El({}), text(unit(1, 1))))).toBeNull();
  expect(domRange(d, doc, null)).toBeNull();
});

const plus = (range: Range | null, mobile = false) =>
  renderToString(
    <AddPlus
      range={range}
      doc={{ blocks: [], units: B }}
      docRef={{ current: null }}
      mobile={mobile}
      onAdd={() => {}}
      prefetch={() => {}}
    />,
  );

test("AddPlus: one ghost + named by the range, hidden without one", () => {
  const h = plus({ start: 3, end: 8 });
  expect(h).toContain('aria-label="Add note on lines 3–8"');
  expect(h).toContain("px-iconbtn--ghost px-iconbtn--sm px-addplus");
  expect(plus({ start: 3, end: 3 })).toContain('aria-label="Add note on line 3"');
  expect(plus({ start: 3, end: 8 }, true)).toContain("px-iconbtn--touch");
  expect(plus(null)).toBe("");
});

test("writable: highlighted rows pressed, one + after the doc body", () => {
  H.range = { start: 3, end: 8 };
  const h = view(oneOff);
  expect(h.match(/aria-pressed="true"/g)).toHaveLength(2);
  expect(h.match(/Add note on lines 3–8/g)).toHaveLength(2);
  expect(h).toMatch(/Lines 10 to 12[\s\S]*px-addplus[\s\S]*px-annotate__notes/);
  expect(h).not.toContain("px-selbar");
});

test("read-only: no +, nothing pressed", () => {
  H.range = { start: 3, end: 8 };
  const h = view({ ...oneOff, writable: false });
  expect(h).not.toContain("px-addplus");
  expect(h).not.toContain("aria-pressed");
});
