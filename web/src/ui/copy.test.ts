import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { afterAll, beforeAll, beforeEach, expect, test, vi } from "vitest";
import { COPIED, COPY_FAILED, copyFrom, copyWithTip, HOLD_MS } from "./copy";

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
    contains: (c: string) => this.cls.has(c),
  };
  cls = new Set<string>();
  setAttribute(k: string, v: string) {
    this.attrs[k] = v;
  }
  getAttribute(k: string) {
    return this.attrs[k] ?? null;
  }
  removeAttribute(k: string) {
    delete this.attrs[k];
  }
}
const body: El[] = [];
let writes: string[] = [];
let fail = false;
let hold: Promise<void> | null = null;
const writeText = async (t: string) => {
  const h = hold;
  hold = null;
  if (h) await h;
  if (fail) throw new Error("denied");
  writes.push(t);
};
const anchor = (top: number, left = 100) =>
  ({ getBoundingClientRect: () => ({ top, bottom: top + 20, left, width: 40 }) }) as never;
const tip = () => body.find((e) => e.className === "px-tip") as El;
const live = () => body.find((e) => e.attrs.role === "status") as El;

beforeAll(() => {
  vi.useFakeTimers();
  vi.stubGlobal("document", {
    createElement: () => new El(),
    body: { append: (...e: El[]) => body.push(...e) },
  });
  vi.stubGlobal("navigator", { clipboard: { writeText } });
  vi.stubGlobal("innerWidth", 1000);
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
  vi.advanceTimersByTime(0);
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
  vi.advanceTimersByTime(0);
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

test("a repeat clears the live region, then sets it on the next tick so it is announced again", async () => {
  await copyWithTip(anchor(200), "x");
  vi.advanceTimersByTime(0);
  expect(live().textContent).toBe(COPIED);
  await copyWithTip(anchor(200), "x");
  expect(live().textContent).toBe("");
  vi.advanceTimersByTime(0);
  expect(live().textContent).toBe(COPIED);
});

test("an older write that resolves last does not overwrite the newer result", async () => {
  let release = () => {};
  hold = new Promise<void>((r) => {
    release = r;
  });
  const older = copyWithTip(anchor(200), "old");
  fail = true;
  await copyWithTip(anchor(200), "new");
  expect(tip().textContent).toBe(COPY_FAILED);
  fail = false;
  release();
  await older;
  expect(tip().textContent).toBe(COPY_FAILED);
  vi.advanceTimersByTime(0);
  expect(live().textContent).toBe(COPY_FAILED);
});

test("the tip centre is clamped inside the viewport", async () => {
  await copyWithTip(anchor(200, -20), "x");
  expect(tip().style.left).toBe("34px");
  await copyWithTip(anchor(200, 980), "x");
  expect(tip().style.left).toBe("966px");
});

test("reduced motion: the tip has no fade", () => {
  const css = readFileSync(fileURLToPath(new URL("./link.css", import.meta.url)), "utf8");
  expect(css).toMatch(
    /@media \(prefers-reduced-motion: reduce\) \{\s*\.px-tip--on \{\s*animation: none;\s*\}\s*\}/,
  );
});

const pressed = () => Object.assign(new El(), anchor(200)) as unknown as HTMLButtonElement;

test("copyFrom copies the exact id, shows the checkmark and sets aria-disabled for 3 s", async () => {
  const btn = pressed();
  await copyFrom(btn, "it_0000000001");
  expect(writes).toEqual(["it_0000000001"]);
  expect(btn.getAttribute("aria-disabled")).toBe("true");
  expect(btn.classList.contains("px-copy--done")).toBe(true);
  vi.advanceTimersByTime(HOLD_MS - 1);
  expect(btn.getAttribute("aria-disabled")).toBe("true");
  vi.advanceTimersByTime(1);
  expect(btn.getAttribute("aria-disabled")).toBeNull();
  expect(btn.classList.contains("px-copy--done")).toBe(false);
});

test("a press during the 3 s hold copies and announces nothing", async () => {
  const btn = pressed();
  await copyFrom(btn, "it_0000000001");
  vi.advanceTimersByTime(0);
  const size = body.length;
  await copyFrom(btn, "it_0000000001");
  expect(writes).toHaveLength(1);
  expect(body.length).toBe(size);
  expect(live().textContent).toBe(COPIED);
  vi.advanceTimersByTime(HOLD_MS);
  await copyFrom(btn, "it_0000000001");
  expect(writes).toHaveLength(2);
});

test("a press while the write is in flight copies once", async () => {
  let release = () => {};
  hold = new Promise<void>((r) => {
    release = r;
  });
  const btn = pressed();
  const first = copyFrom(btn, "x");
  await copyFrom(btn, "x");
  release();
  await first;
  expect(writes).toEqual(["x"]);
});

test("copyFrom that fails shows Copy failed and no checkmark, and stays enabled", async () => {
  fail = true;
  const btn = pressed();
  await copyFrom(btn, "x");
  expect(btn.classList.contains("px-copy--done")).toBe(false);
  expect(btn.getAttribute("aria-disabled")).toBeNull();
  expect(tip().textContent).toBe(COPY_FAILED);
  vi.advanceTimersByTime(0);
  expect(live().textContent).toBe(COPY_FAILED);
});

test("copyFrom announces once", async () => {
  const before = body.length;
  await copyFrom(pressed(), "x");
  expect(body.length).toBe(before);
  vi.advanceTimersByTime(0);
  expect(live().textContent).toBe(COPIED);
});
