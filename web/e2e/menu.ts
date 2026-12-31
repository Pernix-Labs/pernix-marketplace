import { expect, type Page } from "@playwright/test";

export const more = (page: Page) =>
  page.locator(".px-ihead__actions").getByRole("button", { name: "More", exact: true });
const menu = (page: Page) => page.getByRole("menu", { name: "More", exact: true });

export const entry = (page: Page, label: string) =>
  menu(page).getByRole("menuitem", { name: new RegExp(`^${label}`) });

export async function openMenu(page: Page): Promise<void> {
  await more(page).click();
  await expect(menu(page)).toBeVisible();
}

export async function choose(page: Page, label: string): Promise<void> {
  await openMenu(page);
  await entry(page, label).click();
}

export async function expectEntry(page: Page, label: string, there = true): Promise<void> {
  await expect
    .poll(async () => {
      if ((await more(page).count()) === 0) return false;
      await openMenu(page);
      const n = await entry(page, label).count();
      await page.keyboard.press("Escape");
      await expect(menu(page)).toHaveCount(0);
      return n === 1;
    })
    .toBe(there);
}
