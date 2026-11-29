import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import { SPEC, spec } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const ID = "it_0123456789";
const PAGES: [string, string][] = [
  ["/board", "Board"],
  [`/items/${ID}`, `Fixture ${ID}`],
  [`/items/${ID}/history`, `Fixture ${ID}`],
  [`/items/${ID}/threads`, `Fixture ${ID}`],
  [`/items/${ID}/docs`, `Fixture ${ID}`],
  [`/items/${ID}/reports`, `Fixture ${ID}`],
  [`/items/${ID}/assignments`, `Fixture ${ID}`],
  [`/items/${ID}/attachments/at_0123456789`, `Fixture ${ID}`],
  ["/items/new", "New item"],
  [`/items/${ID}/edit`, `Edit ${ID}`],
  ["/needs-you", "Needs you"],
  ["/project", "Project"],
  ["/system", "pernixd"],
];

// Known violations left for a design ruling, each scoped to one rule, one page and one node class.
const EXCLUDED: { rule: string; path: string; node: string; why: string }[] = [
  {
    rule: "label-content-name-mismatch",
    path: "/board",
    node: "px-card",
    why: "card aria-label (cardName, R14.1) omits the type chip, flag age and assignee; changing it changes the spoken text",
  },
  {
    rule: "color-contrast",
    path: "/items/new",
    node: "px-select__value--empty",
    why: "placeholder uses ink-3 (3.9:1) by the design token rule; raising it is a design token change",
  },
];

async function scan(page: Page, path: string) {
  // Lazy tabs and panels mark loading with aria-busy, so scan only the settled page.
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  await expect(page.getByText("Loading items")).toHaveCount(0);
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  const skip = EXCLUDED.filter((e) => e.path === path);
  const found = violations
    .map((v) => ({
      id: v.id,
      nodes: v.nodes
        .filter((n) => !skip.some((e) => e.rule === v.id && n.html.includes(e.node)))
        .map((n) => `${n.target.join(" ")} ${n.html} :: ${n.failureSummary ?? ""}`),
    }))
    .filter((v) => v.nodes.length > 0);
  expect(found).toEqual([]);
}

const signIn = async (page: Page, fake: Fake, path: string) => {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
};

for (const scheme of ["light", "dark"] as const) {
  for (const [path, heading] of PAGES) {
    test(`axe: ${path} ${scheme} has no WCAG 2.1 A/AA violations`, async ({ fake, page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await signIn(page, fake, path);
      await expect(page.locator("main h1")).toHaveText(heading);
      await scan(page, path);
    });
  }

  test(`axe: Spec item Auto Merge menu open ${scheme}`, async ({ fake, page, isMobile }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, `/items/${SPEC}`);
    await page.getByRole("button", { name: "Use default (currently Off)" }).click();
    await expect(
      isMobile
        ? page.getByRole("dialog", { name: "Auto Merge" })
        : page.getByRole("menu", { name: "Auto Merge" }),
    ).toBeVisible();
    await scan(page, `/items/${SPEC}`);
  });
  test(`axe: Spec item Auto Merge read-only ${scheme}`, async ({ fake, page }) => {
    fake.setItem({ ...spec, writable: false });
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, `/items/${SPEC}`);
    await expect(page.getByText("Use default (currently Off)")).toBeVisible();
    await scan(page, `/items/${SPEC}`);
  });
  test(`axe: create form Auto Merge group ${scheme}`, async ({ fake, page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, "/items/new");
    await page.getByRole("radio", { name: "Spec" }).check();
    await expect(page.getByRole("radio", { name: "Use default (currently Off)" })).toBeChecked();
    await scan(page, "/items/new");
  });
  test(`axe: System Auto Merge default card ${scheme}`, async ({ fake, page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, "/system");
    await expect(page.getByRole("radiogroup", { name: "Auto Merge default" })).toBeVisible();
    await scan(page, "/system");
  });

  const approveRow = (page: Page) =>
    page.locator(".px-kv").filter({ has: page.locator("dt", { hasText: /^Auto Approve$/ }) });
  test(`axe: Spec item Auto Approve menu open ${scheme}`, async ({ fake, page, isMobile }) => {
    fake.setItem({ ...spec, autoApproveSetting: { own: null, default: true } });
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, `/items/${SPEC}`);
    await approveRow(page).getByRole("button", { name: "Use default (currently On)" }).click();
    await expect(
      isMobile
        ? page.getByRole("dialog", { name: "Auto Approve" })
        : page.getByRole("menu", { name: "Auto Approve" }),
    ).toBeVisible();
    await scan(page, `/items/${SPEC}`);
  });
  test(`axe: Spec item Auto Approve read-only ${scheme}`, async ({ fake, page }) => {
    fake.setItem({ ...spec, writable: false, autoApproveSetting: { own: null, default: true } });
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, `/items/${SPEC}`);
    await expect(approveRow(page)).toContainText("Use default (currently On)");
    await expect(approveRow(page).getByRole("button")).toHaveCount(0);
    await scan(page, `/items/${SPEC}`);
  });
  test(`axe: create form Auto Approve group ${scheme}`, async ({ fake, page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, "/items/new");
    await page.getByRole("radio", { name: "Spec" }).check();
    const group = page.getByRole("radiogroup", { name: "Auto Approve" });
    await expect(group.getByRole("radio", { name: "Use default (currently On)" })).toBeChecked();
    await scan(page, "/items/new");
    await group.getByRole("radio", { name: "Choose documents" }).check();
    await expect(page.locator('[data-field="autoApprove"] .px-token')).toHaveCount(3);
    await scan(page, "/items/new");
  });
  test(`axe: System Auto Approve default card ${scheme}`, async ({ fake, page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, "/system");
    await expect(page.getByRole("radiogroup", { name: "Auto Approve default" })).toBeVisible();
    await scan(page, "/system");
  });
}
