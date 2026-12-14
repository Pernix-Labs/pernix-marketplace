import type { VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { afterEach, expect, test, vi } from "vitest";
import type { ItemView, Needs, PreconditionReport } from "../api";

vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useBoard: () => ({
    entries: [
      { id: "it_1", type: "task", title: "Self" },
      { id: "it_2", type: "task", title: "Auto-watch on create" },
    ],
    at: 0,
  }),
}));

const { FailedDialog, InputDialog, failedRows, ready } = await import("./dialogs");
const { MoveTo, moveRows } = await import("./MoveTo");
type Gesture = import("./flow").Gesture;

const none: Needs = {
  reason: false,
  quote: false,
  override: false,
  confirmDrop: false,
  supersededBy: false,
  prRef: false,
};
const gesture = (targets: Gesture["targets"]): Gesture => ({
  id: "it_1",
  from: "planned",
  targets,
  item: null,
  failed: false,
  sub: () => () => {},
  close: () => {},
});
const targets: Gesture["targets"] = [
  { to: "abandoned", kind: "allowed", needs: { ...none, reason: true }, hint: "Asks for a reason" },
  { to: "draft", kind: "allowed", needs: none, hint: "Reopens scope" },
  { to: "code-review", kind: "rejected", text: "Only after In Progress" },
];
const html = (v: VNode) => renderToString(v);
const count = (s: string, re: RegExp) => s.match(re)?.length ?? 0;
const plain = (s: string) => s.replace(/<[^>]*>/g, "");
const mobile = (on: boolean) =>
  vi.stubGlobal("matchMedia", () => ({
    matches: on,
    addEventListener() {},
    removeEventListener() {},
  }));
afterEach(() => vi.unstubAllGlobals());

test("rows in status order: allowed with hint, rejected with rule text, current, unreachable absent", () => {
  expect(moveRows(gesture(null))).toBeNull();
  expect(moveRows(gesture(targets))).toEqual([
    { to: "draft", name: "Draft", text: "Reopens scope", state: "allowed", needs: none },
    { to: "planned", name: "Planned", text: "", state: "current" },
    { to: "code-review", name: "Code Review", text: "Only after In Progress", state: "rejected" },
    {
      to: "abandoned",
      name: "Abandoned",
      text: "Asks for a reason",
      state: "allowed",
      needs: { ...none, reason: true },
    },
  ]);
});

test("an assignee-needing target is an allowed row with the start hint (DS8)", () => {
  const n = { ...none, assignee: true };
  const rows = moveRows(
    gesture([
      { to: "in-progress", kind: "allowed", needs: n, hint: "Asks the foreman to start it" },
    ]),
  );
  expect(rows?.find((r) => r.to === "in-progress")).toEqual({
    to: "in-progress",
    name: "In Progress",
    text: "Asks the foreman to start it",
    state: "allowed",
    needs: n,
  });
});

const move = (t: Gesture["targets"], m: boolean) =>
  html(<MoveTo gesture={gesture(t)} mobile={m} onDone={() => {}} />);

test("desktop menu: skeleton while loading, then locked, checked and enabled rows", () => {
  const loading = move(null, false);
  expect(loading).toContain('class="px-mv-menu"');
  expect(loading).toContain('aria-busy="true"');
  expect(count(loading, /px-mv-row--skel/g)).toBe(3);
  const out = move(targets, false);
  expect(out).not.toContain("px-sheet");
  expect(out).toContain('role="menu"');
  expect(count(out, /aria-disabled="true"/g)).toBe(2); // rejected + current
  expect(count(out, /aria-checked="true"/g)).toBe(1);
  expect(out).toContain("Only after In Progress");
  expect(out).toContain('data-state="rejected"');
  expect(out).not.toContain("M6 4 L10 8 L6 12"); // no chevron on desktop
});

test("mobile sheet: title, subtitle id · type · status, chevrons on allowed rows", () => {
  const out = move(targets, true);
  expect(out).toContain("px-sheet");
  expect(out).not.toContain("px-mv-menu");
  expect(out).toContain("Move to…");
  expect(plain(out)).toContain("it_1 · Task · Planned");
  expect(out).toContain('aria-label="Copy it_1"');
  expect(count(out, /M6 4 L10 8 L6 12/g)).toBe(2);
});

test("primary enablement", () => {
  expect(ready("abandon", none, {})).toBe(false);
  expect(ready("abandon", none, { reason: "  " })).toBe(false);
  expect(ready("abandon", none, { reason: "dup" })).toBe(true);
  expect(ready("override", none, { reason: "cap" })).toBe(true);
  expect(ready("move-back", { ...none, confirmDrop: true }, {})).toBe(true);
  expect(ready("move-back", { ...none, reason: true }, {})).toBe(false);
  expect(ready("move-back", { ...none, quote: true }, { quote: "q" })).toBe(true);
  expect(ready("move-back", { ...none, prRef: true }, {})).toBe(false);
  expect(ready("move-back", { ...none, prRef: true }, { pr: 7 })).toBe(true);
});

const input = (kind: "abandon" | "override" | "move-back", needs = none, item?: ItemView) =>
  html(
    <InputDialog
      kind={kind}
      id="it_1"
      from={kind === "override" ? "code-review" : "in-progress"}
      to={kind === "abandon" ? "abandoned" : kind === "override" ? "in-progress" : "planned"}
      hold={kind === "override" ? "code-review" : undefined}
      needs={needs}
      item={item}
      onConfirm={() => {}}
      onClose={() => {}}
    />,
  );

test("dialog strings and disabled danger until a reason", () => {
  const ab = input("abandon");
  expect(ab).toContain("Abandon it_1?");
  expect(ab).toContain("It becomes read-only. Threads freeze and the assignment ends.");
  expect(ab).toContain("Superseded by (optional)");
  expect(ab).toContain('placeholder="Why drop it?"');
  expect(ab).toContain(">Choose an item</option>");
  expect(ab).toContain(">it_2 · Auto-watch on create</option>");
  expect(ab).not.toContain("it_1 · Self");
  expect(ab).toMatch(/px-btn--danger[^>]*disabled[^>]*>Abandon item</);
  const item = { review: { rejections: 3 }, qa: { rejections: 0 } } as ItemView;
  const ov = input("override", { ...none, override: true }, item);
  expect(ov).toContain("Override the round cap");
  expect(plain(ov)).toContain("Lets it_1 enter Code Review round 4.");
  expect(ov).toContain("Code Review rejected it 3 times. It now waits on the foreman.");
  expect(ov).toMatch(/px-btn--danger[^>]*disabled[^>]*>Override</);
  expect(input("override", { ...none, override: true })).toContain("px-skel");
  const back = input("move-back", { ...none, confirmDrop: true });
  expect(back).toContain("Move it_1 back to Planned?");
  expect(back).toContain("This drops the current assignment.");
  expect(back).not.toContain("Reason");
  expect(back).not.toContain("px-dialog__body");
  expect(back).toMatch(/px-btn--primary[^>]*>Move to Planned</);
  const agent = {
    assignee: { agent: { agent: "claude", model: "opus-5.5", handle: "term_8ca9cf" } },
  } as ItemView;
  const drop = input("move-back", { ...none, confirmDrop: true }, agent);
  expect(drop).toContain("px-assignee--full");
  expect(drop).toContain(
    "claude's assignment ends with reason dropped. The branch and its pushed commits stay.",
  );
  expect(input("move-back", none, agent)).not.toContain("assignment ends");
  const more = input("move-back", { ...none, reason: true, prRef: true });
  expect(more).not.toContain("This drops");
  expect(more).toContain("Reason");
  expect(more).toContain("PR number");
});

test("override reads the held stage from the wire, not the target status", () => {
  const item = { review: { rejections: 0 }, qa: { rejections: 2 } } as ItemView;
  const out = html(
    <InputDialog
      kind="override"
      id="it_1"
      from="qa"
      to="in-progress"
      hold="qa"
      needs={{ ...none, override: true, reason: true }}
      item={item}
      onConfirm={() => {}}
      onClose={() => {}}
    />,
  );
  expect(plain(out)).toContain("Lets it_1 enter QA round 3.");
  expect(out).toContain("QA rejected it 2 times. It now waits on the foreman.");
});

test("a forward move that needs input is titled 'Move <id> to <Status>?'", () => {
  const out = html(
    <InputDialog
      kind="move-back"
      id="it_1"
      from="qa"
      to="pr"
      needs={{ ...none, prRef: true }}
      onConfirm={() => {}}
      onClose={() => {}}
    />,
  );
  expect(out).toContain("Move it_1 to PR?");
  expect(out).not.toContain("back to");
  expect(out).toMatch(/px-btn--primary[^>]*>Move to PR</);
});

test("failed precondition shows the daemon's reason for the primary failure", () => {
  const r: PreconditionReport = {
    row: "T5",
    checked: ["assignee-resolved"],
    failed: ["assignee-resolved"],
    primary: "assignee-required",
  };
  const out = html(<FailedDialog id="it_1" to="in-progress" report={r} onClose={() => {}} />);
  expect(out).toContain("Needs an assignee. Assign it first, or ask the foreman to start it.");
});

test("MoveTo with a starting target opens its dialog directly", () => {
  const out = html(
    <MoveTo gesture={gesture(targets)} to="abandoned" mobile={false} onDone={() => {}} />,
  );
  expect(out).toContain("Abandon it_1?");
  expect(out).not.toContain('role="menu"');
});

test("MoveTo dialog shows its Skeleton until the gesture's item lands (DS8)", () => {
  const held: Gesture["targets"] = [
    {
      to: "in-progress",
      kind: "allowed",
      needs: { ...none, override: true, reason: true },
      hint: "",
      hold: "code-review",
    },
  ];
  const at = (item: ItemView | null) =>
    html(
      <MoveTo
        gesture={{ ...gesture(held), item }}
        to="in-progress"
        mobile={false}
        onDone={() => {}}
      />,
    );
  expect(at(null)).toContain("px-skel");
  const it = { review: { rejections: 3 }, qa: { rejections: 0 } } as unknown as ItemView;
  const out = at(it);
  expect(out).not.toContain("px-skel");
  expect(out).toContain("round 4");
});

test("failed precondition lists every checked pre with pass or fail", () => {
  const r: PreconditionReport = {
    row: "T3",
    checked: ["agent-set", "docs-approved"],
    failed: ["docs-approved"],
    primary: "agent-missing",
  };
  expect(failedRows(r)).toEqual([
    { text: ["An agent from the Pernix agent matrix"], pass: true },
    { text: ["Requirements, Design, Test cases and Tasks approved"], pass: false },
  ]);
  const out = html(<FailedDialog id="it_1" to="in-progress" report={r} onClose={() => {}} />);
  expect(out).toContain("Can't move to In Progress");
  expect(out).toContain("The daemon rejected the move. Nothing changed.");
  expect(plain(out)).toContain("Moving it_1 to In Progress needs:");
  expect(count(out, /px-mv-check--fail/g)).toBe(1);
  expect(out).toContain(">Got it<");
});

test("overlay variant: dialog on desktop, sheet with touch buttons on mobile", () => {
  mobile(false);
  const d = input("abandon");
  expect(d).toContain("px-dialog px-dialog--md");
  expect(d).not.toContain("px-btn--touch");
  mobile(true);
  const s = input("abandon");
  expect(s).toContain("px-sheet");
  expect(s).toContain("px-btn--touch");
  expect(s.indexOf("Abandon item<")).toBeLessThan(s.indexOf("Cancel<")); // primary first
});
