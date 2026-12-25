import { beforeEach, describe, expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { Applied, CommandKind, CreateItem, EventView, ItemView, RuleError } from "../api";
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

/** A stand-in for a 200's event, named by the command's key. */
const event = (key: string) => ({ id: { item: "PX-7", key, group: 0 } }) as EventView;

function reply(path: string, body: unknown, key: string, next: () => ItemView): Result<Applied> {
  f.log.push({ path, body, key });
  const fail = f.fails.shift();
  if (fail) return { ok: false, fail };
  f.view = f.effect(next());
  const itemView = f.withView ? f.view : null;
  return {
    ok: true,
    status: 200,
    value: { item: f.view.id, replayed: f.replayed, events: [event(key)], itemView },
  };
}

vi.mock("../client/create", () => ({
  createItem: async (b: CreateItem, key: string) =>
    reply("create", b, key, () => ({
      ...item("PX-7"),
      ...b,
      autoMerge: b.autoMerge ?? false,
      needsQa: b.needsQa ?? undefined,
      status: "planned",
      autoApprove: b.autoApprove ?? [],
      deps: [],
      skips: [],
    })),
}));
vi.mock("../client/routes", () => ({
  command: async (id: string, b: CommandKind, key: string) =>
    reply(id, b, key, () => apply(f.view, b)),
  item: async (): Promise<Result<ItemView>> => {
    f.gets++;
    return { ok: true, status: 200, value: f.view };
  },
}));

const { create, save } = await import("./submit");
const { Keys } = await import("../client/assign");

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
  skips: ["pr"],
  reason: "no pr",
});
const kinds = () => f.log.map((s) => (s.body as { kind?: string }).kind ?? "create");

beforeEach(() => {
  f.log = [];
  f.gets = 0;
  f.fails = [];
  f.withView = true;
  f.replayed = false;
  f.effect = (v) => v;
  f.view = { ...item("PX-7"), status: "planned", deps: [], skips: [] };
});

describe("C3: Retry never repeats a command", () => {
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
  test("create carries deps and skips in one request", async () => {
    const r = await create(twoStep, new Keys());
    expect(r).toEqual({
      id: "PX-7",
      outcome: { saved: [], unsaved: [], errors: null, failure: null },
    });
    expect(kinds()).toEqual(["create"]);
    expect(f.log[0].body).toMatchObject({
      deps: [
        { target: "PX-1", until: "merge" },
        { target: "PX-2", until: "start" },
      ],
      skips: ["pr"],
      skipsReason: "no pr",
    });
  });

  test("refusal maps to the field; nothing else is sent", async () => {
    f.fails = [textRefusal];
    const r = await create(twoStep, new Keys());
    expect(r.id).toBeNull();
    expect(r.outcome.errors?.fields.title).toBeTruthy();
    expect(r.outcome.failure).toBeNull();
    expect(kinds()).toEqual(["create"]);
  });

  test("refusal on a dependency target maps to its row", async () => {
    f.fails = [
      {
        type: "api",
        status: 404,
        error: { kind: "not-found", detail: { "not-found": { id: "PX-2" } }, message: "" },
      } as Fail,
    ];
    const r = await create(twoStep, new Keys());
    expect(r.outcome.errors?.deps).toEqual({
      "PX-2": ["No item ", { id: "PX-2" }, " on this board."],
    });
    expect(r.outcome.errors?.banner).toBeNull();
  });

  test("retry after a network failure reuses the key and the body", async () => {
    const keys = new Keys();
    f.fails = [net];
    expect((await create(twoStep, keys)).outcome.failure).toBe("network");
    expect((await create(twoStep, keys)).id).toBe("PX-7");
    expect(kinds()).toEqual(["create", "create"]);
    expect(f.log[1].key).toBe(f.log[0].key);
    expect(f.log[1].body).toEqual(f.log[0].body);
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

  test("returns the events of every 200 up to a refusal, for useItem.set", async () => {
    const base = item("PX-7");
    f.view = base;
    const v = { ...fromView(base), title: "new", description: "new", effort: "low" as const };
    f.fails = [undefined, textRefusal];
    const r = await save("PX-7", v, base, new Keys());
    expect(kinds()).toEqual(["edit-title", "edit-description"]);
    expect(r.events.map((e) => e.id.key)).toEqual([f.log[0].key]);

    f.log = [];
    const all = await save("PX-7", v, r.view, new Keys());
    expect(all.events.map((e) => e.id.key)).toEqual(f.log.map((s) => s.key));
    expect(all.events).toHaveLength(2);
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

  test("an unchanged locked field sends no command (R7.5)", async () => {
    const base = { ...item("PX-7"), locks: ["agent", "model", "effort"] as const } as ItemView;
    f.view = base;
    await save("PX-7", { ...fromView(base), title: "new" }, base, new Keys());
    expect(kinds()).toEqual(["edit-title"]);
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
