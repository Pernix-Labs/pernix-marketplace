import { beforeEach, describe, expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { Applied, CommandKind, CreateItem, ItemView, RuleError } from "../api";
import type { Fail, Result } from "../client/http";
import { defaults, type FormValues, fromView } from "./state";

type Sent = { path: string; body: unknown; key: string };
const f = vi.hoisted(() => ({
  log: [] as Sent[],
  gets: 0,
  view: null as unknown as ItemView,
  /** Per mutating call, in order: a failure to return, or undefined for 200. */
  fails: [] as (Fail | undefined)[],
  withView: true,
  replayed: false,
  effect: (v: ItemView) => v,
}));

function apply(v: ItemView, c: CommandKind): ItemView {
  switch (c.kind) {
    case "edit-type":
      return { ...v, type: c.type };
    case "edit-title":
      return { ...v, title: c.title };
    case "edit-description":
      return { ...v, description: c.description };
    case "edit-agent-model":
      return { ...v, agent: c.agent, model: c.model };
    case "edit-effort":
      return { ...v, effort: c.effort };
    case "add-dependency":
      return { ...v, deps: [...v.deps, { target: c.target, until: c.until, addedAt: 0 }] };
    case "remove-dependency":
      return { ...v, deps: v.deps.filter((d) => d.target !== c.target) };
    case "set-skips":
      return { ...v, skips: c.skips };
    default:
      return v;
  }
}

function reply(path: string, body: unknown, key: string, next: () => ItemView): Result<Applied> {
  f.log.push({ path, body, key });
  const fail = f.fails.shift();
  if (fail) return { ok: false, fail };
  f.view = f.effect(next());
  const itemView = f.withView ? f.view : null;
  return {
    ok: true,
    status: 200,
    value: { item: f.view.id, replayed: f.replayed, events: [], itemView },
  };
}

vi.mock("../client/routes", () => ({
  createItem: async (b: CreateItem, key: string) =>
    reply("create", b, key, () => ({
      ...item("PX-7"),
      ...b,
      status: "planned",
      autoApprove: b.autoApprove ?? [],
      deps: [],
      skips: [],
    })),
  command: async (id: string, b: CommandKind, key: string) =>
    reply(id, b, key, () => apply(f.view, b)),
  item: async (): Promise<Result<ItemView>> => {
    f.gets++;
    return { ok: true, status: 200, value: f.view };
  },
}));

const { create, handoff, Keys, save } = await import("./submit");

const net: Fail = { type: "network" };
const refuse = (e: RuleError): Fail => ({
  type: "api",
  status: 422,
  error: { kind: "rule", detail: { rule: e }, message: "refused" } as never,
});
const cycle = refuse({ "dependency-cycle": { path: ["PX-7", "PX-2", "PX-7"] } } as RuleError);
const textRefusal = refuse({ text: { "too-long": { field: "title", max: 120 } } } as RuleError);

const values = (o: Partial<FormValues> = {}): FormValues => ({
  ...defaults({ projects: [], repos: [] } as never, null, null, null),
  title: "T",
  description: "D",
  project: "alpha",
  repo: "r1",
  ...o,
});
const twoStep = values({
  deps: [
    { target: "PX-1", until: "merge" },
    { target: "PX-2", until: "start" },
  ],
  skips: ["qa"],
  reason: "no qa",
});
const kinds = () => f.log.map((s) => (s.body as { kind?: string }).kind ?? "create");
const bodies = () => f.log.map((s) => JSON.stringify(s.body));

beforeEach(() => {
  f.log = [];
  f.gets = 0;
  f.fails = [];
  f.withView = true;
  f.replayed = false;
  f.effect = (v) => v;
  f.view = { ...item("PX-7"), status: "planned", deps: [], skips: [] };
  handoff.set(null);
});

describe("C3: Retry never repeats a command", () => {
  test("two-step create, network failure on the 2nd follow-up, Retry resends only that one", async () => {
    const keys = new Keys();
    f.fails = [undefined, undefined, net];
    const r = await create(twoStep, keys);
    expect(r.id).toBe("PX-7");
    expect(r.outcome).toMatchObject({ unsaved: ["deps", "skips"], failure: "network" });
    expect(handoff.get()?.outcome.unsaved).toEqual(["deps", "skips"]);

    const retry = await save("PX-7", twoStep, f.view, keys);
    expect(retry.outcome).toEqual({
      saved: ["deps", "skips"],
      unsaved: [],
      errors: null,
      failure: null,
    });
    expect(kinds()).toEqual([
      "create",
      "add-dependency",
      "add-dependency",
      "add-dependency",
      "set-skips",
    ]);
    expect(new Set(bodies()).size).toBe(4);
    expect(f.log[2].body).toEqual(f.log[3].body);
    expect(f.log[3].key).toBe(f.log[2].key);
    expect(new Set(f.log.map((s) => s.key)).size).toBe(4);
  });

  test("handoff carries the create keys, so the edit page Retry reuses the failed key", async () => {
    f.fails = [undefined, undefined, undefined, net];
    await create(twoStep, new Keys());
    const h = handoff.get();
    if (!h) throw new Error("no handoff");
    await save("PX-7", h.values, f.view, h.keys);
    expect(kinds()).toEqual([
      "create",
      "add-dependency",
      "add-dependency",
      "set-skips",
      "set-skips",
    ]);
    expect(f.log[4].key).toBe(f.log[3].key);
  });

  test("save of 3 commands, network failure on the 2nd, Retry skips the 1st and reuses the 2nd key", async () => {
    const keys = new Keys();
    const base = item("PX-7");
    f.view = base;
    const v = {
      ...fromView(base),
      title: "new",
      agent: "codex",
      model: "gpt",
      effort: "low" as const,
    };
    f.fails = [undefined, net];
    const r = await save("PX-7", v, base, keys);
    expect(r.outcome).toMatchObject({
      saved: ["title"],
      unsaved: ["agent", "effort"],
      failure: "network",
    });
    expect(r.view.title).toBe("new");

    const retry = await save("PX-7", v, r.view, keys);
    expect(retry.outcome).toEqual({
      saved: ["agent", "effort"],
      unsaved: [],
      errors: null,
      failure: null,
    });
    expect(kinds()).toEqual(["edit-title", "edit-agent-model", "edit-agent-model", "edit-effort"]);
    expect(f.log[2].key).toBe(f.log[1].key);
    expect(f.log[3].key).not.toBe(f.log[0].key);
  });
});

describe("create", () => {
  test("success sends the follow-ups in order and returns the id", async () => {
    const r = await create(twoStep, new Keys());
    expect(r).toEqual({
      id: "PX-7",
      outcome: { saved: ["deps", "skips"], unsaved: [], errors: null, failure: null },
    });
    expect(f.log.map((s) => s.path)).toEqual(["create", "PX-7", "PX-7", "PX-7"]);
    expect(handoff.get()).toBeNull();
  });

  test("refused create sends no follow-up", async () => {
    f.fails = [textRefusal];
    const r = await create(twoStep, new Keys());
    expect(r.id).toBeNull();
    expect(r.outcome.errors?.fields.title).toBeTruthy();
    expect(r.outcome.failure).toBeNull();
    expect(kinds()).toEqual(["create"]);
    expect(handoff.get()).toBeNull();
  });

  test("a refused follow-up hands off saved and unsaved fields", async () => {
    const v = values({ deps: [{ target: "PX-2", until: "merge" }], skips: ["pr"] });
    f.fails = [
      undefined,
      undefined,
      refuse({ "field-locked": { field: { skip: "pr" }, status: "planned" } } as never),
    ];
    const keys = new Keys();
    const r = await create(v, keys);
    expect(handoff.get()).toEqual({ id: "PX-7", values: v, outcome: r.outcome, keys });
    expect(r.outcome).toMatchObject({ saved: ["deps"], unsaved: ["skips"], failure: null });
    expect(kinds()).toEqual(["create", "add-dependency", "set-skips"]);
  });

  test("a replayed create counts as success", async () => {
    const keys = new Keys();
    f.fails = [net];
    await create(values(), keys);
    f.replayed = true;
    const r = await create(values(), keys);
    expect(r).toEqual({
      id: "PX-7",
      outcome: { saved: [], unsaved: [], errors: null, failure: null },
    });
    expect(f.log[1].key).toBe(f.log[0].key);
  });

  test("a 5xx create offers Retry", async () => {
    f.fails = [{ type: "http", status: 503 }];
    expect((await create(values(), new Keys())).outcome.failure).toBe("network");
  });
});

describe("save", () => {
  test("stops at the first refusal", async () => {
    const base = item("PX-7");
    f.view = base;
    const v = {
      ...fromView(base),
      title: "x".repeat(121),
      description: "new",
      effort: "low" as const,
    };
    f.fails = [textRefusal];
    const r = await save("PX-7", v, base, new Keys());
    expect(kinds()).toEqual(["edit-title"]);
    expect(r.outcome).toMatchObject({ saved: [], unsaved: ["title", "description", "effort"] });
    expect(r.outcome.errors?.fields.title).toBeTruthy();
    expect(r.view).toBe(base);
  });

  test("dependency refusal names its row", async () => {
    const base = item("PX-7");
    f.view = { ...base, deps: [] };
    const v = { ...fromView(f.view), deps: [{ target: "PX-2", until: "merge" as const }] };
    f.fails = [cycle];
    const r = await save("PX-7", v, f.view, new Keys());
    expect(Object.keys(r.outcome.errors?.deps ?? {})).toEqual(["PX-2"]);
  });

  test("an untouched field changed remotely is never sent back", async () => {
    const base = item("PX-7");
    const mine = fromView(base);
    f.view = { ...base, model: "sonnet" };
    f.effect = (x) => ({ ...x, effort: "high" });
    const r = await save("PX-7", { ...mine, title: "new" }, f.view, new Keys(), mine);
    expect(kinds()).toEqual(["edit-title"]);
    expect(r.outcome).toMatchObject({ saved: ["title"], unsaved: [] });
    expect(r.view).toMatchObject({ model: "sonnet", effort: "high" });
  });

  test("a 5xx save offers Retry", async () => {
    const base = item("PX-7");
    f.view = base;
    f.fails = [{ ...cycle, status: 502 } as Fail];
    const r = await save("PX-7", { ...fromView(base), title: "new" }, base, new Keys());
    expect(r.outcome.failure).toBe("network");
  });

  test("a gate point change that fails after the remove reports Dependencies as partly saved", async () => {
    const base = {
      ...item("PX-7"),
      deps: [{ target: "PX-2", until: "merge" as const, addedAt: 0 }],
    };
    f.view = base;
    f.fails = [undefined, net];
    const v = { ...fromView(base), deps: [{ target: "PX-2", until: "start" as const }] };
    const r = await save("PX-7", v, base, new Keys());
    expect(kinds()).toEqual(["remove-dependency", "add-dependency"]);
    expect(r.outcome).toMatchObject({ saved: ["deps"], unsaved: ["deps"], failure: "network" });
  });

  for (const withView of [true, false])
    test(`plan is recomputed from ${withView ? "Applied.itemView" : "a GET"}`, async () => {
      f.withView = withView;
      const base = item("PX-7");
      f.view = base;
      // The daemon also applies the new description, so edit-description is never sent.
      f.effect = (x) => ({ ...x, description: "new" });
      const v = { ...fromView(base), title: "new", description: "new" };
      const r = await save("PX-7", v, base, new Keys());
      expect(kinds()).toEqual(["edit-title"]);
      expect(r.outcome.saved).toEqual(["title"]);
      expect(r.view.description).toBe("new");
      expect(f.gets).toBe(withView ? 0 : 1);
    });
});

test("Keys: one key per body until done; A -> B -> A issues a new key", () => {
  const keys = new Keys();
  const a = { kind: "edit-title", title: "A" };
  const b = { kind: "edit-title", title: "B" };
  const k1 = keys.for(a);
  expect(keys.for({ ...a })).toBe(k1);
  keys.done(a);
  keys.for(b);
  keys.done(b);
  expect(keys.for(a)).not.toBe(k1);
});
