import type { Locator, Page } from "@playwright/test";
import { ONE_OFF, SPEC, spec, withProjects } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

async function open(page: Page, fake: Fake, path: string) {
  fake.setSystem(withProjects());
  fake.setItem({ ...spec, autoApproveSetting: { own: null, default: true } });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(page.locator("main h1").first()).toBeAttached();
}

const sideways = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
async function expectOnScreen(page: Page, popup: Locator, was = 0) {
  await expect(popup).toBeVisible();
  const r = await popup.evaluate((e) => {
    const b = e.getBoundingClientRect();
    const d = document.documentElement;
    return [b.left < 0, b.top < 0, b.right > d.clientWidth, b.bottom > innerHeight];
  });
  expect(r, "cut off: left, top, right, bottom").toEqual([false, false, false, false]);
  expect(await sideways(page)).toBe(was);
}

const setting = (page: Page, name: string) =>
  page
    .locator(".px-kv")
    .filter({ has: page.locator("dt", { hasText: new RegExp(`^${name}$`) }) })
    .getByRole("button");

for (const name of ["Auto Approve", "Auto Merge"])
  test(`${name} popup stays on screen`, async ({ fake, page, isMobile }) => {
    await open(page, fake, `/items/${SPEC}`);
    await setting(page, name).click();
    await expectOnScreen(page, page.getByRole(isMobile ? "dialog" : "menu", { name }));
  });

test.describe("desktop popups in small windows", () => {
  test.beforeEach(({ isMobile }) => test.skip(isMobile, "phones use sheets"));

  for (const [width, height] of [
    [660, 900],
    [1000, 420],
  ]) {
    test(`item settings at ${width}x${height}`, async ({ fake, page }) => {
      await page.setViewportSize({ width, height });
      await open(page, fake, `/items/${SPEC}`);
      for (const name of ["Auto Approve", "Auto Merge"]) {
        await setting(page, name).click();
        await expectOnScreen(page, page.getByRole("menu", { name }));
        await page.keyboard.press("Escape");
      }
    });

    test(`board filters and account menu at ${width}x${height}`, async ({ fake, page }) => {
      await page.setViewportSize({ width, height });
      await open(page, fake, "/board");
      const anchors = page.locator(".px-fb-anchor").getByRole("button");
      await expect(anchors.first()).toBeVisible();
      const n = await anchors.count();
      for (let i = 0; i < n; i++) {
        await anchors.nth(i).click();
        await expectOnScreen(page, page.locator(".px-popover"));
        await page.keyboard.press("Escape");
      }
      await page.getByRole("button", { name: "Account menu" }).click();
      await expectOnScreen(page, page.getByRole("menu", { name: "Account menu" }));
    });

    test(`form selects and dependency popup at ${width}x${height}`, async ({ fake, page }) => {
      await page.setViewportSize({ width, height });
      await open(page, fake, `/items/${ONE_OFF}/edit`);
      const add = page.getByRole("button", { name: "Add dependency" });
      await expect(add).toBeVisible();
      const was = await sideways(page);
      await add.click();
      await expectOnScreen(page, page.locator(".px-popover"), was);
      await page.keyboard.press("Escape");
      const selects = page.locator("button.px-select:enabled");
      await expect(selects.first()).toBeVisible();
      for (let i = 0; i < (await selects.count()); i++) {
        await selects.nth(i).click();
        await expectOnScreen(page, page.locator(".px-field__box > .px-menu"), was);
        await page.keyboard.press("Escape");
      }
    });
  }

  test("follows a window that gets narrower while it is open", async ({ fake, page }) => {
    await open(page, fake, `/items/${SPEC}`);
    await setting(page, "Auto Approve").click();
    const menu = page.getByRole("menu", { name: "Auto Approve" });
    await expectOnScreen(page, menu);
    await page.setViewportSize({ width: 700, height: 900 });
    await menu.scrollIntoViewIfNeeded();
    await expect
      .poll(() => menu.evaluate((e) => e.getBoundingClientRect().right <= innerWidth))
      .toBe(true);
  });
});
