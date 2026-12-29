import type { Page } from "@playwright/test";
import { expect, test } from "./test";

const keys = (page: Page) => page.getByRole("region", { name: "Keyboard shortcuts", exact: true });
const row = (page: Page, name: string) =>
  keys(page)
    .locator(".px-set__row")
    .filter({ has: page.locator(".px-set__name", { hasText: new RegExp(`^${name}$`) }) });
const btn = (page: Page, name: string, b: "Change" | "Reset") =>
  row(page, name).getByRole("button", { name: b, exact: true });

/** One real press and release at the button's centre as it stands before the press (TC5 step 5). */
async function press(page: Page, name: string, b: "Change" | "Reset") {
  // Parts of Settings above the shortcuts land late and push them down: read the box once all have landed.
  await expect(page.locator(".px-set [aria-busy=true]")).toHaveCount(0);
  const box = await btn(page, name, b).boundingBox();
  if (!box) throw new Error(`${name} ${b} has no box`);
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.up();
}

for (const [os, platform, mod] of [
  ["mac", "MacIntel", "Meta"],
  ["win", "Win32", "Control"],
] as const) {
  test.describe(os, () => {
    test.beforeEach(async ({ fake, page }) => {
      await page.addInitScript(
        (p) => Object.defineProperty(navigator, "platform", { get: () => p }),
        platform,
      );
      await page.request.post("/api/session", { data: { token: fake.issueToken() } });
      await page.goto("/settings");
    });

    test("a refusal on New item stays on blur, one click on Board Reset resets Board (TC5)", async ({
      page,
    }) => {
      const board = row(page, "Board").locator("kbd");
      const initial = await board.textContent();
      await btn(page, "New item", "Change").click();
      await page.keyboard.press(`${mod}+Shift+KeyB`);
      await btn(page, "Board", "Change").click();
      await page.keyboard.press(`${mod}+Shift+Enter`);
      await btn(page, "New item", "Reset").click();
      await expect(row(page, "New item").getByRole("alert")).toHaveText("Taken by Board.");
      await press(page, "Board", "Reset");
      await expect(board).toHaveText(initial ?? "");
      await expect(btn(page, "Board", "Reset")).toBeDisabled();
    });

    test("recording on New item, one click on Board Change starts recording on Board (TC5)", async ({
      page,
    }) => {
      await btn(page, "New item", "Change").click();
      await expect(row(page, "New item")).toContainText("Press the new shortcut");
      await press(page, "Board", "Change");
      await expect(row(page, "Board")).toContainText("Press the new shortcut");
      await expect(row(page, "New item")).not.toContainText("Press the new shortcut");
    });
  });
}
