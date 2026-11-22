import type { Page } from "@playwright/test";
import { expect, test } from "./test";

const canvas = (page: Page) =>
  page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue("--canvas").trim(),
  );

test("menu Dark persists across reload with no light flash", async ({ fake, page }, info) => {
  test.skip(info.project.name === "mobile", "the theme menu is desktop only");
  await page.emulateMedia({ colorScheme: "light" });
  await page.addInitScript(() => {
    document.addEventListener("DOMContentLoaded", () => {
      (window as unknown as { dcl: string }).dcl = getComputedStyle(document.documentElement)
        .getPropertyValue("--canvas")
        .trim();
    });
  });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  const light = await canvas(page);

  await page.getByRole("button", { name: "Account menu" }).click();
  await page.getByRole("menuitemradio", { name: "Dark" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  const dark = await canvas(page);
  expect(dark).not.toBe(light);

  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  expect(await page.evaluate(() => (window as unknown as { dcl: string }).dcl)).toBe(dark);
  await page.getByRole("button", { name: "Account menu" }).click();
  await expect(page.getByRole("menuitemradio", { name: "Dark" })).toHaveAttribute(
    "aria-checked",
    "true",
  );
});

test("system theme follows the color scheme", async ({ page }) => {
  await page.goto("/board");
  await expect(page.locator("html")).not.toHaveAttribute("data-theme");
  await page.emulateMedia({ colorScheme: "light" });
  const light = await canvas(page);
  await page.emulateMedia({ colorScheme: "dark" });
  const dark = await canvas(page);
  expect(dark).not.toBe(light);
  await page.evaluate(() => {
    document.documentElement.dataset.theme = "dark";
  });
  await page.emulateMedia({ colorScheme: "light" });
  expect(await canvas(page)).toBe(dark);
});
