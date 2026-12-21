import type { Locator, Page } from "@playwright/test";
import { boardOf, ONE_OFF, oneOff, SPEC, spec, withProjects } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

async function open(page: Page, fake: Fake, path: string) {
  fake.setSystem(withProjects());
  fake.setItem({ ...spec, autoApproveSetting: { own: null, default: true } });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(page.locator("main h1").first()).toBeAttached();
  // A panel that loads later pushes an open popup and its button down the page.
  await expect(page.locator('main [aria-busy="true"]')).toHaveCount(0);
}

const sideways = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
async function expectOnScreen(page: Page, popup: Locator, was = 0) {
  await expect(popup).toBeVisible();
  // Polled: a placement that follows a resize observer lands a frame after the layout change.
  await expect
    .poll(
      () =>
        popup.evaluate((e) => {
          const b = e.getBoundingClientRect();
          const d = document.documentElement;
          return [b.left < 0, b.top < 0, b.right > d.clientWidth, b.bottom > innerHeight];
        }),
      { message: "cut off: left, top, right, bottom" },
    )
    .toEqual([false, false, false, false]);
  expect(await sideways(page)).toBe(was);
}

async function closeWithEscape(page: Page, popup: Locator, opener: Locator) {
  await page.keyboard.press("Escape");
  await expect(popup).toHaveCount(0);
  await expect(opener).toBeFocused();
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
        const menu = page.getByRole("menu", { name });
        await setting(page, name).click();
        await expectOnScreen(page, menu);
        await closeWithEscape(page, menu, setting(page, name));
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
        await closeWithEscape(page, page.locator(".px-popover"), anchors.nth(i));
      }
      await page.getByRole("button", { name: "Account menu" }).click();
      await expectOnScreen(page, page.getByRole("menu", { name: "Account menu" }));
    });

    test(`form selects and dependency popup at ${width}x${height}`, async ({ fake, page }) => {
      await page.setViewportSize({ width, height });
      fake.setItem({ ...oneOff, agent: "claude", model: "opus" });
      await open(page, fake, `/items/${ONE_OFF}/edit`);
      const add = page.getByRole("button", { name: "Add dependency" });
      await expect(add).toBeVisible();
      const was = await sideways(page);
      await add.click();
      await expectOnScreen(page, page.locator(".px-popover"), was);
      await closeWithEscape(page, page.locator(".px-popover"), add);
      const selects = page.locator("button.px-select:enabled");
      await expect(selects.first()).toBeVisible();
      for (let i = 0; i < (await selects.count()); i++) {
        await selects.nth(i).click();
        await expectOnScreen(page, page.locator(".px-field__box > .px-menu"), was);
        await closeWithEscape(page, page.locator(".px-field__box > .px-menu"), selects.nth(i));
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

  test("a board filter menu follows its chip to the next line", async ({ fake, page }) => {
    await page.setViewportSize({ width: 1280, height: 900 });
    fake.setBoard(boardOf(24));
    await open(page, fake, "/board");
    await expect(page.locator(".px-fb-count")).toHaveText("24 items");
    const chip = page.locator(".px-fb-chip__main", { hasText: "Columns" });
    const top = () => chip.evaluate((e) => e.getBoundingClientRect().top);
    const first = await top();
    // The width where the chip just fits depends on the font, so it is measured, not fixed.
    const fit = await page.locator(".px-fb-anchor", { has: chip }).evaluate((a) => {
      const pad = parseFloat(getComputedStyle(a.closest(".px-fb-bar") as Element).paddingRight);
      const scrollbar = innerWidth - document.documentElement.clientWidth;
      return Math.ceil(a.getBoundingClientRect().right + pad + scrollbar);
    });
    await page.setViewportSize({ width: fit, height: 900 });
    expect(await top()).toBe(first);
    await chip.click();
    const menu = page.getByRole("dialog", { name: "Columns" });
    await expect(menu).toBeVisible();
    const row = menu.locator("label.px-check:has(input:enabled)").first();
    const name = (await row.textContent())?.trim() ?? "";
    await row.click();
    await expect(chip).toContainText(name);
    // The fault needs the chip to wrap: its top must move down after the tick.
    await expect.poll(top).toBeGreaterThan(first);
    await expectOnScreen(page, menu);
  });
});
