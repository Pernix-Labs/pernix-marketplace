import { describe, expect, test } from "vitest";
import { entry, needsBoard } from "../../e2e/fake/fixtures";
import type { Flag, FlagReason } from "../api";
import { group, needsGroups } from "./model";

const wh = (reason: FlagReason, raisedAt: number): Flag => ({
  kind: "waiting-human",
  reason,
  raisedAt,
});

describe("group", () => {
  test("the five waiting-human reasons", () => {
    expect(group("merge-permission")).toBe("merge");
    expect(group({ "doc-approval": "design" })).toBe("doc");
    expect(group("proposal")).toBe("proposal");
    expect(group({ "thread-turn": "th_1" })).toBe("thread");
    expect(group("agent-blocked")).toBe("blocked");
  });
  test("other reasons have no group", () => {
    expect(group("capacity")).toBeNull();
    expect(group({ "round-cap": "qa" })).toBeNull();
    expect(group("dag-cap")).toBeNull();
    expect(group("pr-conflict")).toBeNull();
  });
  test("a reason unknown at runtime has no group, so the page never indexes TITLES with it (F19)", () => {
    expect(group("new-reason" as never)).toBeNull();
    expect(group({ "new-reason": 1 } as never)).toBeNull();
  });
});

describe("needsGroups", () => {
  test("each item once, under its oldest waiting-human reason", () => {
    const e = entry(1, [
      wh("merge-permission", 300),
      wh({ "thread-turn": "th_9" }, 100),
      { kind: "waiting-foreman", reason: "proposal", raisedAt: 1 },
    ]);
    const g = needsGroups([e]);
    expect(g).toHaveLength(1);
    expect(g[0].group).toBe("thread");
    expect(g[0].rows[0].flag.raisedAt).toBe(100);
  });
  test("entries without waiting-human are left out", () => {
    expect(
      needsGroups([entry(1), entry(2, [{ kind: "paused", reason: "paused", raisedAt: 1 }])]),
    ).toEqual([]);
  });
  test("groups by oldest row, rows oldest first", () => {
    const g = needsGroups([
      entry(1, [wh("merge-permission", 50)]),
      entry(2, [wh("proposal", 20)]),
      entry(3, [wh("merge-permission", 10)]),
      entry(4, [wh("agent-blocked", 30)]),
    ]);
    expect(g.map((x) => x.group)).toEqual(["merge", "proposal", "blocked"]);
    expect(g[0].rows.map((r) => r.entry.id)).toEqual(["item-3", "item-1"]);
  });
  test("thread turns come first, also when newer than every other group", () => {
    const g = needsGroups([
      entry(1, [wh("merge-permission", 10)]),
      entry(2, [wh({ "thread-turn": "th_1" }, 90)]),
      entry(3, [wh("proposal", 20)]),
    ]);
    expect(g.map((x) => x.group)).toEqual(["thread", "merge", "proposal"]);
  });
  test("hrefs per group", () => {
    const g = needsGroups([
      entry(1, [wh("merge-permission", 1)]),
      entry(2, [wh({ "doc-approval": "tasks" }, 2)]),
      entry(3, [wh("proposal", 3)]),
      entry(4, [wh({ "thread-turn": "th_7" }, 4)]),
      entry(5, [wh("agent-blocked", 5)]),
    ]);
    expect(g.map((x) => x.rows[0].href)).toEqual([
      "/items/item-4/threads?thread=th_7",
      "/items/item-1",
      "/items/item-2/docs?doc=tasks",
      "/items/item-3",
      "/items/item-5/assignments",
    ]);
  });
  test("badge count equals the listed count, agent-blocked included", () => {
    const badge = needsBoard.entries.filter((e) =>
      e.flags.some((f) => f.kind === "waiting-human"),
    ).length;
    const g = needsGroups(needsBoard.entries);
    expect(g.reduce((n, x) => n + x.rows.length, 0)).toBe(badge);
    expect(g.map((x) => x.group).sort()).toEqual(["blocked", "doc", "merge", "proposal", "thread"]);
  });
  test("a row whose entry has a wait carries it, with the row link unchanged (D21)", () => {
    const wait = {
      role: "architect" as const,
      agent: "claude",
      model: "claude-opus-5-5",
      kind: "permission" as const,
      since: 30,
      terminal: "term_3f1c9a2e-0000-4000-8000-000000000001",
    };
    const g = needsGroups([
      { ...entry(4, [wh("agent-blocked", 30)]), wait },
      entry(5, [wh("proposal", 40)]),
    ]);
    expect(g[0].rows[0]).toMatchObject({ wait, href: "/items/item-4/assignments" });
    expect(g[1].rows[0].wait).toBeUndefined();
  });
});
