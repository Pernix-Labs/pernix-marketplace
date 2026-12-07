import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { afterAll, beforeAll, beforeEach, expect, test, vi } from "vitest";
import { COPIED, COPY_FAILED, copyWithTip } from "./copy";

class El {
  className = "";
  textContent = "";
  offsetWidth = 60;
  offsetHeight = 24;
  style: Record<string, string> = {};
  attrs: Record<string, string> = {};
  classList = {
    add: (c: string) => this.cls.add(c),
    remove: (c: string) => this.cls.delete(c),
  };
  cls = new Set<string>();
  setAttribute(k: string, v: string) {
    this.attrs[k] = v;
  }
}
const body: El[] = [];
let writes: string[] = [];
let fail = false;
const writeText = async (t: string) => {
  if (fail) throw new Error("denied");
  writes.push(t);
};
const anchor = (top: number) =>
  ({ getBoundingClientRect: () => ({ top, bottom: top + 20, left: 100, width: 40 }) }) as never;
const tip = () => body.find((e) => e.className === "px-tip") as El;
const live = () => body.find((e) => e.attrs.role === "status") as El;

beforeAll(() => {
  vi.useFakeTimers();
  vi.stubGlobal("document", {
    createElement: () => new El(),
    body: { append: (...e: El[]) => body.push(...e) },
  });
  vi.stubGlobal("navigator", { clipboard: { writeText } });
});
afterAll(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});
beforeEach(() => {
  writes = [];
  fail = false;
});

test("copies the exact text, shows Copied above the anchor and in a polite live region", async () => {
  await copyWithTip(anchor(200), "/tmp/a b/c.md");
  expect(writes).toEqual(["/tmp/a b/c.md"]);
  expect(tip().textContent).toBe(COPIED);
  expect(tip().cls.has("px-tip--on")).toBe(true);
  expect(tip().style).toEqual({ top: "170px", left: "120px" });
  expect(live().attrs["aria-live"]).toBe("polite");
  expect(live().textContent).toBe("Copied");
});

test("no room above: the tip goes below the anchor", async () => {
  await copyWithTip(anchor(10), "x");
  expect(tip().style.top).toBe("36px");
});

test("a rejected clipboard write shows Copy failed", async () => {
  fail = true;
  await copyWithTip(anchor(200), "x");
  expect(tip().textContent).toBe(COPY_FAILED);
  expect(live().textContent).toBe("Copy failed");
});

test("a repeat restarts the one tip instead of stacking, and it hides 1.5 s after the last call", async () => {
  await copyWithTip(anchor(200), "x");
  vi.advanceTimersByTime(1000);
  await copyWithTip(anchor(200), "x");
  expect(body).toHaveLength(2);
  vi.advanceTimersByTime(1000);
  expect(tip().cls.has("px-tip--on")).toBe(true);
  vi.advanceTimersByTime(500);
  expect(tip().cls.has("px-tip--on")).toBe(false);
  expect(live().textContent).toBe("");
});

test("reduced motion: the tip has no fade", () => {
  const css = readFileSync(fileURLToPath(new URL("./link.css", import.meta.url)), "utf8");
  expect(css).toMatch(
    /@media \(prefers-reduced-motion: reduce\) \{\s*\.px-tip--on \{\s*animation: none;\s*\}\s*\}/,
  );
});
