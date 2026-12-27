import { renderToString } from "preact-render-to-string";
import { afterEach, expect, test, vi } from "vitest";
import { attachment, item } from "../../e2e/fake/fixtures";
import { MIX_LINES } from "../../e2e/fake/mix";
import type { ItemView } from "../api";
import type { RenderedState } from "../docs/rendered";

const f = vi.hoisted(() => ({
  url: "/items/it_0123456789/reports",
  mobile: false,
  body: { state: "loading" } as RenderedState,
  asked: [] as (string | null)[],
  nav: [] as [string, unknown][],
}));
vi.mock("../router", async (orig) => ({
  ...(await orig<typeof import("../router")>()),
  useRoute: () => ({ url: f.url }),
  navigate: (to: string, o: unknown) => f.nav.push([to, o]),
}));
vi.mock("../ui/media", () => ({ useMobile: () => f.mobile, isMac: () => false }));
vi.mock("../docs/rendered", () => ({
  useRendered: (_: string, at: string | null) => {
    f.asked.push(at);
    return f.body;
  },
}));
const { ReportsTab } = await import("./ReportsTab");
const { isCasePath } = await import("./RunTable");

const ID = "it_0123456789";
const CODEX = {
  agent: { handle: "h2", agent: "codex", model: "gpt-5.5", foreman: false },
} as const;
const r1 = attachment({
  id: "at_review0001",
  name: "review-1.md",
  kind: { "review-report": 1 },
  at: 1,
});
const cr = attachment({ id: "at_casesrv01", kind: "qa-case-review", at: 2 });
const cases = attachment({ id: "at_qacases01", name: "cases.md", kind: "qa-cases", at: 0 });
const run1 = attachment({ id: "at_qarun0001", name: "qa-run-1.md", kind: "qa-run", at: 4 });
const base = item(ID);
const full: ItemView = {
  ...base,
  attachments: [cases, r1, cr, run1],
  review: {
    ...base.review,
    rounds: [
      { n: 1, from: null, to: "a", report: r1.id, reviewer: CODEX, verdict: "changes-requested" },
      { n: 2, from: "a", to: "b", report: null, reviewer: CODEX, verdict: null },
    ],
  },
  qa: {
    ...base.qa,
    phase: "execution",
    caseAuthor: CODEX,
    caseReviewer: "human",
    cases: cases.id,
    caseVerdict: "pass",
    runs: [
      {
        attachment: run1.id,
        by: CODEX,
        head: "9d41ac7ffff",
        at: 4,
        cases: [
          { case: "TC-01", outcome: "pass", waiver: null },
          { case: "TC-03", outcome: { fail: "code" }, waiver: null },
          {
            case: "TC-06",
            outcome: { fail: "env" },
            waiver: { reason: "Needs the Windows host.", followUp: "it_7e21b9c044" },
          },
          { case: "TC-07", outcome: "blocked", waiver: null },
        ],
      },
    ],
  },
};
const tab = (v: ItemView, url = `/items/${ID}/reports`) => {
  f.url = url;
  return renderToString(<ReportsTab view={v} set={() => {}} fresh={async () => null} />);
};

afterEach(() => {
  f.mobile = false;
  f.body = { state: "loading" };
  f.asked = [];
  f.nav = [];
});

test("rows: rounds, Running round without a link, QA phase 1 and run rows", () => {
  const h = tab(full);
  expect(h).toContain("Round 1");
  expect(h).toContain('<span class="px-result px-result--fail">Changes requested</span>');
  expect(h).toContain("review-1.md · ");
  expect(h).toContain(`href="/items/${ID}/reports?report=at_review0001"`);
  expect(h).toMatch(
    /<div class="px-rlist__row"><span class="px-rlist__head">Round 2<span class="px-result px-result--running">Running<\/span>/,
  );
  expect(h).toContain("Phase 1 · cases");
  expect(h).toContain("Reviewed by you");
  expect(h).toContain("cases.md");
  expect(h).toContain("Phase 2 · run 1");
  expect(h).toContain('<span class="px-result px-result--fail">FAIL</span>');
  expect(h.replace(/<[^>]*>/g, "")).toContain("Head 9d41ac7");
  expect(h).toContain('aria-label="Copy 9d41ac7ffff"');
});

test("F1: a row's link holds its name only; the terminal and copy buttons sit beside it", () => {
  const h = tab({ ...full, qa: { ...full.qa, caseReviewer: CODEX } });
  const links = [...h.matchAll(/<a [^>]*report=[^>]*>(.*?)<\/a>/g)].map((m) => m[1]);
  expect(links).toEqual(["Round 1", "Phase 1 · cases", "Phase 2 · run 1"]);
  expect(h).toContain('aria-label="Copy handle"');
});

test("rendered html passed through unchanged", () => {
  f.body = { state: "ok", html: MIX_LINES, lines: 48 };
  expect(tab(full)).toContain(`px-md">${MIX_LINES}</div>`);
});

test("default selection: latest report, aria-current, rendered body", () => {
  f.body = { state: "ok", html: "<h1>Run</h1>", lines: 1 };
  const h = tab(full);
  expect(f.asked).toEqual([run1.id]);
  expect(h).toMatch(
    /aria-current="true" href="[^"]*report=at_qarun0001"|href="[^"]*report=at_qarun0001" aria-current="true"/,
  );
  expect(h).toContain("<h1>Run</h1>");
});

test("selected run: title, summary, table with waiver note and follow-up link", () => {
  const h = tab(full, `/items/${ID}/reports?report=${run1.id}`);
  expect(h.replace(/<[^>]*>/g, "")).toContain("QA run 1 · head 9d41ac7");
  expect(h).toContain("1 pass · 1 fail · 1 blocked · 1 waived");
  expect(h).toContain('<th scope="col">Fail class</th>');
  expect(h).toContain('<span class="px-result px-result--waived">WAIVED</span>');
  expect(h).toContain('<span class="px-result px-result--blocked">BLOCKED</span>');
  expect(h).toContain("<td>Code</td>");
  expect(h).toContain(
    'Needs the Windows host. <span class="px-copyable"><a href="/items/it_7e21b9c044">',
  );
  expect(h).toContain('<a href="/items/it_7e21b9c044">Follow-up it_7e21b9c044</a>');
  expect(h).toContain('<button type="button" class="px-copy" aria-label="Copy it_7e21b9c044">');
});

test("selected round report: no run table; load failure shows Retry", () => {
  f.body = { state: "failed", retry() {} };
  const h = tab(full, `/items/${ID}/reports?report=${r1.id}`);
  expect(f.asked).toEqual([r1.id]);
  expect(h).not.toContain("px-runtable");
  expect(h).toContain("Couldn't load this report.");
  expect(h).toContain("Retry");
});

test("unknown ?report renders the default (replace runs in an effect)", () => {
  tab(full, `/items/${ID}/reports?report=at_nope`);
  expect(f.asked).toEqual([run1.id]);
});

test("empty: No reports yet", () => {
  const h = tab(base);
  expect(h).toContain("No reports yet");
  expect(h).toContain("Code Review and QA reports show here once agents attach them.");
  expect(h).not.toContain("px-rlist");
});

test("mobile: list screen without fetch; ?report shows back link and stacked table", () => {
  f.mobile = true;
  const list = tab(full);
  expect(f.asked).toEqual([null]);
  expect(list).toContain("px-rlist");
  expect(list).not.toContain("px-reports__back");
  const h = tab(full, `/items/${ID}/reports?report=${run1.id}`);
  expect(h).toContain('class="px-reports__back"');
  expect(h).toContain("px-runtable px-runtable--stacked");
  expect(h).not.toContain("px-rlist");
});

test("Code Review card meta shows the served round cap, none when absent", () => {
  const meta = (v: ItemView) =>
    tab(v).match(/<section class="px-panel" aria-label="Code Review">.*?<\/header>/)?.[0];
  expect(meta({ ...full, review: { ...full.review, cap: 3 } })).toContain(
    '<span class="px-panel__meta">Round cap 3</span>',
  );
  expect(meta(full)).not.toContain("px-panel__meta");
  const counted: ItemView = {
    ...full,
    review: {
      ...full.review,
      rounds: [
        { ...full.review.rounds[0], findings: 3 },
        { ...full.review.rounds[1], findings: 1 },
      ],
    },
  };
  expect(tab(counted)).toMatch(
    /Changes requested<\/span><span class="px-rlist__meta">3 findings<\/span>/,
  );
  expect(tab(counted)).not.toContain("1 finding");
});

test("Test cases card for the case review report, stacked on mobile", () => {
  const v: ItemView = {
    ...full,
    qa: {
      ...full.qa,
      caseReviewer: CODEX,
      caseReviews: [
        { case: "docs/test-cases/feature/login.md", verdict: "pass", note: null },
        {
          case: "docs/test-cases/product/offline.md",
          verdict: "changes-requested",
          note: "<b>No</b> expected result",
        },
        { case: "cases/env.md", verdict: "pass" },
      ],
    },
  };
  const url = `/items/${ID}/reports?report=${cr.id}`;
  const h = tab(v, url);
  expect(h).toContain("Test cases · 3");
  expect(h).toContain("Case review by Codex · GPT-5.5 · ");
  expect(h).toContain(">h2</button>");
  expect(h).toContain('<th scope="col">Folder</th><th scope="col">Case review</th>');
  expect(h).not.toContain(">Title<");
  expect(h).toMatch(
    /login<button[^>]*>.*?<\/button><\/span><\/td><td>feature<\/td><td><span class="px-result px-result--pass">Approved/,
  );
  expect(h).toMatch(/env<button[^>]*>.*?<\/button><\/span><\/td><td>—<\/td>/);
  expect(h).toMatch(
    /<p class="px-reports__note"><span class="px-copyable">offline<button[^>]*aria-label="Copy offline"[^>]*><\/button><\/span>: “&lt;b>No&lt;\/b> expected result” Codex · GPT-5.5 · <span class="px-copyable[^"]*"><button[^>]*>h2<\/button><button[^>]*><\/button><\/span>, [^<]+<\/p>/,
  );
  expect(h.match(/px-reports__note/g)).toHaveLength(1);
  // other reports and no case reviews: no card
  expect(tab(v, `/items/${ID}/reports?report=${r1.id}`)).not.toContain("Test cases");
  expect(tab(full, url)).not.toContain("Test cases");
  f.mobile = true;
  const m = tab(v, url);
  expect(m).toContain("px-runtable px-casetable px-runtable--stacked");
  expect(m).not.toContain("feature");
  expect(m).toMatch(
    /Changes requested<\/span><\/td><td class="px-casetable__note">&lt;b>No&lt;\/b> expected result<\/td>/,
  );
  expect(m).not.toContain('<p class="px-reports__note">offline');
});

test("test-cases QA: no phase texts, run rows in case id order (R5.3)", () => {
  const run = full.qa.runs[0];
  const v: ItemView = {
    ...full,
    attachments: [run1],
    qa: {
      ...full.qa,
      caseAuthor: null,
      caseReviewer: null,
      cases: null,
      caseVerdict: null,
      runs: [
        {
          ...run,
          cases: [
            { case: "TC10", outcome: "pass", waiver: null },
            { case: "TC2", outcome: "pass", waiver: null },
            { case: "TC1", outcome: "pass", waiver: null },
          ],
        },
      ],
    },
  };
  const h = tab(v, `/items/${ID}/reports?report=${run1.id}`);
  expect(h).toContain("Run 1");
  expect(h).not.toContain("Phase");
  const ids = [...h.matchAll(/px-runtable__case"><span class="px-copyable">(TC\d+)</g)].map(
    (m) => m[1],
  );
  expect(ids).toEqual(["TC1", "TC2", "TC10"]);
  expect(h).toContain('aria-label="Copy TC10"');
});

test("a case string is a path only with a / and no whitespace", () => {
  expect(["docs/a.md", "/w/spec-4.1", "web/e2e/x.spec.ts"].map(isCasePath)).toEqual([
    true,
    true,
    true,
  ]);
  expect(["GET /api", "read/write test", "plain", ""].map(isCasePath)).toEqual([
    false,
    false,
    false,
    false,
  ]);
});
