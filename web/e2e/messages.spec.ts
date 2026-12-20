import type { Page } from "@playwright/test";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const dialog = (page: Page) => page.getByRole("dialog", { name: "New item" });
const text = (page: Page) => dialog(page).getByRole("textbox", { name: "Message" });

async function open(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  const button = page.getByRole("banner").getByRole("button", { name: "New item" });
  await button.click();
  await expect(dialog(page)).toBeVisible();
}

test("New item opens the dialog over the page with focus in the text", async ({ fake, page }) => {
  await open(page, fake);
  await expect(page).toHaveURL(/\/board(\?.*)?$/);
  await expect(text(page)).toBeFocused();
});

test("the text survives closing and a change of width", async ({ fake, page, isMobile }) => {
  await open(page, fake);
  await text(page).fill("The board jumps");
  await page.keyboard.press("Escape");
  await expect(dialog(page)).toHaveCount(0);
  const opener = page.getByRole("banner").getByRole("button", { name: "New item" });
  await expect(opener).toBeFocused();
  await opener.click();
  await expect(text(page)).toHaveValue("The board jumps");
  await page.setViewportSize(isMobile ? { width: 852, height: 393 } : { width: 393, height: 852 });
  await expect(dialog(page)).toHaveClass(isMobile ? /px-dialog/ : /px-sheet/);
  await expect(text(page)).toHaveValue("The board jumps");
  await expect(text(page)).toBeFocused();
});
