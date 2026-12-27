import type { VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { ItemView } from "../api";

const H = vi.hoisted(() => ({ writable: true }));
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: H.writable, system: null }),
}));

const { Details, rowState } = await import("./Details");

const ID = "it_0123456789";
const v = (o: Partial<ItemView> = {}): ItemView => ({
  ...item(ID),
  type: "spec",
  writable: true,
  status: "planned",
  ...o,
});
const html = (n: VNode) => renderToString(n);
const ROWS = ["type", "category", "priority", "size", "agent", "skips"] as const;
/** The `<dd>` of row `k`, from the Details panel. */
const dd = (s: string, k: string) =>
  s.match(new RegExp(`<dt class="px-kv__key">${k}</dt><dd[^>]*>(.*?)</dd>`))?.[1] ?? null;
const lockLines = (s: string) =>
  [...s.matchAll(/<p class="px-kvs__lock" aria-hidden="true">([^<]*)<\/p>/g)].map((m) => m[1]);

beforeEach(() => {
  H.writable = true;
});

describe("Details rows at rest", () => {
  test("row state per type: a Task's Size and a Spike's Skips are plain, the rest are value buttons", () => {
    for (const type of ["task", "spec", "spike"] as const) {
      const view = v({ type });
      const plain = (k: string) =>
        (k === "size" && type === "task") || (k === "skips" && type === "spike");
      for (const k of ROWS) expect(rowState(view, k)).toBe(plain(k) ? "plain" : "editable");
      for (const mobile of [false, true]) {
        const s = html(<Details view={view} system={null} mobile={mobile} />);
        expect(dd(s, "Type")).toContain('aria-label="Type: ');
        expect(dd(s, "Size")?.includes("<button")).toBe(type !== "task");
        expect(dd(s, "Skips")?.includes("<button")).toBe(type !== "spike");
        // D5: phone shows Agent and model too; Repo, Branch, Created stay desktop only.
        expect(dd(s, "Agent and model")).toContain('aria-label="Agent and model: No agent"');
        for (const k of ["Repo", "Branch", "Created"]) expect(dd(s, k) === null).toBe(mobile);
      }
    }
  });
  test("lock: locked values are text with the reason for screen readers, no control", () => {
    const view = v({ status: "in-progress", locks: ["type", "effort"] });
    expect(rowState(view, "type")).toEqual({ locked: "Locked in In Progress." });
    expect(rowState(view, "agent")).toEqual({ locked: "Locked in In Progress." });
    expect(rowState(view, "priority")).toBe("editable");
    const s = html(<Details view={view} system={null} />);
    expect(dd(s, "Type")).toBe('Spec<span class="px-sr-only"> Locked in In Progress.</span>');
    expect(dd(s, "Agent and model")).toBe(
      '<span class="px-agent px-agent--sm" title="No agent" data-tip="No agent"><span class="px-agent__tile" aria-hidden="true"><span class="px-avatar px-avatar--sm px-avatar--empty" aria-hidden="true"></span></span><span class="px-agent__text"><span class="px-agent__lines" aria-hidden="true"><span class="px-agent__line"><span class="px-agent__name">No agent</span></span></span></span><span class="px-sr-only">No agent</span></span><span class="px-sr-only"> Locked in In Progress.</span>',
    );
    expect(dd(s, "Priority")).toContain("<button");
  });
  for (const [name, o] of [
    ["terminal Done", { status: "done" }],
    ["terminal Abandoned", { status: "abandoned", outcome: "dropped" }],
    ["other login", { writable: false }],
  ] as const)
    test(`${name}: every value plain, no reason, no lock line`, () => {
      const view = v({ ...o, type: "task", needsQa: true, locks: ["type", "needs-qa"] });
      for (const k of [...ROWS, "needsQa"] as const) expect(rowState(view, k)).toBe("plain");
      const s = html(<Details view={view} system={null} />);
      expect(s.slice(0, s.indexOf("Approvals</h2>"))).not.toContain("<button");
      expect(s).not.toContain('px-sr-only"> Locked');
      expect(lockLines(s)).toEqual([]);
      expect(dd(s, "QA")).toBe("Needs QA");
    });
  test("offline: value buttons are disabled and say Reconnect to save.", () => {
    H.writable = false;
    const s = html(<Details view={v()} system={null} />);
    for (const k of ["Type", "Category", "Priority", "Size", "Agent and model", "Skips"])
      expect(dd(s, k)).toMatch(/<button[^>]* disabled title="Reconnect to save\."/);
    const qa = html(<Details view={v({ type: "task" })} system={null} />);
    expect(dd(qa, "QA")).toMatch(/^<div title="Reconnect to save\.">/);
  });
  test("lock line: one line per reason, names in row order; learned locks join by text", () => {
    const view = v({
      type: "task",
      status: "qa",
      needsQa: true,
      locks: ["needs-qa", "model", { skip: "code-review" }, "type"],
    });
    expect(lockLines(html(<Details view={view} system={null} />))).toEqual([
      "Type, Agent and model, Skips, QA: Locked in QA.",
    ]);
    const learned = new Map([["priority", "Locked in Code Review."] as const]);
    expect(rowState(view, "priority", learned)).toEqual({ locked: "Locked in Code Review." });
    expect(rowState(view, "category", learned)).toBe("editable");
    // The served lock wins: a lock learned in an earlier status does not keep its old reason.
    expect(rowState(view, "type", new Map([["type", "Locked in Specifying."] as const]))).toEqual({
      locked: "Locked in QA.",
    });
  });
  test("a Spike's skips are plain without a reason, though served locked", () => {
    const view = v({
      type: "spike",
      status: "in-progress",
      locks: [{ skip: "code-review" }, { skip: "qa" }, { skip: "pr" }],
    });
    expect(rowState(view, "skips")).toBe("plain");
    const s = html(<Details view={view} system={null} />);
    expect(dd(s, "Skips")).not.toContain("px-sr-only");
    expect(lockLines(s)).toEqual([]);
  });
});
