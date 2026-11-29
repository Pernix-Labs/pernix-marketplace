import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { charterView, projectView } from "../../e2e/fake/fixtures";
import type { ProjectView } from "../api";
import type { Result } from "../client/http";

const resyncs = new Set<() => void>();
vi.mock("../live", () => ({
  onResync(fn: () => void) {
    resyncs.add(fn);
    return () => resyncs.delete(fn);
  },
}));
const { projectReader, readError } = await import("./useProject");

const bus = new EventTarget();
beforeEach(() => {
  vi.stubGlobal("addEventListener", bus.addEventListener.bind(bus));
  vi.stubGlobal("removeEventListener", bus.removeEventListener.bind(bus));
});
afterEach(() => {
  vi.unstubAllGlobals();
  resyncs.clear();
});

const frame = (data: string) => bus.dispatchEvent(new MessageEvent("px-project", { data }));
const tick = () => new Promise((r) => setTimeout(r, 0));

function reads() {
  const calls: ((r: Result<ProjectView>) => void)[] = [];
  const read = vi.fn(
    (_name: string) =>
      new Promise<Result<ProjectView>>((res) => {
        calls.push(res);
      }),
  );
  const answer = (i: number, v: ProjectView) => calls[i]({ ok: true, value: v, status: 200 });
  return { read, answer };
}

test("rereads on a frame for its name only; malformed frames change nothing", async () => {
  const { read } = reads();
  const frames = vi.fn();
  const r = projectReader("sample-web", () => {}, frames, read);
  expect(read).toHaveBeenCalledTimes(1);
  frame('{"project":"other"}');
  frame("{nope");
  frame("null");
  expect(read).toHaveBeenCalledTimes(1);
  expect(frames).not.toHaveBeenCalled();
  frame('{"project":"sample-web"}');
  expect(read).toHaveBeenCalledTimes(2);
  expect(read).toHaveBeenLastCalledWith("sample-web");
  expect(frames).toHaveBeenCalledTimes(1);
  r.close();
  frame('{"project":"sample-web"}');
  expect(read).toHaveBeenCalledTimes(2);
});

test("resync rereads; close unsubscribes", () => {
  const { read } = reads();
  const r = projectReader(
    "sample-web",
    () => {},
    () => {},
    read,
  );
  for (const f of resyncs) f();
  expect(read).toHaveBeenCalledTimes(2);
  r.close();
  expect(resyncs.size).toBe(0);
});

test("latest read wins over an older reply that lands later", async () => {
  const { read, answer } = reads();
  const got: string[] = [];
  const r = projectReader(
    "sample-web",
    (res) => res.ok && got.push(res.value.charter?.text ?? ""),
    () => {},
    read,
  );
  void r.now();
  answer(1, projectView({ charter: charterView(1, { text: "new" }) }));
  await tick();
  answer(0, projectView({ charter: charterView(1, { text: "old" }) }));
  await tick();
  expect(got).toEqual(["new"]);
  r.close();
});

test("bad-request project is the key error; others are failed", () => {
  const bad = (field: string) => ({
    type: "api" as const,
    status: 400,
    error: { kind: "bad-request" as const, detail: { "bad-request": { field } }, message: "" },
  });
  expect(readError(bad("project"))).toEqual({ kind: "key" });
  expect(readError(bad("limit"))).toEqual({ kind: "failed" });
  expect(readError({ type: "network" })).toEqual({ kind: "failed" });
  expect(readError({ type: "http", status: 500 })).toEqual({ kind: "failed" });
});
