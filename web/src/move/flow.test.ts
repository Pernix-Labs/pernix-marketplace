import { beforeEach, expect, test, vi } from "vitest";
import type {
  Applied,
  CommandKind,
  EventView,
  ItemView,
  MoveView,
  RuleError,
  Status,
} from "../api";
import type { Result } from "../client/http";
import { ruleText } from "../text/rules";

const f = vi.hoisted(() => ({
  reads: [] as Array<(r: Result<ItemView>) => void>,
  sent: [] as Array<{
    id: string;
    body: CommandKind;
    key: string;
    res: (r: Result<Applied>) => void;
  }>,
  subs: new Set<(e: EventView) => void>(),
  toast: vi.fn(),
  opt: { sending: vi.fn(), sent: vi.fn(), rollback: vi.fn() },
}));
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  item: () => new Promise((res) => f.reads.push(res)),
  command: (id: string, body: CommandKind, key: string) =>
    new Promise((res) => f.sent.push({ id, body, key, res })),
}));
vi.mock("../live", () => ({
  subscribe: (fn: (e: EventView) => void) => {
    f.subs.add(fn);
    return () => f.subs.delete(fn);
  },
}));
vi.mock("../ui/toasts", () => ({ toast: f.toast }));
vi.mock("./optimistic", () => f.opt);

const { announcement, beginMove, choose } = await import("./flow");

const none = {
  reason: false,
  quote: false,
  override: false,
  confirmDrop: false,
  supersededBy: false,
  prRef: false,
};
const rejected: RuleError = { "invalid-transition": { ty: "one-off", from: "planned", to: "qa" } };
const moves = (over: Partial<Record<Status, MoveView["verdict"]>> = {}) =>
  (
    [
      "draft",
      "planned",
      "specifying",
      "in-progress",
      "code-review",
      "qa",
      "pr",
      "done",
      "abandoned",
    ] as Status[]
  ).map((to) => ({ to, verdict: over[to] ?? "unreachable" }));
const item = (over?: Parameters<typeof moves>[0]) =>
  ({ id: "it_1", deps: [], moves: moves(over) }) as unknown as ItemView;
const ok = <T>(value: T): Result<T> => ({ ok: true, value, status: 200 });
type Verdicts = Partial<Record<Status, MoveView["verdict"]>>;
const allowedIP: Verdicts = {
  "in-progress": { allowed: { needs: none } },
  qa: { rejected: { error: rejected, needs: none } },
};
const flush = () => new Promise((r) => setTimeout(r, 0));
const ev = (item: string) => ({ id: { item, key: "k", group: 0 } }) as EventView;
const emit = (item: string) => {
  for (const fn of [...f.subs]) fn(ev(item));
};
const apiErr = (kind: string, detail: object): Result<never> => ({
  ok: false,
  fail: { type: "api", status: 409, error: { kind, detail, message: "m" } as never },
});

async function loaded(over: Verdicts = allowedIP) {
  const g = beginMove("it_1", "planned");
  f.reads.shift()?.(ok(item(over)));
  await flush();
  return g;
}

beforeEach(() => {
  f.reads.length = 0;
  f.sent.length = 0;
  f.subs.clear();
  f.toast.mockReset();
  for (const m of Object.values(f.opt)) m.mockReset();
  announcement.set("");
});

test("reads once; unreachable dropped, allowed with hint, rejected with rule text", async () => {
  const g = beginMove("it_1", "planned");
  const seen = vi.fn();
  g.sub(seen);
  expect(g.targets).toBeNull();
  expect(f.reads).toHaveLength(1);
  f.reads[0](ok(item(allowedIP)));
  await flush();
  expect(seen).toHaveBeenCalledOnce();
  expect(g.targets).toEqual([
    { to: "in-progress", kind: "allowed", needs: none, hint: "" },
    { to: "qa", kind: "rejected", text: ruleText(rejected, { item: item(allowedIP) }) },
  ]);
  expect(f.reads).toHaveLength(1); // no second read
  expect(g.item).toEqual(item(allowedIP)); // dialogs reuse this item
});

test("re-reads on an event for this item only; close unsubscribes", async () => {
  const g = await loaded();
  emit("it_other");
  expect(f.reads).toHaveLength(0);
  emit("it_1");
  expect(f.reads).toHaveLength(1);
  f.reads.shift()?.(ok(item()));
  await flush();
  expect(g.targets).toEqual([]);
  g.close();
  emit("it_1");
  expect(f.reads).toHaveLength(0);
});

test("a drop waits for the first read", async () => {
  const g = beginMove("it_1", "planned");
  const done = choose(g, "in-progress");
  await flush();
  expect(f.sent).toHaveLength(0);
  f.reads.shift()?.(ok(item(allowedIP)));
  await flush();
  expect(f.sent).toHaveLength(1);
  f.sent[0].res(ok({} as Applied));
  await done;
});

test("a drop during a re-read waits for it and uses the fresh targets", async () => {
  const g = await loaded();
  emit("it_1");
  const done = choose(g, "in-progress");
  await flush();
  expect(f.sent).toHaveLength(0);
  f.reads.shift()?.(ok(item({ "in-progress": { rejected: { error: rejected, needs: none } } })));
  expect(await done).toBeUndefined();
  expect(f.sent).toHaveLength(0);
  expect(f.opt.sending).not.toHaveBeenCalled();
});

test("rejected, unreachable and same column send no request", async () => {
  const g = await loaded({ ...allowedIP, planned: { allowed: { needs: none } } });
  for (const to of ["qa", "done", "planned"] as Status[])
    expect(await choose(g, to)).toBeUndefined();
  expect(f.sent).toHaveLength(0);
  expect(f.toast).not.toHaveBeenCalled();
});

test("allowed: overlay, command with body, 200 -> sent and announced", async () => {
  const g = await loaded();
  const done = choose(g, "in-progress");
  await flush();
  expect(f.opt.sending).toHaveBeenCalledWith("it_1", "in-progress");
  expect(f.sent[0]).toMatchObject({
    id: "it_1",
    body: {
      kind: "move",
      to: "in-progress",
      reason: null,
      quote: null,
      supersededBy: null,
      pr: null,
    },
  });
  expect(f.sent[0].key).toMatch(/^[0-9a-f-]{36}$/);
  f.sent[0].res(ok({} as Applied));
  expect(await done).toBeUndefined();
  expect(f.opt.sent).toHaveBeenCalledWith("it_1");
  expect(f.opt.rollback).not.toHaveBeenCalled();
  expect(announcement.get()).toBe("Moved it_1 to In Progress.");
});

test("override needs send the override command", async () => {
  const g = await loaded({ "in-progress": { allowed: { needs: { ...none, override: true } } } });
  void choose(g, "in-progress", { reason: "cap" });
  await flush();
  expect(f.sent[0].body).toEqual({ kind: "override", reason: "cap" });
});

async function failWith(r: Result<never>) {
  const g = await loaded();
  const done = choose(g, "in-progress");
  await flush();
  f.sent[0].res(r);
  const out = await done;
  expect(f.opt.rollback).toHaveBeenCalledWith("it_1");
  expect(f.opt.sent).not.toHaveBeenCalled();
  return out;
}

test("preconditions refusal rolls back and returns the report, no toast", async () => {
  const report = {
    row: 3,
    checked: ["agent-set"],
    failed: ["agent-set"],
    primary: "agent-missing",
  };
  const out = await failWith(apiErr("rule", { rule: { preconditions: report } }));
  expect(out).toEqual({ failed: report });
  expect(f.toast).not.toHaveBeenCalled();
  expect(announcement.get()).toBe("Can't move to In Progress.");
});

test("other rule refusal rolls back and toasts its text", async () => {
  expect(await failWith(apiErr("rule", { rule: "assignment-open" }))).toBeUndefined();
  expect(f.toast).toHaveBeenCalledWith("error", "An assignment is still open.");
});

test.each<[string, Result<never>]>([
  ["network", { ok: false, fail: { type: "network" } }],
  ["offline", { ok: false, fail: { type: "offline" } }],
  ["5xx", { ok: false, fail: { type: "http", status: 502 } }],
  ["non-rule error", apiErr("store", { store: {} })],
])("%s failure rolls back and toasts", async (_, r) => {
  await failWith(r);
  expect(f.toast).toHaveBeenCalledWith("error", "Couldn't move it_1. Nothing changed.");
  expect(announcement.get()).toBe("Couldn't move it_1. Nothing changed.");
});

test("401 rolls back without a toast (shell shows Session ended)", async () => {
  await failWith(apiErr("auth", { auth: "expired" }));
  expect(f.toast).not.toHaveBeenCalled();
});

test("moves read failure toasts, fails the gesture and sends nothing", async () => {
  const g = beginMove("it_1", "planned");
  const done = choose(g, "in-progress");
  f.reads.shift()?.({ ok: false, fail: { type: "network" } });
  expect(await done).toBeUndefined();
  expect(g.failed).toBe(true);
  expect(g.targets).toBeNull();
  expect(f.sent).toHaveLength(0);
  expect(f.toast).toHaveBeenCalledWith(
    "error",
    "Couldn't check where it_1 can move. Nothing changed.",
  );
});

test("no re-read after a failed moves read", async () => {
  beginMove("it_1", "planned");
  f.reads.shift()?.({ ok: false, fail: { type: "network" } });
  await flush();
  emit("it_1");
  expect(f.reads).toHaveLength(0);
});

test("one idempotency key per action, reused on retry", async () => {
  const g = await loaded();
  for (let i = 0; i < 2; i++) {
    const done = choose(g, "in-progress");
    await flush();
    f.sent[i].res({ ok: false, fail: { type: "network" } });
    await done;
  }
  expect(f.sent[1].key).toBe(f.sent[0].key);
  const h = await loaded();
  void choose(h, "in-progress");
  await flush();
  expect(f.sent[2].key).not.toBe(f.sent[0].key);
});

test("seeded gesture: targets from the seed at once, no GET, no subscribe", () => {
  const subs = f.subs.size;
  const g = beginMove("it_1", "planned", { item: item(allowedIP), onApplied: vi.fn() });
  expect(f.reads).toHaveLength(0);
  expect(f.subs.size).toBe(subs);
  expect(g.item?.id).toBe("it_1");
  expect(g.targets?.map((t) => [t.to, t.kind])).toEqual([
    ["in-progress", "allowed"],
    ["qa", "rejected"],
  ]);
  g.close();
});

test("seeded gesture: 200 hands Applied.itemView to onApplied, not when null", async () => {
  const onApplied = vi.fn();
  const fresh = item(allowedIP);
  const g = beginMove("it_1", "planned", { item: item(allowedIP), onApplied });
  let done = choose(g, "in-progress");
  await flush();
  f.sent[0].res(ok({ itemView: fresh } as Applied));
  await done;
  expect(onApplied).toHaveBeenCalledWith(fresh);
  done = choose(g, "in-progress");
  await flush();
  f.sent[1].res(ok({ itemView: null } as Applied));
  await done;
  expect(onApplied).toHaveBeenCalledTimes(1);
});
