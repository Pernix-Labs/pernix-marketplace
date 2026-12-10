import type { Page } from "@playwright/test";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

async function session(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
}

const ID = "it_0123456789";
const ROUTES: [string, string, string, string | null][] = [
  ["/needs-you", "Needs you", "Needs you · Pernix", "Needs you"],
  ["/projects", "Projects", "Projects · Pernix", "Projects"],
  ["/projects/nope", "Project", "Project · Pernix", "Projects"],
  ["/system", "pernixd", "System status · Pernix", "System"],
  [`/items/${ID}/assignments`, `Fixture ${ID}`, `${ID} · Pernix`, null], // deep load: no origin, no active nav (R5.4)
];

test("every R2.1 path loads directly into shell + its page + title", async ({
  fake,
  page,
  isMobile,
}) => {
  await session(page, fake);
  const current = page.getByRole("navigation", { name: "Main" }).locator('[aria-current="page"]');
  for (const [path, heading, title, nav] of ROUTES) {
    await page.goto(path);
    await expect(page.locator("header.px-header")).toBeVisible();
    await expect(page.locator("main h1")).toHaveText(heading);
    await expect(page.getByText("This page is not available yet.")).toHaveCount(0);
    await expect(page).toHaveTitle(title);
    if (isMobile && path.startsWith("/items/")) continue; // detail pages have no tab bar
    await expect(current).toHaveCount(nav === null ? 0 : 1);
    if (nav !== null) await expect(current).toContainText(nav);
  }
  for (const [path, heading, title] of [
    ["/items/new", "New item", "New item · Pernix"],
    [`/items/${ID}/edit`, `Edit ${ID}`, `${ID} · Pernix`],
  ]) {
    await page.goto(path);
    await expect(page.locator("main h1")).toHaveText(heading);
    await expect(page.getByText("This page is not available yet.")).toHaveCount(0);
    await expect(page).toHaveTitle(title);
  }
  for (const path of [
    `/items/${ID}`,
    `/items/${ID}/history`,
    `/items/${ID}/threads`,
    `/items/${ID}/docs`,
    `/items/${ID}/reports`,
    `/items/${ID}/attachments/at_0123456789`,
  ]) {
    await page.goto(path);
    await expect(page.locator("main h1")).toHaveText(`Fixture ${ID}`);
    await expect(page.getByText("This page is not available yet.")).toHaveCount(0);
    await expect(page).toHaveTitle(`${ID} · Pernix`);
  }
  for (const path of ["/board", "/"]) {
    await page.goto(path);
    await expect(page).toHaveURL(`${fake.url}/board`);
    await expect(page.locator("main h1")).toHaveText("Board");
    await expect(page).toHaveTitle("Board · Pernix");
    await expect(page.getByText("This page is not available yet.")).toHaveCount(0);
  }
});

test("rail marks in-view columns again after a filter remounts them", async ({ fake, page }) => {
  test.skip((page.viewportSize()?.width ?? 0) < 640, "desktop rail only");
  await session(page, fake);
  await page.goto("/board");
  const on = page.locator(".px-rail__seg--on");
  await expect(on).not.toHaveCount(0);
  await page.getByRole("button", { name: "Mine" }).click();
  await expect(page.getByRole("button", { name: "Mine" })).toHaveAttribute("aria-pressed", "true");
  await expect(on).not.toHaveCount(0);
  await expect(page.getByRole("button", { name: "Next column" })).toBeEnabled();
});

test("unknown and invalid paths render not-found", async ({ fake, page }) => {
  await session(page, fake);
  for (const path of ["/nope", "/items/bad", `/items/${ID}/nope`]) {
    await page.goto(path);
    await expect(page.getByText("There is nothing at this address.")).toBeVisible();
    await expect(page).toHaveTitle("Page not found · Pernix");
  }
  await page.getByRole("button", { name: "Go to board" }).click();
  await expect(page).toHaveURL(`${fake.url}/board`);
});

test("destination nav marks active, back and forward work", async ({ fake, page }) => {
  await session(page, fake);
  await page.goto("/board");
  const nav = page.getByRole("navigation", { name: "Main" });
  const current = nav.locator('[aria-current="page"]');
  await expect(current).toHaveCount(1);
  await expect(current).toContainText("Board");
  await nav.getByRole("link", { name: /^Needs you/ }).click();
  await expect(page).toHaveURL(`${fake.url}/needs-you`);
  await expect(current).toContainText("Needs you");
  await nav.getByRole("link", { name: "System" }).click();
  await expect(page.locator("main h1")).toHaveText("pernixd");
  await expect(current).toContainText("System");
  await page.goBack();
  await expect(page).toHaveURL(`${fake.url}/needs-you`);
  await expect(current).toContainText("Needs you");
  await page.goBack();
  await expect(page).toHaveURL(`${fake.url}/board`);
  await expect(current).toContainText("Board");
  await page.goForward();
  await expect(page.locator("main h1")).toHaveText("Needs you");
  await expect(page).toHaveTitle("Needs you · Pernix");
});

test("in-app links navigate client-side and focus the main h1", async ({ fake, page }) => {
  await session(page, fake);
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await page.evaluate(() => {
    (window as unknown as { px: number }).px = 1;
  });
  const nav = page.getByRole("navigation", { name: "Main" });
  await nav.getByRole("link", { name: "System" }).click();
  await expect(page).toHaveURL(`${fake.url}/system`);
  const h1 = page.locator("main h1");
  await expect(h1).toHaveText("pernixd");
  await expect(h1).toBeFocused();
  expect(await page.evaluate(() => (window as unknown as { px?: number }).px)).toBe(1);
});

test("title follows the route while the session has ended", async ({ fake, page }) => {
  await page.goto("/board");
  await expect(page.getByRole("heading", { name: "Your session ended" })).toBeVisible();
  await expect(page).toHaveTitle("Board · Pernix");
  await page.goto("/system");
  await expect(page.getByRole("heading", { name: "Your session ended" })).toBeVisible();
  await expect(page).toHaveTitle("System status · Pernix");
  await page.goBack();
  await expect(page).toHaveURL(`${fake.url}/board`);
  await expect(page).toHaveTitle("Board · Pernix");
});

test("leading double slash canonicalises without a SecurityError", async ({ fake, page }) => {
  await session(page, fake);
  await page.goto(`${fake.url}//board/`);
  await expect(page).toHaveURL(`${fake.url}/board`);
  await expect(page.locator("main h1")).toHaveText("Board");
});
