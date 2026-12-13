import { beforeEach, expect, test, vi } from "vitest";
import type {
  Applied,
  Board,
  BoardEntry,
  CommandKind,
  EventView,
  ItemType,
  ItemView,
  MoveView,
  RuleError,
  Stage,
  Status,
} from "../api";
import type { Result } from "../client/http";
import type { LiveState } from "../live";
import type { Store } from "../store";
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
  resyncs: new Set<() => void>(),
  toast: vi.fn(),
  opt: { sending: vi.fn(), sent: vi.fn(), rollback: vi.fn() },
  entry: { to: "in-progress" },
  state: null as unknown as Store<Pick<LiveState, "board">>,
}));
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  item: () => new Promise((res) => f.reads.push(res)),
  command: (id: string, body: CommandKind, key: string) =>
    new Promise((res) => f.sent.push({ id, body, key, res })),
}));
vi.mock("../live", async () => {
  f.state = (await import("../store")).store<Pick<LiveState, "board">>({ board: null });
  return {
    live: { state: f.state },
    subscribe: (fn: (e: EventView) => void) => {
      f.subs.add(fn);
      return () => f.subs.delete(fn);
    },
    onResync: (fn: () => void) => {
      f.resyncs.add(fn);
      return () => f.resyncs.delete(fn);
    },
  };
});
vi.mock("../ui/toasts", () => ({ toast: f.toast }));
vi.mock("./optimistic", () => f.opt);

const { announcement, beginMove, choose, current, entryTargets, targetsOf } = await import(
  "./flow"
);

const none = {
  reason: false,
  quote: false,
  override: false,
  confirmDrop: false,
  supersededBy: false,
  prRef: false,
};
const rejected: RuleError = { "invalid-transition": { ty: "task", from: "planned", to: "qa" } };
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
const item = (over?: Parameters<typeof moves>[0], o: object = {}) =>
  ({
    id: "it_1",
    status: "planned",
    deps: [],
    skips: [],
    review: { heldSince: null },
    qa: { heldSince: null },
    moves: moves(over),
    ...o,
  }) as unknown as ItemView;
const ok = <T>(value: T): Result<T> => ({ ok: true, value, status: 200 });
type Verdicts = Partial<Record<Status, MoveView["verdict"]>>;
const allowedIP: Verdicts = {
  "in-progress": { allowed: { needs: none } },
  qa: { rejected: { error: rejected, needs: none } },
};
const { needItem } = await import("./MoveTo");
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
  f.state.set({ board: null });
  f.reads.length = 0;
  f.sent.length = 0;
  f.subs.clear();
  f.resyncs.clear();
  f.toast.mockReset();
  for (const m of Object.values(f.opt)) m.mockReset();
  f.opt.sending.mockReturnValue(f.entry);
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

test("no re-read once the gesture sends: its own move's event and resync (D15)", async () => {
  const g = await loaded();
  const done = choose(g, "in-progress");
  await flush();
  expect(f.sent).toHaveLength(1);
  emit("it_1"); // the event for this gesture's own move can land before the reply
  for (const fn of f.resyncs) fn();
  f.sent[0].res(ok({} as Applied));
  await done;
  expect(f.reads).toHaveLength(0);
  g.close();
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
  expect(f.opt.sent).toHaveBeenCalledWith(f.entry);
  expect(f.opt.rollback).not.toHaveBeenCalled();
  expect(announcement.get()).toBe("Moved it_1 to In Progress.");
});

const held = (primary: object, needs = { ...none, override: true, reason: true }) => ({
  rejected: {
    error: { preconditions: { row: "T8", checked: ["round-cap"], failed: ["round-cap"], primary } },
    needs,
  },
});

test("engine shape: a held round cap (rejected + round-cap-reached + override) opens Override and sends it", async () => {
  const g = await loaded({
    "in-progress": held({ "round-cap-reached": { stage: "code-review" } }) as never,
  });
  expect(g.targets).toEqual([
    {
      to: "in-progress",
      kind: "allowed",
      needs: { ...none, override: true, reason: true },
      hint: "Asks for a reason",
      hold: "code-review",
    },
  ]);
  void choose(g, "in-progress", { reason: "cap" });
  await flush();
  expect(f.sent[0].body).toEqual({ kind: "override", reason: "cap" });
});

test("Override outside the held stage only lifts the hold: no paint, then the move is sent", async () => {
  const g = beginMove("it_1", "in-progress");
  const at = { status: "in-progress", review: { heldSince: 1 } };
  f.reads.shift()?.(
    ok(
      item({ "code-review": held({ "round-cap-reached": { stage: "code-review" } }) as never }, at),
    ),
  );
  await flush();
  const done = choose(g, "code-review", { reason: "cap" });
  await flush();
  expect(f.sent[0].body).toEqual({ kind: "override", reason: "cap" });
  expect(f.opt.sending).not.toHaveBeenCalled();
  f.sent[0].res(ok({} as Applied));
  await flush();
  expect(announcement.get()).toBe("");
  expect(f.opt.sending).toHaveBeenCalledWith("it_1", "code-review");
  expect(f.sent[1].body).toEqual({
    kind: "move",
    to: "code-review",
    reason: null,
    quote: null,
    supersededBy: null,
    pr: null,
  });
  expect(f.sent[1].key).not.toBe(f.sent[0].key);
  f.sent[1].res(ok({} as Applied));
  expect(await done).toBeUndefined();
  expect(announcement.get()).toBe("Moved it_1 to Code Review.");
});

test("Override in the held stage is the move (T8): one command, painted and announced", async () => {
  const g = beginMove("it_1", "code-review");
  const at = { status: "code-review", review: { heldSince: 1 } };
  f.reads.shift()?.(
    ok(
      item({ "in-progress": held({ "round-cap-reached": { stage: "code-review" } }) as never }, at),
    ),
  );
  await flush();
  const done = choose(g, "in-progress", { reason: "cap" });
  await flush();
  expect(f.opt.sending).toHaveBeenCalledWith("it_1", "in-progress");
  f.sent[0].res(ok({} as Applied));
  expect(await done).toBeUndefined();
  expect(f.sent).toHaveLength(1);
  expect(f.opt.sent).toHaveBeenCalledWith(f.entry);
  expect(announcement.get()).toBe("Moved it_1 to In Progress.");
});

test("Override refused: nothing painted, no move sent", async () => {
  const g = beginMove("it_1", "in-progress");
  const at = { status: "in-progress", review: { heldSince: 1 } };
  f.reads.shift()?.(
    ok(
      item({ "code-review": held({ "round-cap-reached": { stage: "code-review" } }) as never }, at),
    ),
  );
  await flush();
  const done = choose(g, "code-review", { reason: "cap" });
  await flush();
  f.sent[0].res(apiErr("rule", { rule: "nothing-held" }));
  await done;
  expect(f.sent).toHaveLength(1);
  expect(f.opt.sending).not.toHaveBeenCalled();
  expect(f.opt.rollback).not.toHaveBeenCalled();
  expect(f.toast).toHaveBeenCalledWith("error", ruleText("nothing-held"));
});

test("a refusal's rule text uses the gesture's item (skipped stages)", async () => {
  const g = beginMove("it_1", "planned");
  f.reads.shift()?.(ok(item(allowedIP, { skips: ["code-review"] })));
  await flush();
  const done = choose(g, "in-progress");
  await flush();
  f.sent[0].res(apiErr("rule", { rule: rejected }));
  await done;
  expect(f.toast).toHaveBeenCalledWith("error", "Only after In Progress");
});

test("capacity-full stays a locked row and never sends override", async () => {
  const g = await loaded({
    "in-progress": held({ "capacity-full": { running: 3, cap: 3 } }) as never,
  });
  expect(g.targets?.[0]).toMatchObject({ to: "in-progress", kind: "rejected" });
  expect(await choose(g, "in-progress", { reason: "cap" })).toBeUndefined();
  expect(f.sent).toHaveLength(0);
});

test("needs.override on an allowed verdict (no hold) sends a move, not override", async () => {
  const g = await loaded({ "in-progress": { allowed: { needs: { ...none, override: true } } } });
  void choose(g, "in-progress");
  await flush();
  expect(f.sent[0].body).toMatchObject({ kind: "move", to: "in-progress" });
});

test("current() waits for an in-flight re-read and leaves fresh targets", async () => {
  const g = await loaded();
  emit("it_1");
  let done = false;
  const p = current(g).then(() => {
    done = true;
  });
  await flush();
  expect(done).toBe(false);
  f.reads.shift()?.(ok(item({ "in-progress": { allowed: { needs: { ...none, reason: true } } } })));
  await p;
  expect(g.targets?.[0]).toMatchObject({ needs: { reason: true } });
});

test("board gesture re-reads moves on resync; close stops it", async () => {
  const g = await loaded();
  for (const fn of [...f.resyncs]) fn();
  expect(f.reads).toHaveLength(1);
  f.reads.shift()?.(ok(item(allowedIP)));
  await flush();
  g.close();
  for (const fn of [...f.resyncs]) fn();
  expect(f.reads).toHaveLength(0);
});

test("a read failing after close (plain click) says nothing", async () => {
  const g = beginMove("it_1", "planned");
  g.close();
  f.reads.shift()?.({ ok: false, fail: { type: "network" } });
  await flush();
  expect(f.toast).not.toHaveBeenCalled();
  expect(announcement.get()).toBe("");
});

async function failWith(r: Result<never>) {
  const g = await loaded();
  const done = choose(g, "in-progress");
  await flush();
  f.sent[0].res(r);
  const out = await done;
  expect(f.opt.rollback).toHaveBeenCalledWith("it_1", f.entry);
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
  expect(f.toast).toHaveBeenCalledWith("error", "Already assigned");
});

test.each<[string, Result<never>]>([
  ["offline", { ok: false, fail: { type: "offline" } }],
  ["5xx", { ok: false, fail: { type: "http", status: 502 } }],
  ["non-rule error", apiErr("store", { store: {} })],
])("%s failure rolls back and toasts", async (_, r) => {
  await failWith(r);
  expect(f.toast).toHaveBeenCalledWith("error", "Couldn't move it_1. Nothing changed.");
  expect(announcement.get()).toBe("Couldn't move it_1. Nothing changed.");
});

test("401 rolls back without a toast (shell shows Session ended)", async () => {
  await failWith({
    ok: false,
    fail: {
      type: "api",
      status: 401,
      error: { kind: "auth", detail: { auth: "expired" }, message: "m" } as never,
    },
  });
  expect(f.toast).not.toHaveBeenCalled();
});

test("403 bad-origin rolls back and toasts", async () => {
  await failWith({
    ok: false,
    fail: {
      type: "api",
      status: 403,
      error: { kind: "auth", detail: { auth: "bad-origin" }, message: "m" } as never,
    },
  });
  expect(f.toast).toHaveBeenCalledWith("error", "Couldn't move it_1. Nothing changed.");
});

test("unknown rule variant toasts Error.message", async () => {
  const g = await loaded();
  const done = choose(g, "in-progress");
  await flush();
  f.sent[0].res({
    ok: false,
    fail: {
      type: "api",
      status: 409,
      error: {
        kind: "rule",
        detail: { rule: { "new-rule": {} } },
        message: "From daemon.",
      } as never,
    },
  });
  await done;
  expect(f.toast).toHaveBeenCalledWith("error", "From daemon.");
});

test("network failure retries once with the same key; a 200 on retry keeps the move", async () => {
  const g = await loaded();
  const done = choose(g, "in-progress");
  await flush();
  f.sent[0].res({ ok: false, fail: { type: "network" } });
  await flush();
  expect(f.sent).toHaveLength(2);
  expect(f.sent[1].key).toBe(f.sent[0].key);
  f.sent[1].res(ok({ replayed: true, events: [], itemView: null } as unknown as Applied));
  expect(await done).toBeUndefined();
  expect(f.opt.rollback).not.toHaveBeenCalled();
  expect(f.opt.sent).toHaveBeenCalledWith(f.entry);
});

test("network failure twice rolls back and says the move was not confirmed", async () => {
  const g = await loaded();
  const done = choose(g, "in-progress");
  await flush();
  f.sent[0].res({ ok: false, fail: { type: "network" } });
  await flush();
  f.sent[1].res({ ok: false, fail: { type: "network" } });
  await done;
  expect(f.opt.rollback).toHaveBeenCalledWith("it_1", f.entry);
  expect(f.toast).toHaveBeenCalledWith("error", "Couldn't confirm the move of it_1.");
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
    f.sent[i].res({ ok: false, fail: { type: "http", status: 502 } });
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
  f.sent[0].res(ok({ itemView: fresh, events: [ev("it_1")] } as Applied));
  await done;
  expect(onApplied).toHaveBeenCalledWith(fresh, [ev("it_1")]);
  done = choose(g, "in-progress");
  await flush();
  f.sent[1].res(ok({ itemView: null } as Applied));
  await done;
  expect(onApplied).toHaveBeenCalledTimes(1);
});

test("seeded gesture: current() takes the page's settled view before choosing", async () => {
  let settle: (v: ItemView) => void = () => {};
  const fresh = () => new Promise<ItemView>((r) => (settle = r));
  const g = beginMove("it_1", "planned", { item: item(allowedIP), onApplied: vi.fn(), fresh });
  const done = choose(g, "in-progress");
  await flush();
  expect(f.sent).toHaveLength(0);
  settle(item({ "in-progress": { rejected: { error: rejected, needs: none } } }));
  expect(await done).toBeUndefined();
  expect(f.sent).toHaveLength(0);
  expect(g.targets?.[0]).toMatchObject({ kind: "rejected" });
});

const boardWith = (moves?: MoveView[]) =>
  f.state.set({
    board: { entries: [{ id: "it_1", status: "planned", moves } as BoardEntry] } as Board,
  });
const assigneeNeeded: Verdicts = {
  "in-progress": { allowed: { needs: { ...none, assignee: true } } },
  qa: { allowed: { needs: none } },
};

test("targets from entry moves, no read", async () => {
  boardWith(moves(allowedIP));
  const subs = f.subs.size;
  const g = beginMove("it_1", "planned");
  expect(f.reads).toHaveLength(0);
  expect(f.subs.size).toBe(subs);
  expect(g.item).toBeNull();
  expect(g.targets).toEqual([
    { to: "in-progress", kind: "allowed", needs: none, hint: "" },
    { to: "qa", kind: "rejected", text: "Not from Planned" },
  ]);
  void choose(g, "in-progress");
  await flush();
  expect(f.reads).toHaveLength(0);
  expect(f.sent[0].body).toMatchObject({ kind: "move", to: "in-progress" });
});

test("entry moves never name a stage the item may skip (skips unknown)", () => {
  const toPr: RuleError = {
    "invalid-transition": { ty: "task", from: "in-progress", to: "pr" },
  };
  boardWith(moves({ pr: { rejected: { error: toPr, needs: none } } }));
  const g = beginMove("it_1", "planned");
  expect(g.targets).toEqual([{ to: "pr", kind: "rejected", text: "Not from In Progress" }]);
});

test("entry skips give the item-path refusal text", () => {
  const cases: Array<[ItemType, Status, Status, Stage[]]> = [
    ["task", "planned", "qa", ["code-review"]],
    ["task", "in-progress", "pr", ["qa"]],
    ["spec", "planned", "done", ["qa", "pr"]],
    ["spec", "planned", "done", ["code-review", "qa", "pr"]],
    ["spec", "draft", "in-progress", []],
    ["task", "planned", "pr", []],
  ];
  for (const [ty, from, to, skips] of cases) {
    const error: RuleError = { "invalid-transition": { ty, from, to } };
    const m = moves({ [to]: { rejected: { error, needs: none } } });
    const entry = { id: "it_1", status: from, skips, moves: m } as unknown as BoardEntry;
    const viaItem = targetsOf(item(undefined, { status: from, skips, moves: m }));
    expect(entryTargets(entry)).toEqual(viaItem);
    expect(viaItem[0]).toMatchObject({
      kind: "rejected",
      text: expect.stringMatching(/^Only after /),
    });
  }
});

test("no skips keeps Not from", () => {
  const error: RuleError = { "invalid-transition": { ty: "task", from: "planned", to: "qa" } };
  const m = moves({ qa: { rejected: { error, needs: none } } });
  expect(entryTargets({ id: "it_1", status: "planned", moves: m } as BoardEntry)).toEqual([
    { to: "qa", kind: "rejected", text: "Not from Planned" },
  ]);
});

test("a precondition refusal keeps the failed list; other refusals have none", () => {
  const failed = ["description-set", "agent-set"];
  const pre = {
    preconditions: { row: "T3", checked: ["title-valid", ...failed], failed, primary: failed[0] },
  } as unknown as RuleError;
  const m = moves({
    planned: { rejected: { error: pre, needs: none } },
    qa: {
      rejected: {
        error: { "invalid-transition": { ty: "task", from: "draft", to: "qa" } },
        needs: none,
      },
    },
  });
  const [planned, qa] = targetsOf(item(undefined, { status: "draft", moves: m }));
  expect(planned).toMatchObject({ kind: "rejected", missing: failed });
  expect(qa).toMatchObject({ kind: "rejected" });
  expect(qa?.kind === "rejected" && qa.missing).toBeUndefined();
});

test("entry status behind the gesture's from (optimistic drop): item read, not stale moves", async () => {
  boardWith(moves({ qa: { allowed: { needs: none } } }));
  const g = beginMove("it_1", "in-progress");
  expect(g.targets).toBeNull();
  expect(f.reads).toHaveLength(1);
  f.reads.shift()?.(ok(item(allowedIP, { status: "in-progress" })));
  await flush();
  expect(g.targets?.map((t) => [t.to, t.kind])).toEqual([
    ["in-progress", "allowed"],
    ["qa", "rejected"],
  ]);
});

test("needs.assignee is allowed with the start hint on every targets path (DS8)", async () => {
  const want = [
    {
      to: "in-progress",
      kind: "allowed",
      needs: { ...none, assignee: true },
      hint: "Asks the foreman to start it",
    },
    { to: "qa", kind: "allowed", needs: none, hint: "" },
  ];
  boardWith(moves(assigneeNeeded));
  const board = beginMove("it_1", "planned");
  expect(board.targets).toEqual(want);
  const seeded = beginMove("it_1", "planned", { item: item(assigneeNeeded), onApplied: vi.fn() });
  expect(seeded.targets).toEqual(want);
  board.close();
  f.state.set({ board: null });
  const read = await loaded(assigneeNeeded);
  expect(read.targets).toEqual(want);
});

test("choosing an assignee-needing target sends request-start without optimistic paint", async () => {
  boardWith(moves(assigneeNeeded));
  const g = beginMove("it_1", "planned");
  const done = choose(g, "in-progress");
  await flush();
  expect(f.sent.map((x) => x.body)).toEqual([{ kind: "request-start" }]);
  f.sent[0].res(ok({ itemView: null, events: [] } as never));
  await done;
  expect(f.opt.sending).not.toHaveBeenCalled();
  expect(announcement.get()).toBe("Start requested for it_1.");
});

test("a failed start request says so, not a move (F22)", async () => {
  boardWith(moves(assigneeNeeded));
  const g = beginMove("it_1", "planned");
  const done = choose(g, "in-progress");
  await flush();
  f.sent[0].res({ ok: false, fail: { type: "http", status: 502 } } as never);
  await done;
  expect(f.toast).toHaveBeenCalledWith(
    "error",
    "Couldn't send the start request for it_1. Nothing changed.",
  );
  expect(announcement.get()).toBe("Couldn't send the start request for it_1. Nothing changed.");
});

test("entry without moves: one item read (R6.2)", async () => {
  boardWith(undefined);
  const g = beginMove("it_1", "planned");
  expect(g.targets).toBeNull();
  expect(f.reads).toHaveLength(1);
  f.reads.shift()?.(ok(item(allowedIP)));
  await flush();
  expect(g.targets?.map((t) => t.kind)).toEqual(["allowed", "rejected"]);
  expect(await needItem(g)).toEqual(item(allowedIP));
  expect(f.reads).toHaveLength(0);
});

test("board change refreshes targets while open (R6.5); moves gone -> read path", async () => {
  boardWith(moves(allowedIP));
  const g = beginMove("it_1", "planned");
  const seen = vi.fn();
  g.sub(seen);
  boardWith(moves({ qa: { allowed: { needs: none } } }));
  expect(seen).toHaveBeenCalledOnce();
  expect(g.targets?.map((t) => [t.to, t.kind])).toEqual([["qa", "allowed"]]);
  boardWith(undefined);
  expect(f.reads).toHaveLength(1);
  f.reads.shift()?.(ok(item(allowedIP)));
  await flush();
  expect(g.targets?.map((t) => t.to)).toEqual(["in-progress", "qa"]);
  g.close();
  boardWith(moves(allowedIP));
  emit("it_1");
  expect(f.reads).toHaveLength(0);
});

test("needItem reads once per gesture; failure ends the gesture", async () => {
  boardWith(moves(allowedIP));
  const g = beginMove("it_1", "planned");
  const a = needItem(g);
  const b = needItem(g);
  await flush();
  expect(f.reads).toHaveLength(1);
  f.reads.shift()?.(ok(item(allowedIP)));
  expect(await a).toEqual(item(allowedIP));
  expect(await b).toBe(await a);
  expect(g.item).toEqual(item(allowedIP));
  await needItem(g);
  expect(f.reads).toHaveLength(0);

  const h = beginMove("it_1", "planned");
  const p = needItem(h);
  await flush();
  f.reads.shift()?.({ ok: false, fail: { type: "network" } });
  expect(await p).toBeNull();
  expect(h.failed).toBe(true);
  expect(f.toast).toHaveBeenCalledWith(
    "error",
    "Couldn't check where it_1 can move. Nothing changed.",
  );
});

test("hold awaits the item before sending", async () => {
  const hold = {
    "in-progress": held({ "round-cap-reached": { stage: "code-review" } }) as never,
  };
  boardWith(moves(hold));
  const g = beginMove("it_1", "planned");
  expect(g.targets?.[0]).toMatchObject({ kind: "allowed", hold: "code-review" });
  void needItem(g);
  const done = choose(g, "in-progress", { reason: "cap" });
  await flush();
  expect(f.reads).toHaveLength(1);
  expect(f.sent).toHaveLength(0);
  f.reads.shift()?.(ok(item(hold)));
  await flush();
  expect(f.sent[0].body).toEqual({ kind: "override", reason: "cap" });
  f.sent[0].res(ok({} as Applied));
  await flush();
  f.sent[1]?.res(ok({} as Applied));
  await done;
});
