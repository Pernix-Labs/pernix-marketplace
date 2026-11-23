import type { Page } from "@playwright/test";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

async function ready(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

test("skip link is the first Tab stop and moves focus to main", async ({ fake, page }) => {
  await ready(page, fake);
  await page.keyboard.press("Tab");
  const skip = page.getByRole("link", { name: "Skip to content" });
  await expect(skip).toBeFocused();
  await expect(skip).toBeInViewport();
  await page.keyboard.press("Enter");
  await expect(page.locator("#main")).toBeFocused();
});

test("Tab order through the header and navigation", async ({ fake, page }, info) => {
  await ready(page, fake);
  const order =
    info.project.name === "mobile"
      ? ["Skip to content", "New item", "Board", "Needs you", "Project", "System"]
      : ["Skip to content", "Board", "Needs you", "Project", "System", "New item", "Account menu"];
  const inMain = () => page.evaluate(() => document.activeElement?.closest("main") != null);
  for (const name of order) {
    await page.keyboard.press("Tab");
    for (let i = 0; i < 100 && (await inMain()); i++) await page.keyboard.press("Tab");
    await expect(page.locator(":focus")).toHaveAccessibleName(new RegExp(`^${name}`));
  }
});

test("account menu: focus inside, arrows, Escape and Tab close it, focus returns", async ({
  fake,
  page,
}, info) => {
  test.skip(info.project.name === "mobile", "the account menu is desktop only");
  await ready(page, fake);
  const button = page.getByRole("button", { name: "Account menu" });
  await button.focus();
  await page.keyboard.press("Enter");
  const menu = page.getByRole("menu", { name: "Account menu" });
  await expect(menu).toBeVisible();
  await expect(button).toHaveAttribute("aria-expanded", "true");
  await expect(menu.getByRole("menuitemradio", { name: "System" })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(menu.getByRole("menuitem", { name: "Copy pernix open" })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(menu.getByRole("menuitemradio", { name: "Light" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  await expect(button).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(menu).toBeVisible();
  await expect(menu.getByRole("menuitemradio", { name: "System" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(menu).toHaveCount(0);
});

test("account menu: clicking the avatar again closes it", async ({ fake, page }, info) => {
  test.skip(info.project.name === "mobile", "the account menu is desktop only");
  await ready(page, fake);
  const button = page.getByRole("button", { name: "Account menu" });
  await button.click();
  await expect(page.getByRole("menu", { name: "Account menu" })).toBeVisible();
  await button.click();
  await expect(page.getByRole("menu", { name: "Account menu" })).toHaveCount(0);
  await expect(button).toHaveAttribute("aria-expanded", "false");
});

test("session dialog traps focus, Escape closes, focus returns", async ({ fake, page }) => {
  await ready(page, fake);
  await page.keyboard.press("Tab");
  const skip = page.getByRole("link", { name: "Skip to content" });
  await expect(skip).toBeFocused();
  fake.endSessions();
  const dialog = page.getByRole("dialog", { name: "Your session ended" });
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveAttribute("aria-modal", "true");
  for (const key of ["Tab", "Tab", "Tab", "Shift+Tab", "Shift+Tab", "Shift+Tab"]) {
    await page.keyboard.press(key);
    expect(await dialog.evaluate((d) => d.contains(document.activeElement))).toBe(true);
  }
  expect(await page.locator(".px-header").evaluate((h) => h.closest("[inert]") !== null)).toBe(
    true,
  );
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(skip).toBeFocused();
});

test("landmarks and named controls", async ({ fake, page }) => {
  await ready(page, fake);
  await expect(page.getByRole("banner")).toHaveCount(1);
  await expect(page.getByRole("main")).toHaveCount(1);
  await expect(page.getByRole("navigation")).toHaveCount(1);
  await expect(page.getByRole("navigation", { name: "Main" })).toHaveCount(1);
  const controls = page.locator("button, a[href]");
  expect(await controls.count()).toBeGreaterThan(0);
  for (const el of await controls.all()) await expect(el).toHaveAccessibleName(/\S/);
});

test("no horizontal scroll at 1440, 960, 800, 640, 393 and 320", async ({ fake, page }) => {
  await ready(page, fake);
  for (const width of [1440, 960, 800, 640, 393, 320]) {
    await page.setViewportSize({ width, height: 900 });
    // useMobile switches layouts at 640 px one effect after the resize.
    await expect(page.locator(width < 640 ? ".px-mhead" : ".px-topbar")).toBeVisible();
    const [scroll, inner] = await page.evaluate(() => [
      document.documentElement.scrollWidth,
      innerWidth,
    ]);
    expect(scroll, `scrollWidth at ${width}`).toBeLessThanOrEqual(inner);
  }
});
