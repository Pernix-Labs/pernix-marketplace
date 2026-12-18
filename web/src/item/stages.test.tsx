import { readFileSync } from "node:fs";
import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { DocGate, DocState, ItemView } from "../api";
import { Stages } from "./stages";

const ID = "it_0123456789";
const CODEX = {
  agent: { handle: "h2", agent: "codex", model: "gpt-5.5", foreman: false },
} as const;
const base = item(ID);
const ds = (gate: DocGate): DocState => ({
  gate,
  current: null,
  submittedAt: null,
  approval: null,
  changesOn: null,
});
const html = (v: ItemView) =>
  renderToString(<Stages view={v} set={() => {}} fresh={async () => null} />);

test("SpecCard: one row per doc with pip, label, state and ?doc= link", () => {
  const s = html({
    ...base,
    type: "spec",
    status: "specifying",
    docs: [ds("approved"), ds("pending-review"), ds("missing"), ds("missing")],
  });
  expect(s).toContain("Spec docs");
  expect(s).toContain(`href="/items/${ID}/docs?doc=requirements"`);
  expect(s).toContain(`href="/items/${ID}/docs?doc=design"`);
  expect(s).toContain(`href="/items/${ID}/docs?doc=test-cases"`);
  expect(s).toContain(`href="/items/${ID}/docs?doc=tasks"`);
  expect(s).toContain("Test cases");
  expect(s).toContain("px-pip--approved");
  expect(s).toContain("px-pip--pending-review");
  expect(s).toContain("Pending review");
  expect(s).toContain("Missing");
  expect(s).toContain("Requirements");
});

test("SpecCard: verbal approval shows its doc state, not the bare gate", () => {
  const s = html({
    ...base,
    type: "spec",
    status: "specifying",
    docs: [
      {
        ...ds("approved"),
        approval: { by: "foreman", via: "verbal", at: 1, hash: "sha256:abc", quote: null },
      },
      ds("missing"),
      ds("missing"),
      ds("missing"),
    ],
  });
  expect(s).toContain("Approved verbally");
});

test("ReviewCard: rounds, reviewer, verdict, Running row has no link", () => {
  const s = html({
    ...base,
    status: "code-review",
    review: {
      ...base.review,
      rounds: [
        {
          n: 1,
          from: null,
          to: "a",
          report: "at_review0001",
          reviewer: CODEX,
          verdict: "changes-requested",
        },
        { n: 2, from: "a", to: "b", report: null, reviewer: CODEX, verdict: null },
      ],
    },
  });
  expect(s).toContain("Round 1");
  expect(s).toContain("Round 2");
  expect(s).toContain("codex · gpt-5.5 · ");
  expect(s).toContain(">h2</button>");
  expect(s).toContain("Changes requested");
  expect(s).toContain("Running");
  expect(s).toContain(`href="/items/${ID}/reports?report=at_review0001"`);
  expect(s.match(/<a /g)?.length).toBe(1);
  // F1: the terminal and copy buttons sit beside the link.
  expect(s).toMatch(/<a [^>]*>Round 1<\/a>/);
  expect(s).toContain('aria-label="Copy h2"');
  expect(s).not.toMatch(/finding/i);
});

test("QaCard cases phase: author, reviewer, case verdict, no run", () => {
  const s = html({
    ...base,
    status: "qa",
    qa: {
      ...base.qa,
      phase: "cases",
      // Legacy as rules `legacy_qa`: recorded cases, test cases not approved (Q4).
      cases: "at_qacases01",
      caseAuthor: CODEX,
      caseReviewer: "human",
      caseVerdict: "pass",
    },
  });
  expect(s).toContain("codex · gpt-5.5 · ");
  expect(s).toContain(">h2</button>");
  expect(s).toContain("you");
  expect(s).toContain("px-result--pass");
  expect(s).not.toContain("Latest run");
});

test("QaCard execution phase: latest run head and result", () => {
  const run = (head: string, fail: boolean) => ({
    attachment: "at_qarun0001",
    by: CODEX,
    head,
    at: 1,
    cases: [
      { case: "TC-01", outcome: "pass" as const, waiver: null },
      {
        case: "TC-02",
        outcome: fail ? { fail: "code" as const } : ("pass" as const),
        waiver: null,
      },
    ],
  });
  const s = html({
    ...base,
    status: "qa",
    qa: {
      ...base.qa,
      phase: "execution",
      caseVerdict: "pass",
      runs: [run("1111111aaaa", true), run("9d41ac7ffff", false)],
    },
  });
  expect(s).toContain("Latest run");
  expect(s.replace(/<[^>]*>/g, "")).toMatch(/Head (<!-- -->)?9d41ac7/);
  expect(s).toContain('aria-label="Copy 9d41ac7ffff"');
  expect(s).toContain(">PASS<");
  expect(s).not.toContain("1111111");
});

test("QaCard on test cases: no phase or case review rows (R5)", () => {
  const s = html({ ...base, status: "qa", qa: { ...base.qa, phase: "cases" } });
  expect(s).toContain("QA");
  expect(s).not.toContain("Phase 1");
  expect(s).not.toContain("Case author");
});

test("ReviewCard: no rounds -> no panel (03 has no empty copy)", () => {
  expect(html({ ...base, status: "code-review" })).toBe("");
});

test("QaCard: a blocked run shows the BLOCKED tone the Reports tab uses, styled in item.css", () => {
  const s = html({
    ...base,
    status: "qa",
    qa: {
      ...base.qa,
      phase: "execution",
      runs: [
        {
          attachment: "at_qarun0001",
          by: CODEX,
          head: "9d41ac7ffff",
          at: 1,
          cases: [{ case: "TC-01", outcome: "blocked", waiver: null }],
        },
      ],
    },
  });
  expect(s).toContain('<span class="px-result px-result--blocked">BLOCKED</span>');
  expect(readFileSync(new URL("./item.css", import.meta.url), "utf8")).toContain(
    ".px-result--blocked",
  );
});

const reviewing = (cap?: number, findings?: (number | null)[]): ItemView => ({
  ...base,
  status: "code-review",
  review: {
    ...base.review,
    cap,
    rounds: [
      {
        n: 1,
        from: null,
        to: "a",
        report: "at_review0001",
        reviewer: CODEX,
        verdict: "changes-requested",
        findings: findings?.[0],
      },
      {
        n: 2,
        from: "a",
        to: "b",
        report: null,
        reviewer: CODEX,
        verdict: null,
        findings: findings?.[1],
      },
    ],
  },
});

test("Code Review stage title shows round of cap, plain title when cap absent", () => {
  expect(html(reviewing(3))).toContain(
    '<h2 class="px-panel__title">Code Review · round 2 of 3</h2>',
  );
  expect(html(reviewing())).toContain('<h2 class="px-panel__title">Code Review</h2>');
});

test("stage rows show finding counts", () => {
  const s = html(reviewing(3, [3, 1]));
  expect(s).toMatch(
    /Changes requested<\/span><span class="px-stage__meta">3 findings<\/span><span class="px-stage__meta">codex/,
  );
  expect(s).not.toContain("1 finding");
  expect(html(reviewing(3, [1, null]))).toContain(">1 finding<");
});

test("PR card: merge requested by the actor, refusal message under the flag text", () => {
  const pr = {
    number: 7,
    head: "a91c3e2ff",
    ci: "green",
    ciAt: 0,
    conflict: false,
    verdict: "approved",
    verdictAt: 0,
    permission: null,
    merged: null,
    cleanupDone: false,
  } as const;
  const v = (p: Partial<NonNullable<ItemView["pr"]>>): ItemView => ({
    ...base,
    status: "pr",
    actors: [CODEX],
    pr: { ...pr, ...p },
  });
  expect(html(v({}))).toBe("");
  const s = html(
    v({
      mergeRequest: { by: { agent: 0 }, at: 1 },
      mergeRefused: { at: 2, head: "a91c3e2ff", message: "Base branch was modified" },
    }),
  );
  expect(s).toContain("Merge requested by codex · gpt-5.5 · ");
  expect(s).toContain(">h2</button>");
  expect(s).not.toContain("GitHub refused the merge.");
  expect(s).toContain("Base branch was modified");
  expect(html(v({ mergeRequest: { by: "human", at: 1 } }))).toContain("Merge requested by you");
});
