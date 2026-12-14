import type { Page } from "@playwright/test";
import type { ItemView } from "../src/api";
import { AT, flag, SPEC, spec } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const T0 = 1_795_000_000_000;

async function signIn(page: Page, fake: Fake, v: ItemView) {
  fake.setItem(v);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${v.id}`);
}

const card = (page: Page, title: string) =>
  page.locator(".px-panel", { has: page.getByRole("heading", { name: title, exact: true }) });

test("03 Specifying: one row per doc with pip and state, linking to the doc", async ({
  fake,
  page,
}) => {
  await signIn(page, fake, spec);
  const rows = card(page, "Spec docs").getByRole("link");
  await expect(rows).toHaveText([
    "RRequirementsApproved",
    "DDesignPending review",
    "CTest casesMissing",
    "TTasksDraft",
  ]);
  await expect(rows.nth(1).locator(".px-pip")).toHaveClass(/px-pip--pending-review/);
  await rows.nth(1).click();
  await expect(page).toHaveURL(`/items/${SPEC}/docs?doc=design`);
});

test("03 Code Review · round 2: rounds, verdict, reviewer, report link", async ({ fake, page }) => {
  await signIn(page, fake, { ...spec, status: "code-review", flags: [] });
  const c = card(page, "Code Review");
  const row1 = c.locator(".px-stage__row").first();
  await expect(row1).toContainText("Changes requested");
  await expect(row1).toContainText("codex · gpt-5 · codex-1");
  await expect(c.getByRole("link", { name: "Round 1" })).toHaveAttribute(
    "href",
    `/items/${SPEC}/reports?report=${AT.review1}`,
  );
  await expect(c.getByText("Round 2")).toBeVisible();
  await expect(c.getByRole("link", { name: /Round 2/ })).toHaveCount(0);
  await expect(c.locator(".px-stage__row").nth(1)).toContainText("Running");
  // F1: each button does only its own action; the rest of the row opens the report.
  const item = page.url();
  await row1.getByRole("button", { name: "Copy codex-1" }).click();
  await expect(row1.locator(".px-copy--done")).toBeVisible();
  expect(page.url()).toBe(item);
  await row1.getByRole("button", { name: "Focus terminal codex-1" }).click();
  await expect.poll(() => fake.mutations().some((m) => m.path.includes("terminal"))).toBe(true);
  expect(page.url()).toBe(item);
  await row1.getByText("Changes requested").click({ force: true });
  await expect(page).toHaveURL(`/items/${SPEC}/reports?report=${AT.review1}`);
});

test("03 Code Review · round 2 title shows round 2 of 3", async ({ fake, page }) => {
  const rounds = spec.review.rounds.map((r, i) => ({ ...r, findings: i ? null : 3 }));
  await signIn(page, fake, {
    ...spec,
    status: "code-review",
    flags: [],
    review: { ...spec.review, rounds, cap: 3 },
  });
  const c = card(page, "Code Review · round 2 of 3");
  await expect(c).toBeVisible();
  await expect(c.locator(".px-stage__row").nth(0)).toContainText("Changes requested3 findings");
  await expect(c.locator(".px-stage__row").nth(1)).not.toContainText("finding");
});

test("03 QA · cases: phase, author, reviewer, no verdict yet", async ({ fake, page }) => {
  await signIn(page, fake, {
    ...spec,
    status: "qa",
    flags: [],
    qa: { ...spec.qa, phase: "cases", caseVerdict: null, runs: [] },
  });
  const c = card(page, "QA");
  await expect(c).toContainText("Phase 1 · cases");
  await expect(c).toContainText("Case authorclaude · opus · claude-1");
  await expect(c).toContainText("Case reviewercodex · gpt-5 · codex-1");
  await expect(c).toContainText("Case verdictNone");
  await expect(c).not.toContainText("Latest run");
});

test("03 QA · execution: case verdict and latest run head", async ({ fake, page }) => {
  await signIn(page, fake, { ...spec, status: "qa", flags: [] });
  const c = card(page, "QA");
  await expect(c).toContainText("Phase 2 · execution");
  await expect(c).toContainText("Case verdictApproved");
  await expect(c).toContainText("Latest runHead bbbbbbb");
});

test("03 PR · merge waits for you: Approve merge in the header", async ({ fake, page }) => {
  await signIn(page, fake, {
    ...spec,
    status: "pr",
    flags: [flag.mergePermission],
    pr: {
      number: 42,
      head: "bbbbbbb2cccc",
      ci: "pending",
      ciAt: T0,
      conflict: false,
      verdict: "pending",
      verdictAt: null,
      permission: null,
      merged: null,
      cleanupDone: false,
    },
  });
  await expect(card(page, "Pull request #42")).toBeVisible();
  await expect(
    page.locator(".px-ihead__actions").getByRole("button", { name: "Approve merge" }),
  ).toBeVisible();
});

test("header Review <doc> links to that doc", async ({ fake, page }) => {
  await signIn(page, fake, spec);
  const review = page.locator(".px-ihead__actions").getByRole("link", { name: "Review Design" });
  await expect(review).toHaveAttribute("href", `/items/${SPEC}/docs?doc=design`);
  await review.click();
  await expect(page).toHaveURL(`/items/${SPEC}/docs?doc=design`);
  await expect(page.locator(".px-docs__body h1")).toHaveText("design.md");
});
