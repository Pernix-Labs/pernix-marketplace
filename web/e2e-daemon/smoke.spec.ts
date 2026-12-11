import type { Page } from "@playwright/test";
import { expect, item, signIn, test, ui } from "./test";

test("open lands on the board, token gone, Connected, New item enabled", async ({ page }) => {
  await signIn(page);
  expect(await page.evaluate(() => location.hash)).toBe("");
  await expect(page.getByRole("heading", { name: "Board", exact: true })).toBeAttached();
  await expect(page.getByRole("button", { name: "New item", exact: true })).toBeEnabled();
});

test("shell carries CSP, no-cache and an ETag", async ({ request }) => {
  const r = await request.get("/board");
  expect(r.status()).toBe(200);
  const h = r.headers();
  expect(h["content-security-policy"]).toBe("default-src 'self'");
  expect(h["cache-control"]).toBe("no-cache");
  expect(h.etag).toMatch(/^"[0-9a-f]{32}(-br|-gz)?"$/);
});

test("deep links render after reload", async ({ page, isMobile }) => {
  await signIn(page);
  await page.goto(`/items/${item()}`);
  await expect(page.locator("main h1")).toHaveText("Smoke item");
  await page.reload();
  await expect(page.locator("main h1")).toHaveText("Smoke item");
  // web-nav P4 (desktop; mobile item pages have no tab bar): a deep-loaded item marks no nav entry, crumbs start at Projects.
  if (!isMobile) {
    const nav = page.getByRole("navigation", { name: "Main" });
    await expect(nav.getByRole("link", { name: "Board", exact: true })).toBeVisible();
    await expect(nav.locator('[aria-current="page"]')).toHaveCount(0);
    const crumbs = page.getByRole("navigation", { name: "Breadcrumb" });
    await expect(crumbs.getByRole("link", { name: "Projects", exact: true })).toHaveAttribute(
      "href",
      "/projects",
    );
    await expect(crumbs.getByRole("link", { name: "Board", exact: true })).toHaveCount(0);
  }
  // web-nav P6: one item tab list on both platforms; the History route deep-loads with its tab current.
  const tabs = page.getByRole("navigation", { name: "Item" });
  await expect(tabs.getByRole("link", { name: /^Assignments/ })).toHaveAttribute(
    "href",
    `/items/${item()}/assignments`,
  );
  await page.goto(`/items/${item()}/history`);
  await page.reload();
  await expect(tabs.locator('[aria-current="page"]')).toHaveText("History");
  await page.goto(`/items/${item()}/assignments`);
  await page.reload();
  await expect(tabs.locator('[aria-current="page"]')).toHaveText(/^Assignments/);
  await page.goto("/board");
  await page.reload();
  await expect(page).toHaveURL(`${ui()}/board`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
});

test("board query survives reload, and bare /board restores it (web-nav R3)", async ({ page }) => {
  await signIn(page);
  await page.goto("/board?mine=1");
  await page.reload();
  await expect(page).toHaveURL(`${ui()}/board?mine=1`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await page.goto("/needs-you");
  await page.goto("/board");
  await expect(page).toHaveURL(`${ui()}/board?mine=1`);
});

test("unknown route shows the client not-found page", async ({ page }) => {
  await signIn(page);
  await page.goto("/no-such-page");
  await expect(page.getByText("There is nothing at this address.")).toBeVisible();
  await expect(page).toHaveTitle("Page not found · Pernix");
});

test("missing asset is 404, empty, not HTML", async ({ request }) => {
  const r = await request.get("/assets/nope-12345678.js");
  expect(r.status()).toBe(404);
  expect((await r.body()).length).toBe(0);
  expect(r.headers()["content-type"] ?? "").not.toContain("text/html");
});

const canvas = (page: Page) =>
  page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue("--canvas").trim(),
  );

test("menu Dark persists across reload", async ({ page }, info) => {
  test.skip(info.project.name === "mobile", "the theme menu is desktop only");
  await page.emulateMedia({ colorScheme: "light" });
  await signIn(page);
  const light = await canvas(page);
  await page.getByRole("button", { name: "Account menu" }).click();
  await page.getByRole("menuitemradio", { name: "Dark" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  const dark = await canvas(page);
  expect(dark).not.toBe(light);
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  expect(await canvas(page)).toBe(dark);
});
