import { expect, test, vi } from "vitest";
import type { Rendered } from "../api";
import type { Result } from "../client/http";

const f = vi.hoisted(() => ({ calls: [] as string[], next: [] as Result<Rendered>[] }));
vi.mock("../client/attachments", () => ({
  rendered: async (_item: string, at: string) => {
    f.calls.push(at);
    return f.next.shift() ?? { ok: true, value: { html: `<p>${at}</p>`, lines: 3 }, status: 200 };
  },
}));
const { load, stateOf } = await import("./rendered");

const ID = "it_0123456789";

test("fetches each attachment id once for the page session (D18)", async () => {
  const [a, b] = await Promise.all([load(ID, "at_a"), load(ID, "at_a")]);
  await load(ID, "at_a");
  expect(a).toBe(b);
  expect(f.calls.filter((c) => c === "at_a")).toHaveLength(1);
  await load(ID, "at_b");
  expect(f.calls.filter((c) => c === "at_b")).toHaveLength(1);
});

test("a failure is not cached: the next load fetches again", async () => {
  f.next.push({ ok: false, fail: { type: "network" } });
  expect((await load(ID, "at_c")).ok).toBe(false);
  expect((await load(ID, "at_c")).ok).toBe(true);
  expect(f.calls.filter((c) => c === "at_c")).toHaveLength(2);
});

test("stateOf maps ok to html and lines, failure to retry", () => {
  const retry = vi.fn();
  expect(stateOf({ ok: true, value: { html: "<p>x</p>", lines: 4 }, status: 200 }, retry)).toEqual({
    state: "ok",
    html: "<p>x</p>",
    lines: 4,
  });
  expect(stateOf({ ok: true, value: { html: "" }, status: 200 }, retry)).toMatchObject({
    lines: 0,
  });
  const s = stateOf({ ok: false, fail: { type: "offline" } }, retry);
  expect(s.state).toBe("failed");
  if (s.state === "failed") s.retry();
  expect(retry).toHaveBeenCalledOnce();
});
