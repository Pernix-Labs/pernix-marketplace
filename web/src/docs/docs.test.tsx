import { renderToString } from "preact-render-to-string";
import { afterEach, expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import { MIX_LINES } from "../../e2e/fake/mix";
import type { Approval, DocGate, DocState, ItemView } from "../api";
import type { RenderedState } from "./rendered";

const NOW = new Date(2026, 10, 16, 12, 0).getTime();
const f = vi.hoisted(() => ({
  url: "/items/it_0123456789/docs",
  mobile: false,
  body: { state: "loading" } as RenderedState,
  asked: [] as (string | null)[],
}));
vi.mock("../router", async (orig) => ({
  ...(await orig<typeof import("../router")>()),
  useRoute: () => ({ url: f.url }),
  navigate: vi.fn(),
}));
vi.mock("../ui/media", () => ({ useMobile: () => f.mobile, isMac: () => false }));
vi.mock("../time", async (orig) => ({
  ...(await orig<typeof import("../time")>()),
  useNow: () => NOW,
}));
vi.mock("./rendered", () => ({
  useRendered: (_: string, at: string | null) => {
    f.asked.push(at);
    return f.body;
  },
}));
const { DocsTab } = await import("./DocsTab");

const ID = "it_0123456789";
const AT = new Date(2026, 10, 15, 16, 20).getTime();
const HASH = `sha256:8c03d1e${"0".repeat(57)}`;
const ds = (gate: DocGate, n: string, o: Partial<DocState> = {}): DocState => ({
  gate,
  current: gate === "missing" ? null : `at_${n}`,
  submittedAt: null,
  approval: null,
  changesOn: null,
  ...o,
});
const approval = (o: Partial<Approval> = {}): Approval => ({
  by: "human",
  via: "ui",
  quote: null,
  at: AT,
  hash: HASH,
  ...o,
});
const spec = (r: DocState, d: DocState, t: DocState, o: Partial<ItemView> = {}): ItemView => ({
  ...item(ID),
  type: "spec",
  status: "specifying",
  agent: "claude",
  docs: [r, d, ds("missing", "c"), t],
  ...o,
});
const base = () =>
  spec(
    ds("approved", "req", { approval: approval() }),
    ds("pending-review", "design", { submittedAt: NOW - 3 * 3_600_000 }),
    ds("missing", "tasks"),
  );
const tab = (v: ItemView, url = `/items/${ID}/docs`) => {
  f.url = url;
  return renderToString(<DocsTab view={v} set={() => {}} fresh={async () => null} />);
};

afterEach(() => {
  f.mobile = false;
  f.body = { state: "loading" };
  f.asked = [];
});

test("switcher: letters, gate pips, aria-current on the default doc (first pending review)", () => {
  const h = tab(base());
  expect(h).toContain('<span class="px-pip px-pip--approved">R</span>Requirements');
  expect(h).toContain('<span class="px-pip px-pip--pending-review">D</span>Design');
  expect(h).toContain('<span class="px-pip px-pip--missing">T</span>Tasks');
  expect(h).toMatch(/href="\/items\/it_0123456789\/docs\?doc=design"[^>]*aria-current="page"/);
  expect(h.match(/aria-current/g)).toHaveLength(1);
  expect(f.asked).toEqual(["at_design"]);
});

test("?doc picks the doc; unknown falls back to the default", () => {
  tab(base(), `/items/${ID}/docs?doc=requirements`);
  tab(base(), `/items/${ID}/docs?doc=bogus`);
  expect(f.asked).toEqual(["at_req", "at_design"]);
});

test("body: skeleton, html, failure with Retry", () => {
  expect(tab(base())).toContain('aria-busy="true"');
  f.body = { state: "ok", html: "<h1>Design</h1>", lines: 1 };
  expect(tab(base())).toContain('<div class="px-md"><h1>Design</h1></div>');
  f.body = { state: "failed", retry() {} };
  const h = tab(base());
  expect(h).toContain("Couldn't load this doc.");
  expect(h).toContain("Retry");
});

test("rendered html passed through unchanged", () => {
  f.body = { state: "ok", html: MIX_LINES, lines: 48 };
  expect(tab(base())).toContain(`<div class="px-md">${MIX_LINES}</div>`);
});

test("pending review and writable: Request changes links to the annotation view, Approve slot disabled", () => {
  const h = tab(base());
  expect(h).toContain("Pending review");
  expect(h).toContain("Submitted · 3h ago · waits for you");
  expect(h).toMatch(/href="\/items\/it_0123456789\/attachments\/at_design"[^>]*>Request changes/);
  expect(h).toMatch(/<button[^>]*disabled[^>]*>Approve<\/button>/);
});

test("read-only hides Request changes and shows the Info banner", () => {
  const ro = tab({ ...base(), writable: false });
  expect(ro).not.toContain("Request changes");
  expect(ro).toContain("This item is on another login's board.");
  expect(tab({ ...base(), status: "done" })).not.toContain("Request changes");
});

test("every record line renders", () => {
  const rec = (d: DocState, o: Partial<ItemView> = {}) =>
    tab(spec(ds("approved", "req"), d, ds("missing", "tasks"), o), `/items/${ID}/docs?doc=design`);
  expect(rec(ds("approved", "d", { approval: approval() }))).toMatch(
    /Approved by you · 15 Nov 16:20 · in the UI · hash [\s\S]*8c03d1e/,
  );
  expect(rec(ds("approved", "d", { approval: approval({ via: "cli" }) }))).toMatch(
    /in the CLI · hash [\s\S]*8c03d1e/,
  );
  const verbal = rec(
    ds("approved", "d", { approval: approval({ by: "foreman", via: "verbal", quote: "go" }) }),
  );
  expect(verbal).toContain("Approved verbally");
  expect(verbal).toContain("Approved by the foreman for you · quote: “go” · 15 Nov 16:20");
  expect(
    rec(ds("approved", "d", { approval: approval({ by: "foreman", via: "auto-approve" }) })),
  ).toContain("Approved by the foreman · auto approve · 15 Nov 16:20");
  const cr = rec(ds("changes-requested", "d", { changesOn: "at_d" }), {
    submissions: [{ id: "sb_1", by: "human", at: NOW - 60_000, target: "at_d", notes: ["a", "b"] }],
  });
  expect(cr).toContain("You requested changes with 2 notes · 11:59 · ");
  expect(cr).toContain('<a href="/items/it_0123456789/attachments/at_d">open the notes</a>');
});

test("missing doc: comes-after empty state with Open previous; Requirements has no action", () => {
  const h = tab(base(), `/items/${ID}/docs?doc=tasks`);
  expect(h).toContain("Tasks comes after Design");
  expect(h).toContain(
    "Claude writes Tasks once Design is approved. Approval goes Requirements, then Design, then Test cases and Tasks.",
  );
  expect(h).toMatch(/href="\/items\/it_0123456789\/docs\?doc=design"[^>]*>Open design/);
  expect(h).not.toContain("px-dochead__head");
  const none = spec(ds("missing", "r"), ds("missing", "d"), ds("missing", "t"));
  const r = tab(none);
  expect(r).toContain("No requirements yet.");
  expect(r).not.toContain("px-empty__action");
});

test("Task: the docs switch holds only Test cases, its empty state names it (R3.1)", () => {
  const m = ds("missing", "x");
  const h = tab({ ...spec(m, m, m), type: "task", needsQa: true });
  expect(h).toMatch(/px-docswitch[\s\S]*Test cases/);
  expect(h).not.toContain("doc=requirements");
  expect(h).toContain("No test cases yet.");
});

test("Task: no spec docs, link to Overview", () => {
  const h = tab({ ...item(ID), docs: null });
  expect(h).toContain("This item has no spec docs.");
  expect(h).toMatch(/href="\/items\/it_0123456789"[^>]*>Go to overview/);
  expect(h).not.toContain("px-docswitch");
});

test("Task without QA declared yes: a docs slot but no kinds shows the empty state", () => {
  const m = ds("missing", "x");
  const h = tab({ ...spec(m, m, m), type: "task", needsQa: undefined });
  expect(h).toContain("This item has no spec docs.");
  expect(h).not.toContain("px-docswitch");
});

const dag = (approved: number, total: number): NonNullable<ItemView["dag"]> => ({
  from: "tasks.md",
  at: AT,
  approved,
  total,
  lost: [],
  coords: [],
});
const tasks = (o: Partial<ItemView> = {}) =>
  tab(
    spec(
      ds("approved", "req", { approval: approval() }),
      ds("approved", "design", { approval: approval() }),
      ds("approved", "tasks", { approval: approval() }),
      { status: "in-progress", ...o },
    ),
    `/items/${ID}/docs?doc=tasks`,
  );

test("Tasks record ends with the DAG count; none without dag; other docs never count", () => {
  expect(tasks({ dag: dag(2, 5) })).toMatch(/8c03d1e[\s\S]* · 2 of 5 done<\/p>/);
  expect(tasks()).not.toContain(" done</p>");
  const design = spec(
    ds("approved", "req"),
    ds("approved", "design", { approval: approval() }),
    ds("approved", "tasks"),
    { dag: dag(2, 5) },
  );
  expect(tab(design, `/items/${ID}/docs?doc=design`)).not.toContain("of 5 done");
});

test("ticked boxes never count and the rendered markdown is unchanged", () => {
  const html =
    '<ul><li><input type="checkbox" checked disabled> one</li><li><input type="checkbox" checked disabled> two</li></ul>';
  f.body = { state: "ok", html, lines: 2 };
  const h = tasks({ dag: dag(0, 2) });
  expect(h).toContain("· 0 of 2 done</p>");
  expect(h).toContain(`<div class="px-md">${html}</div>`);
});

test("the Docs tab is a page section, not a dialog (R4.1 amended)", () => {
  const h = tab(base(), `/items/${ID}/docs?doc=requirements`);
  expect(h).toContain('<section class="px-docs" aria-label="Docs">');
  expect(h).not.toContain('role="dialog"');
  expect(h).not.toContain("px-docs-dialog");
});

test("an earlier doc changed: an info banner on the doc it is about only (R1.7, C6)", () => {
  const v: ItemView = { ...base(), standing: { decisions: ["design"] } };
  expect(tab(v, `/items/${ID}/docs?doc=design`)).toContain(
    "An earlier doc changed. The coordinator decides whether this doc still fits.",
  );
  expect(tab(v, `/items/${ID}/docs?doc=requirements`)).not.toContain("An earlier doc changed");
});

test("QA skipped: test cases waiting for approval say no approval is needed, on them only (R1.7, C6)", () => {
  const t = ds("pending-review", "tests", { submittedAt: NOW - 3_600_000 });
  const v: ItemView = {
    ...spec(ds("approved", "req", { approval: approval() }), ds("missing", "design"), t),
    docs: [
      ds("approved", "req", { approval: approval() }),
      ds("missing", "design"),
      t,
      ds("missing", "tasks"),
    ],
    skips: ["qa"],
    type: "task",
    needsQa: true,
  };
  expect(tab(v, `/items/${ID}/docs?doc=test-cases`)).toContain(
    "QA is skipped, so the test cases need no approval.",
  );
  expect(tab({ ...v, skips: [] }, `/items/${ID}/docs?doc=test-cases`)).not.toContain(
    "QA is skipped",
  );
});
