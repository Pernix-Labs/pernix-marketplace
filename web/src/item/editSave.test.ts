import { beforeEach, describe, expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { Applied, CommandKind, EventView, ItemView } from "../api";
import type { Fail, Result } from "../client/http";
import { fromView } from "../form/state";
import { changedTo, lockedIn, SAVE_FAILED } from "../form/text";
import { priorityLabel } from "../text/labels";

type Sent = { path: string; body: unknown; key: string };
const f = vi.hoisted(() => ({
  log: [] as Sent[],
  view: null as unknown as ItemView,
  /** Per command, in order: a failure to return, or undefined for 200. */
  fails: [] as (Fail | undefined)[],
}));

function apply(v: ItemView, c: CommandKind): ItemView {
  switch (c.kind) {
    case "edit-priority":
      return { ...v, priority: c.priority };
    case "edit-agent-model":
      return { ...v, agent: c.agent, model: c.model };
    case "edit-effort":
      return { ...v, effort: c.effort };
    default:
      return v;
  }
}

vi.mock("../client/routes", () => ({
  command: async (id: string, b: CommandKind, key: string): Promise<Result<Applied>> => {
    f.log.push({ path: id, body: b, key });
    const fail = f.fails.shift();
    if (fail) return { ok: false, fail };
    f.view = apply(f.view, b);
    return {
      ok: true,
      status: 200,
      value: {
        item: id,
        replayed: false,
        events: [{ id: { item: id, key, group: 0 } } as EventView],
        itemView: f.view,
      },
    };
  },
  item: async (): Promise<Result<ItemView>> => ({ ok: true, status: 200, value: f.view }),
}));

const { submit } = await import("./editSave");
const { Keys } = await import("../client/assign");

const net: Fail = { type: "network" };
const refuse = (detail: object): Fail => ({
  type: "api",
  status: 422,
  error: { kind: "rule", detail, message: "refused" } as never,
});
const effortRefused = refuse({
  "bad-request": { field: "effort", reason: "Effort is not set for this model." },
} as never);

const start = (): ItemView => ({ ...item("PX-7"), status: "planned", deps: [], skips: [] });
const kinds = () => f.log.map((s) => (s.body as { kind: string }).kind);

beforeEach(() => {
  f.log = [];
  f.fails = [];
  f.view = start();
});

describe("Save rules of an edited field", () => {
  test("a field equal to its base sends nothing and reads nothing", async () => {
    const base = fromView(start());
    const reads = vi.fn(async () => f.view);
    const r = await submit({
      fields: ["priority" as const],
      draft: { ...base },
      base,
      noted: false,
      view: f.view,
      keys: new Keys(),
      fresh: reads,
    });
    expect(r).toEqual({ view: null, events: [], msg: null, locked: null });
    expect(reads).not.toHaveBeenCalled();
    expect(f.log).toEqual([]);
  });

  test("a save gives back the events of its 200s, for useItem.set to order concurrent answers", async () => {
    const base = fromView(start());
    const r = await submit({
      fields: ["priority" as const],
      draft: { ...base, priority: "high" },
      base,
      noted: false,
      view: f.view,
      keys: new Keys(),
      fresh: async () => f.view,
    });
    expect(r.events.map((e) => e.id.key)).toEqual(f.log.map((s) => s.key));
    expect(r.events).toHaveLength(1);
  });

  test("a remote change to the field stops once, then the noted save sends", async () => {
    const base = fromView(start());
    const draft = { ...base, priority: "high" as const };
    f.view = { ...start(), priority: "low" };
    const args = {
      fields: ["priority" as const],
      draft,
      base,
      view: f.view,
      keys: new Keys(),
      fresh: async () => f.view,
    };
    const first = await submit({ ...args, noted: false });
    expect(first.msg).toEqual({ tone: "note", text: changedTo(priorityLabel("low")) });
    expect(f.log).toEqual([]);

    const second = await submit({ ...args, noted: true });
    expect(second.msg).toBeNull();
    expect(kinds()).toEqual(["edit-priority"]);
    expect(f.view.priority).toBe("high");
  });

  describe("once the note showed, the row's base is the latest view", () => {
    const base = { ...fromView(start()), priority: "medium" as const };
    const run = (priority: "medium" | "low", fresh = async () => f.view) =>
      submit({
        fields: ["priority" as const],
        draft: { ...base, priority },
        base,
        noted: true,
        view: { ...start(), priority: "low" },
        keys: new Keys(),
        fresh,
      });
    beforeEach(() => {
      f.view = { ...start(), priority: "low" };
    });

    test("a pick of the value at open sends it", async () => {
      const r = await run("medium");
      expect(r.msg).toBeNull();
      expect(f.log.map((s) => s.body)).toEqual([
        expect.objectContaining({ kind: "edit-priority", priority: "medium" }),
      ]);
    });

    test("a pick of the value shown now sends nothing and reads nothing", async () => {
      const reads = vi.fn(async () => f.view);
      expect(await run("low", reads)).toEqual({
        view: null,
        events: [],
        msg: null,
        locked: null,
      });
      expect(reads).not.toHaveBeenCalled();
      expect(f.log).toEqual([]);
    });

    test("a remote change between the pick and the send stops it with its note", async () => {
      f.view = { ...start(), priority: "high" };
      const r = await run("medium");
      expect(r.msg).toEqual({ tone: "note", text: changedTo(priorityLabel("high")) });
      expect(f.log).toEqual([]);
    });
  });

  test("a remote change to another field is kept and not sent", async () => {
    const base = fromView(start());
    const draft = { ...base, priority: "high" as const };
    f.view = { ...start(), title: "Remote" };
    const r = await submit({
      fields: ["priority" as const],
      draft,
      base,
      noted: false,
      view: f.view,
      keys: new Keys(),
      fresh: async () => f.view,
    });
    expect(r.msg).toBeNull();
    expect(kinds()).toEqual(["edit-priority"]);
    expect(r.view?.title).toBe("Remote");
  });

  test("a field locked since the editor opened sends nothing and reports the lock", async () => {
    const base = fromView(start());
    const draft = { ...base, priority: "high" as const };
    const latest: ItemView = { ...start(), status: "in-progress", locks: ["priority"] };
    f.view = latest;
    const r = await submit({
      fields: ["priority" as const],
      draft,
      base,
      noted: false,
      view: latest,
      keys: new Keys(),
      fresh: async () => latest,
    });
    expect(r).toEqual({
      view: latest,
      events: [],
      msg: null,
      locked: lockedIn(latest.status, latest.outcome),
    });
    expect(f.log).toEqual([]);
  });

  test("Agent and model partly stored: the stored part and the refusal both show", async () => {
    f.view = { ...start(), agent: "claude", model: "opus", effort: "medium" };
    const base = fromView(f.view);
    const draft = { ...base, agent: "codex", model: "", effort: "low" as const };
    f.fails = [undefined, effortRefused];
    const r = await submit({
      fields: ["agent" as const, "model" as const, "effort" as const],
      draft,
      base,
      noted: false,
      view: f.view,
      keys: new Keys(),
      fresh: async () => f.view,
    });
    expect(kinds()).toEqual(["edit-agent-model", "edit-effort"]);
    expect(r.msg).toEqual({
      tone: "error",
      text: "Effort is not set for this model. Saved: Agent and model. Not saved: Effort.",
    });
  });

  test("retry after a network failure sends the same command with the same key", async () => {
    const base = fromView(start());
    const draft = { ...base, priority: "high" as const };
    const keys = new Keys();
    const args = {
      fields: ["priority" as const],
      draft,
      base,
      noted: false,
      view: f.view,
      keys,
      fresh: async () => f.view,
    };
    f.fails = [net];
    const first = await submit(args);
    expect(first.msg).toEqual({ tone: "error", text: SAVE_FAILED });

    const retry = await submit(args);
    expect(retry.msg).toBeNull();
    expect(f.log).toHaveLength(2);
    expect(f.log[1].key).toBe(f.log[0].key);
  });
});
