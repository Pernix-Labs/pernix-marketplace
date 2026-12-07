import type { Page } from "@playwright/test";
import { ASSIGN } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const PATH = "/scratch/worktrees/pernix/watch-cursor";
const v = ASSIGN.working;

async function open(page: Page, fake: Fake, isMobile: boolean) {
  fake.setItem(v);
  await page.clock.install();
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(isMobile ? `/items/${v.id}` : `/items/${v.id}/assignments`);
  await expect.poll(() => fake.streams()).toBe(1);
  return page.getByRole("button", { name: `Copy path ${PATH}`, exact: true });
}

const clip = (page: Page) => page.evaluate(() => navigator.clipboard.readText());
const clear = (page: Page) => page.evaluate(() => navigator.clipboard.writeText(""));
const tip = (page: Page) => page.locator(".px-tip");
const live = (page: Page) =>
  page.locator('[role="status"][aria-live="polite"]', { hasText: "Copied" });

test("path click copies the exact path; Copied shows, is announced, then hides", async ({
  fake,
  page,
  isMobile,
}) => {
  const link = await open(page, fake, isMobile);
  await expect(link).toHaveText(PATH);
  await link.click();
  await expect.poll(() => clip(page)).toBe(PATH);
  await expect(tip(page)).toBeVisible();
  await expect(tip(page)).toHaveText("Copied");
  await expect(live(page)).toHaveCount(1);
  await expect(link).toBeFocused();
  await page.clock.runFor(1500);
  await expect(tip(page)).toBeHidden();
  await clear(page);
  await link.click();
  await expect.poll(() => clip(page)).toBe(PATH);
  await expect(tip(page)).toBeVisible();
  await expect(tip(page)).toHaveText("Copied");
  await expect(live(page)).toHaveCount(1);
});

test("keyboard: focus ring shows, Enter and Space copy", async ({ fake, page, isMobile }) => {
  const link = await open(page, fake, isMobile);
  await link.focus();
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Tab");
  await expect(link).toBeFocused();
  await expect(link).toHaveCSS("outline-style", "solid");
  for (const key of ["Enter", "Space"]) {
    await clear(page);
    await page.keyboard.press(key);
    await expect.poll(() => clip(page)).toBe(PATH);
    await expect(tip(page)).toHaveText("Copied");
  }
});
