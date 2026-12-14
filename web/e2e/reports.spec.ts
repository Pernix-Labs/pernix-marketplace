import type { Page } from "@playwright/test";
import type { ItemView } from "../src/api";
import { AT, caseReviewed, flag, item, ONE_OFF, reviewed, SPEC, spec } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const T0 = 1_795_000_000_000;
const BASE = `/items/${SPEC}/reports`;

async function signIn(page: Page, fake: Fake, v: ItemView | null, path = BASE) {
  if (v) fake.setItem(v);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

const card = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const report = (page: Page) => page.getByRole("region", { name: "Report", exact: true });
const row = (page: Page, name: RegExp) => page.locator(".px-rlist__row", { hasText: name });
const canvas = (page: Page) =>
  page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue("--canvas").trim(),
  );

const REVIEW_ONLY: string[] = [AT.requirements, AT.design, AT.tasks, AT.review1];
/** Code Review only: round 1 has a report, round 2 is running; no QA data. */
const rounds: ItemView = {
  ...spec,
  status: "code-review",
  flags: [],
  qa: item(SPEC).qa,
  attachments: spec.attachments.filter((a) => REVIEW_ONLY.includes(a.id)),
};
/** QA phase 1: cases written and reviewed, no run yet. */
const cases: ItemView = {
  ...spec,
  status: "qa",
  flags: [],
  qa: { ...spec.qa, phase: "cases", caseVerdict: "changes-requested", runs: [] },
  attachments: spec.attachments.filter((a) => a.id !== AT.run1),
};
const capped: ItemView = {
  ...rounds,
  flags: [flag.roundCap()],
  review: { ...rounds.review, rejections: 3, heldSince: T0 },
};

async function checkRounds(page: Page) {
  const c = card(page, "Code Review");
  const r1 = row(page, /^Round 1/);
  await expect(r1.getByRole("link")).toHaveAttribute("href", `${BASE}?report=${AT.review1}`);
  await expect(r1.getByRole("link")).toHaveAttribute("aria-current", "true");
  await expect(r1).toContainText("Changes requested");
  await expect(r1).toContainText("codex · gpt-5");
  await expect(r1).toContainText("review-1.md");
  const r2 = row(page, /^Round 2/);
  await expect(r2).toContainText("Running");
  await expect(c.getByRole("link", { name: /Round 2/ })).toHaveCount(0);
  await expect(card(page, "QA")).toHaveCount(0);
  await expect(report(page).locator("h1")).toHaveText("review-1.md");
}

test.describe("06 states", () => {
  test.skip(({ isMobile }) => isMobile, "06 split view is desktop; mobile below");

  test("Code Review rounds: default latest report, Running row has no link", async ({
    fake,
    page,
  }) => {
    await signIn(page, fake, rounds);
    await checkRounds(page);
    await expect(page).toHaveURL(BASE);
  });

  test("Code Review rounds · Dark", async ({ fake, page }) => {
    await page.emulateMedia({ colorScheme: "dark" });
    await signIn(page, fake, rounds);
    await checkRounds(page);
    const dark = await canvas(page);
    await page.emulateMedia({ colorScheme: "light" });
    expect(await canvas(page)).not.toBe(dark);
  });

  test("QA phase 1: cases in review", async ({ fake, page }) => {
    await signIn(page, fake, cases);
    const qa = card(page, "QA");
    await expect(qa).toContainText("Phase 1 · cases");
    const r = row(page, /^Phase 1 · cases/);
    await expect(r).toContainText("Changes requested");
    await expect(r).toContainText("Reviewed by codex");
    await expect(r).toContainText("qa-cases.md");
    await expect(r.getByRole("link")).toHaveAttribute("aria-current", "true");
    await expect(report(page).locator("h1")).toHaveText("qa-case-review.md");
  });

  test("QA phase 2: run report with summary and table", async ({ fake, page }) => {
    await signIn(page, fake, spec);
    await expect(card(page, "QA")).toContainText("Phase 2 · execution");
    const r = row(page, /^Phase 2 · run 1/);
    await expect(r.getByRole("link")).toHaveAttribute("aria-current", "true");
    await expect(r).toContainText("FAIL");
    await expect(r).toContainText("Head bbbbbbb");
    const open = report(page);
    await expect(open.getByRole("heading", { name: "QA run 1 · head bbbbbbb" })).toBeVisible();
    await expect(open).toContainText("1 pass · 1 fail · 1 blocked · 1 waived");
    const table = open.getByRole("table");
    await expect(table.getByRole("columnheader")).toHaveText([
      "Case",
      "Result",
      "Fail class",
      "Note",
    ]);
    const trs = table.locator("tbody tr");
    await expect(trs).toHaveCount(4);
    await expect(trs.nth(0)).toContainText("cases/env.mdWAIVEDEnvironment");
    await expect(trs.nth(1)).toContainText("cases/login.mdPASS");
    await expect(trs.nth(2)).toContainText("cases/offline.mdBLOCKED");
    await expect(trs.nth(3)).toContainText("cases/upload.mdFAILCode");
    await expect(trs.nth(0).getByRole("link", { name: "Follow-up it_0000000002" })).toHaveAttribute(
      "href",
      "/items/it_0000000002",
    );
    await expect(open.locator("h1")).toHaveText("qa-run-1.md");
    await row(page, /^Round 1/).click();
    await expect(page).toHaveURL(`${BASE}?report=${AT.review1}`);
    await expect(open.locator("h1")).toHaveText("review-1.md");
    await expect(open.getByRole("table")).toHaveCount(0);
  });

  test("Round cap reached: banner above the cards with the report link, Override", async ({
    fake,
    page,
  }) => {
    await signIn(page, fake, capped);
    const banner = page.locator(".px-banner", { hasText: "Third rejection from Code Review" });
    await expect(banner).toContainText("You or the foreman can override it with a reason.");
    const box = await banner.boundingBox();
    const cards = await card(page, "Code Review").boundingBox();
    expect(box && cards && box.y < cards.y, "banner above the cards").toBe(true);
    await expect(
      page.locator(".px-ihead__actions button", { hasText: /^Override$/ }),
    ).toBeVisible();
    await banner.getByRole("link", { name: "Open review-1.md" }).click();
    await expect(page).toHaveURL(`${BASE}?report=${AT.review1}`);
  });
});

test("F1: in the cases and run rows each button does only its own action, the rest opens the report", async ({
  fake,
  page,
}) => {
  await signIn(page, fake, { ...spec, qa: { ...spec.qa, phase: "cases" } });
  const cases = row(page, /^Phase 1 · cases/);
  const run = row(page, /run 1/);
  await cases.getByRole("button", { name: "Copy codex-1" }).click();
  await run.getByRole("button", { name: "Copy bbbbbbb2cccc" }).click();
  await expect(page.locator(".px-rlist .px-copy--done")).toHaveCount(2);
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe("bbbbbbb2cccc");
  await expect(page).toHaveURL(BASE);
  await cases.getByRole("button", { name: "Focus terminal codex-1" }).click();
  await expect.poll(() => fake.mutations().some((m) => m.path.includes("terminal"))).toBe(true);
  await expect(page).toHaveURL(BASE);
  await cases.getByText("qa-cases.md").click({ force: true });
  await expect(page).toHaveURL(`${BASE}?report=${AT.caseReview}`);
});

test("No reports yet", async ({ fake, page }) => {
  await signIn(page, fake, null, `/items/${ONE_OFF}/reports`);
  await expect(page.getByText("No reports yet")).toBeVisible();
  await expect(
    page.getByText("Code Review and QA reports show here once agents attach them."),
  ).toBeVisible();
  await expect(page.locator(".px-rlist")).toHaveCount(0);
});

test("a report that fails to load shows Couldn't load this report.; Retry renders it", async ({
  fake,
  page,
}) => {
  let failed = 0;
  await page.route(`**/attachments/${AT.review1}/rendered`, (r) =>
    failed++ === 0 ? r.abort("failed") : r.continue(),
  );
  await signIn(page, fake, rounds, `${BASE}?report=${AT.review1}`);
  await expect(page.getByText("Couldn't load this report.")).toBeVisible();
  await report(page).getByRole("button", { name: "Retry" }).click();
  await expect(report(page).locator("h1")).toHaveText("review-1.md");
  expect(failed).toBe(2);
});

test("unknown ?report falls back with replace (desktop: default report, mobile: list)", async ({
  fake,
  page,
  isMobile,
}) => {
  fake.setItem(spec);
  await signIn(page, fake, null, `/items/${SPEC}`);
  await expect(page.locator("main h1")).toHaveText("Spec fixture");
  await page.evaluate((u) => {
    history.pushState(null, "", u);
    dispatchEvent(new PopStateEvent("popstate"));
  }, `${BASE}?report=at_ffffffffff`);
  await expect(page).toHaveURL(BASE);
  if (isMobile) {
    await expect(card(page, "Code Review")).toBeVisible();
    await expect(report(page)).toHaveCount(0);
  } else {
    await expect(row(page, /^Phase 2 · run 1/).getByRole("link")).toHaveAttribute(
      "aria-current",
      "true",
    );
    await expect(report(page).locator("h1")).toHaveText("qa-run-1.md");
  }
  await page.goBack();
  await expect(page).toHaveURL(`/items/${SPEC}`);
});

test("Code Review rounds show finding counts and round cap", async ({ fake, page }) => {
  await signIn(page, fake, reviewed);
  const c = card(page, "Code Review");
  await expect(c.locator(".px-panel__head")).toHaveText("Code ReviewRound cap 3");
  await expect(row(page, /^Round 1/).locator(".px-rlist__meta")).toHaveText("3 findings");
  await expect(row(page, /^Round 2/).locator(".px-rlist__meta")).toHaveText("1 finding");
  await expect(row(page, /^Round 3/)).toContainText("Running");
  await expect(row(page, /^Round 3/).locator(".px-rlist__meta")).toHaveCount(0);
});

test("QA phase 1 shows the per-case review table", async ({ fake, page, isMobile }) => {
  await signIn(page, fake, caseReviewed, `${BASE}?report=${AT.caseReview}`);
  const open = report(page);
  await expect(open.getByRole("heading", { name: "Test cases · 6" })).toBeVisible();
  await expect(open).toContainText("Case review by codex · gpt-5 · codex-1");
  await expect(open.locator("h1")).toHaveText("qa-case-review.md");
  const trs = open.locator(".px-casetable tbody tr");
  await expect(trs).toHaveCount(6);
  if (isMobile) {
    await expect(open.locator(".px-casetable thead")).toBeHidden();
    await expect(trs.nth(2)).toHaveText("offlineChanges requestedStep 3 has no expected result");
    const [id, verdict, note] = await Promise.all(
      [0, 1, 2].map((i) => trs.nth(2).locator("td").nth(i).boundingBox()),
    );
    expect(id && verdict && Math.abs(id.y - verdict.y) < 4).toBe(true);
    expect(id && note && note.y > id.y).toBe(true);
    await expect(trs.nth(0)).toHaveText("loginApproved");
    await expect(open.locator("p.px-reports__note")).toHaveCount(0);
  } else {
    await expect(open.locator(".px-casetable").getByRole("columnheader")).toHaveText([
      "Case",
      "Folder",
      "Case review",
    ]);
    await expect(trs.nth(0)).toHaveText("loginfeatureApproved");
    await expect(trs.nth(2)).toHaveText("offlinefeatureChanges requested");
    await expect(trs.nth(3)).toHaveText("onboardingproductApproved");
    await expect(trs.nth(5)).toHaveText("env—Approved");
    await expect(open.locator("p.px-reports__note")).toHaveText([
      /^offline: “Step 3 has no expected result” codex · gpt-5 · codex-1, \S/,
    ]);
  }
  await expect(card(page, "QA")).toHaveCount(isMobile ? 0 : 1);
  if (!isMobile) {
    await expect(row(page, /^Phase 1 · cases/)).toContainText("Changes requested");
    await expect(row(page, /^Phase 1 · cases/)).toContainText("qa-cases.md");
  }
});

test.describe("mobile", () => {
  test.skip(({ isMobile }) => !isMobile, "mobile layout");

  test("list first, report as its own screen with stacked run rows and back link", async ({
    fake,
    page,
  }) => {
    await signIn(page, fake, spec);
    await expect(card(page, "Code Review")).toBeVisible();
    await expect(card(page, "QA")).toBeVisible();
    await expect(report(page)).toHaveCount(0);
    await row(page, /^Phase 2 · run 1/).click();
    await expect(page).toHaveURL(`${BASE}?report=${AT.run1}`);
    await expect(card(page, "Code Review")).toHaveCount(0);
    const table = report(page).locator(".px-runtable");
    await expect(table).toHaveClass(/px-runtable--stacked/);
    await expect(table.locator("thead")).toBeHidden();
    // Stacked: case id and result share the first line, the note wraps below.
    const tr = table.locator("tbody tr").nth(3);
    const [id, result, note] = await Promise.all(
      [0, 1, 3].map((i) => tr.locator("td").nth(i).boundingBox()),
    );
    expect(id && result && Math.abs(id.y - result.y) < 4).toBe(true);
    expect(id && note && note.y > id.y).toBe(true);
    const [scroll, inner] = await page.evaluate(() => [
      document.documentElement.scrollWidth,
      innerWidth,
    ]);
    expect(scroll).toBeLessThanOrEqual(inner);
    await page.locator(".px-reports__back").click();
    await expect(page).toHaveURL(BASE);
    await expect(card(page, "QA")).toBeVisible();
  });
});
