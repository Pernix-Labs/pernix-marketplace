import { beforeEach, describe, expect, test, vi } from "vitest";
import { assignment, item } from "../../e2e/fake/fixtures";
import type { CommandKind, Effort, EndReason, LivenessState } from "../api";
import { READ_ONLY, RECONNECT } from "../threads/title";

const H = vi.hoisted(() => ({
  sent: [] as { id: string; body: unknown; key: string }[],
  replies: [] as unknown[],
}));
const L = vi.hoisted(() => ({
  ev: [] as ((e: { id: { item: string; key?: string } }) => void)[],
  resync: [] as (() => void)[],
}));
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  subscribe: (fn: (typeof L.ev)[number]) => L.ev.push(fn),
  onResync: (fn: () => void) => L.resync.push(fn),
}));
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: async (id: string, body: unknown, key: string) => {
    H.sent.push({ id, body, key });
    return H.replies.shift() ?? { ok: true, status: 200, value: {} };
  },
}));

const {
  attempts,
  canStart,
  endText,
  isGone,
  livenessLine,
  offReason,
  openAssignment,
  sendApplied,
  sendCommand,
} = await import("./model");

const NOW = 1_795_000_000_000;
const MIN = 60_000;

describe("livenessLine", () => {
  test.each<[LivenessState, string]>([
    ["working", "working · 12m"],
    ["idle", "idle · 12m"],
    ["blocked", "blocked · 12m"],
    ["gone", "gone · 12m"],
  ])("%s: state word, age since", (state, line) => {
    const a = assignment({
      liveness: { state, since: NOW - 12 * MIN, heartbeat: null, observedAgeMs: null },
    });
    expect(livenessLine(a, NOW)).toBe(line);
  });
  test("Orca not answering: last value plus CL12 suffix", () => {
    const a = assignment({
      liveness: {
        state: "working",
        since: NOW - 12 * MIN,
        heartbeat: null,
        observedAgeMs: 4 * MIN,
      },
    });
    expect(livenessLine(a, NOW)).toBe("working · 12m · as of 4m ago");
  });
  test("unknown or absent: CL11, no state word", () => {
    const unknown = assignment({
      liveness: { state: "unknown", since: NOW, heartbeat: null, observedAgeMs: null },
    });
    expect(livenessLine(unknown, NOW)).toBe("no recent status");
    expect(livenessLine(assignment({ liveness: undefined }), NOW)).toBe("no recent status");
  });
});

describe("endText", () => {
  const end = (reason: EndReason, cause: string | null = null) => ({ at: NOW, reason, cause });
  test("CL45 per end reason", () => {
    expect(endText(null)).toBe("Running");
    expect(endText(end("done"))).toBe("Done");
    expect(endText(end("dropped"))).toBe("Dropped");
    expect(endText(end("superseded"))).toBe("Superseded");
    expect(endText(end("failed"))).toBe("Failed");
    expect(endText(end("failed", "dispatch lost on restart"))).toBe(
      "Failed: dispatch lost on restart",
    );
  });
});

describe("attempts", () => {
  test("numbered oldest = 1, listed newest first", () => {
    const first = assignment({ dispatch: "ctx_1" });
    const second = assignment({ dispatch: "ctx_2" });
    const list = attempts({ ...item("it_1"), assignments: [first, second] });
    expect(list.map((x) => [x.n, x.a.dispatch])).toEqual([
      [2, "ctx_2"],
      [1, "ctx_1"],
    ]);
  });
});

describe("sendCommand keys (DS14, R13.2)", () => {
  const net = { ok: false, fail: { type: "network" } };
  const err500 = {
    ok: false,
    fail: { type: "api", status: 500, error: { kind: "internal", detail: {}, message: "x" } },
  };
  const ok = (itemView: unknown, replayed = false) => ({
    ok: true,
    status: 200,
    value: { item: "it_k", replayed, events: [], itemView },
  });
  beforeEach(() => {
    H.sent = [];
    H.replies = [];
  });
  test("a failed press keeps its key for the next press; a new key only after success", async () => {
    const body = { kind: "request-start" } as const;
    H.replies = [net, net];
    expect(await sendCommand("it_k", body, "failed")).toEqual({ ok: false, error: "failed" });
    H.replies = [err500];
    await sendCommand("it_k", body, "failed");
    H.replies = [ok(null)];
    expect((await sendCommand("it_k", body, "failed")).ok).toBe(true);
    await sendCommand("it_k", body, "failed");
    const keys = H.sent.map((x) => x.key);
    expect(new Set(keys.slice(0, 4)).size).toBe(1);
    expect(keys[4]).not.toBe(keys[0]);
  });
  test("keys are per item and body", async () => {
    H.replies = [net, net, net, net];
    await sendCommand("it_a", { kind: "request-start" }, "f");
    await sendCommand("it_b", { kind: "request-start" }, "f");
    expect(H.sent[0].key).not.toBe(H.sent[2].key);
    H.replies = [ok(null), ok(null)];
    await sendCommand("it_a", { kind: "edit-effort", effort: null }, "f");
    expect(H.sent[4].key).not.toBe(H.sent[0].key);
  });
  test("review 2 F2: a held key survives only while the item is unchanged", async () => {
    const body = { kind: "request-start" } as const;
    H.replies = [net, net, net, net, net, net];
    await sendCommand("it_h", body, "f");
    await sendCommand("it_o", body, "f");
    for (const fn of L.ev) fn({ id: { item: "it_h" } });
    await sendCommand("it_h", body, "f");
    await sendCommand("it_o", body, "f");
    const k = H.sent.map((x) => x.key);
    expect(k[4]).not.toBe(k[0]);
    expect(k[6]).toBe(k[2]);
    H.replies = [net, net];
    for (const fn of L.resync) fn();
    await sendCommand("it_o", body, "f");
    expect(H.sent[8].key).not.toBe(k[2]);
  });
  test("fix r2: the event a held key produced keeps the item's keys", async () => {
    const body = { kind: "request-start" } as const;
    H.replies = [net, net, net, net];
    await sendCommand("it_s", body, "f");
    const k = H.sent[0].key;
    for (const fn of L.ev) fn({ id: { item: "it_s", key: k } });
    await sendCommand("it_s", body, "f");
    expect(H.sent[2].key).toBe(k);
    for (const fn of L.ev) fn({ id: { item: "it_s", key: "other" } });
    await sendCommand("it_s", body, "f");
    expect(H.sent[4]?.key).not.toBe(k);
  });
  const qa = (effort: Effort | null): CommandKind => ({
    kind: "set-role-agent",
    role: "qa",
    entry: effort === null ? null : { agent: "claude", model: "sonnet", effort },
    quote: null,
  });
  /** Whether `first`, sent again after its replies were lost and `later` went out, reuses its key. */
  const reuses = async (
    first: CommandKind,
    later: CommandKind,
    replies: unknown[],
    laterOn = "it_u",
  ) => {
    H.sent = [];
    H.replies = [net, net, ...replies];
    await sendCommand("it_u", first, "f");
    await sendCommand(laterOn, later, "f");
    await sendCommand("it_u", first, "f");
    return H.sent.at(-1)?.key === H.sent[0].key;
  };
  test.each<[string, CommandKind, CommandKind]>([
    ["role entry", qa("high"), qa(null)],
    [
      "agent and model",
      { kind: "edit-agent-model", agent: "claude", model: "sonnet" },
      { kind: "edit-agent-model", agent: null, model: null },
    ],
    ["effort", { kind: "edit-effort", effort: "high" }, { kind: "edit-effort", effort: null }],
    ["start request", { kind: "request-start" }, { kind: "cancel-start-request", reason: null }],
    ["merge approval", { kind: "grant-merge" }, { kind: "revoke-merge" }],
  ])("review 4 F9: %s: a later command for the same setting ends the held key", async (_, a, b) => {
    expect(await reuses(a, b, [ok(null)])).toBe(false);
    // The later command may have landed too when its reply is lost.
    expect(await reuses(b, a, [net, net])).toBe(false);
  });
  test("review 4 F9: a command for another setting, role or item keeps the held key", async () => {
    const effort: CommandKind = { kind: "edit-effort", effort: "high" };
    expect(await reuses(qa("high"), effort, [ok(null)])).toBe(true);
    const product = { ...qa(null), role: "product" } as CommandKind;
    expect(await reuses(qa("high"), product, [ok(null)])).toBe(true);
    expect(await reuses(qa("high"), qa(null), [ok(null)], "it_v")).toBe(true);
  });
  test("replayed with no itemView is a success (R13.2, F12)", async () => {
    H.replies = [ok(null, true)];
    const r = await sendCommand("it_r", { kind: "cancel-start-request", reason: null }, "f");
    expect(r).toEqual({
      ok: true,
      applied: { item: "it_k", replayed: true, events: [], itemView: null },
    });
  });
});

describe("open assignment, gone and off reason (F26)", () => {
  const gone = assignment({
    liveness: { state: "gone", since: 0, heartbeat: null, observedAgeMs: null },
  });
  const ended = { ...assignment(), end: { at: 1, reason: "done" as const, cause: null } };
  test("openAssignment is the one with no end", () => {
    expect(openAssignment({ ...item("it_1"), assignments: [ended, gone] })).toBe(gone);
    expect(openAssignment({ ...item("it_1"), assignments: [ended] })).toBeUndefined();
  });
  test("isGone: open record gone, or the terminal-gone flag", () => {
    expect(isGone({ ...item("it_1"), assignments: [gone] })).toBe(true);
    expect(isGone({ ...item("it_1"), assignments: [ended] })).toBe(false);
    const flag = { kind: "attention" as const, reason: "terminal-gone" as const, raisedAt: 0 };
    expect(isGone({ ...item("it_1"), flags: [flag] })).toBe(true);
  });
  test("offReason: read-only item first, then reconnect", () => {
    const v = item("it_1");
    expect(offReason({ ...v, writable: false }, true, null)).toBe(READ_ONLY);
    expect(offReason({ ...v, writable: true }, false, null)).toBe(RECONNECT);
    expect(offReason({ ...v, writable: true }, true, null)).toBeUndefined();
  });
});

describe("sendApplied (review 2 F8)", () => {
  test("200: the daemon's view, else a re-read, then the done text", async () => {
    const set = vi.fn();
    const fresh = vi.fn();
    const say = vi.fn();
    const v = { id: "it_s" };
    H.replies = [{ ok: true, status: 200, value: { item: "it_s", events: [], itemView: v } }];
    expect(
      await sendApplied("it_s", { kind: "request-start" }, "f", { set, fresh, say }, "Done."),
    ).toBe(true);
    expect(set).toHaveBeenCalledWith(v, []);
    H.replies = [{ ok: true, status: 200, value: { item: "it_s", events: [], itemView: null } }];
    await sendApplied("it_s", { kind: "request-start" }, "f", { set, fresh, say }, "Done.");
    expect(fresh).toHaveBeenCalledTimes(1);
    expect(say.mock.calls).toEqual([["Done."], ["Done."]]);
  });
  test("failure: toast and the error text; no view applied", async () => {
    const set = vi.fn();
    const say = vi.fn();
    H.replies = [
      { ok: false, fail: { type: "network" } },
      { ok: false, fail: { type: "network" } },
    ];
    expect(await sendApplied("it_f", { kind: "request-start" }, "Couldn't.", { set, say })).toBe(
      false,
    );
    expect(set).not.toHaveBeenCalled();
    expect(say).toHaveBeenCalledWith("Couldn't.");
  });
});

describe("canStart (review 2 F10)", () => {
  test("Planned, not held by you, no open assignment", () => {
    const v = item("it_c");
    expect(canStart({ ...v, status: "planned", assignee: "none", assignments: [] })).toBe(true);
    expect(canStart({ ...v, status: "planned", assignee: "human", assignments: [] })).toBe(false);
    expect(canStart({ ...v, status: "in-progress", assignee: "none", assignments: [] })).toBe(
      false,
    );
    expect(
      canStart({ ...v, status: "planned", assignee: "none", assignments: [assignment({})] }),
    ).toBe(false);
  });
});
