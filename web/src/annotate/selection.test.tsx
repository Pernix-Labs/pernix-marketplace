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
vi.mock("../ui/media", () => ({ useMobile: () => false }));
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
    public row: string | null,
    public parentElement: El | null = null,
  ) {}
  closest(): El | null {
    return this.row !== null ? this : (this.parentElement?.closest() ?? null);
  }
  getAttribute() {
    return this.row;
  }
}
vi.stubGlobal("Element", El);
const { AnnotateView } = await import("./AnnotateView");
const { SelectionBar, domRange, onEscape, gutterKey } = await import("./Selection");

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

test("DOM selection snaps to the rows of anchor and focus inside the doc", () => {
  const doc = { contains: (n: unknown) => n !== outside };
  const outside = new El("9");
  const text = (row: string) => new El(null, new El(row));
  const sel = (a: El, f: El, isCollapsed = false) =>
    ({ anchorNode: a, focusNode: f, isCollapsed }) as unknown as Selection;
  const d = doc as unknown as Element;
  expect(domRange(B, d, sel(text("2"), text("1")))).toEqual({ start: 3, end: 8 });
  expect(domRange(B, d, sel(text("1"), text("1"), true))).toBeNull();
  expect(domRange(B, d, sel(text("1"), outside))).toBeNull();
  expect(domRange(B, d, null)).toBeNull();
});

test("bar text: Lines <s>–<e> + Primary Add note", () => {
  const h = renderToString(
    <SelectionBar
      range={{ start: 3, end: 8 }}
      mobile={false}
      onAdd={() => {}}
      prefetch={() => {}}
    />,
  );
  expect(h).toContain("Lines 3–8");
  expect(h).toMatch(/px-btn--primary[^>]*>Add note</);
  expect(h).not.toContain("px-selbar--dock");
});

test("writable: highlighted rows pressed, bar inline after the range", () => {
  H.range = { start: 3, end: 8 };
  const h = view(oneOff);
  expect(h.match(/aria-pressed="true"/g)).toHaveLength(2);
  expect(h).toMatch(/Lines 6 to 8[\s\S]*Lines 3–8[\s\S]*Lines 10 to 12/);
});

test("read-only: no Selection bar, nothing pressed", () => {
  H.range = { start: 3, end: 8 };
  const h = view({ ...oneOff, writable: false });
  expect(h).not.toContain("px-selbar");
  expect(h).not.toContain("aria-pressed");
});
