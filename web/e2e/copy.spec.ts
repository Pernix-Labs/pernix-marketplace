import type { Page } from "@playwright/test";
import { boardOf } from "./fake/fixtures";
import { expect, test } from "./test";

async function ready(page: Page, fake: { issueToken(): string }, path = "/board") {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

test("an id copies exactly the id, the button shows a checkmark and is disabled, and the click stays on the board", async ({
  fake,
  page,
}) => {
  const b = boardOf(3);
  fake.setBoard(b);
  await ready(page, fake);
  const id = b.entries[0].id;
  const card = page.locator(`.px-card[data-id="${id}"]`);
  const copy = card.getByRole("button", { name: `Copy ${id}` });
  await copy.click();
  await expect(copy).toBeDisabled();
  await expect(copy).toHaveClass(/px-copy--done/);
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(id);
  expect(new URL(page.url()).pathname).toBe("/board");
  await expect(copy).toBeEnabled({ timeout: 5000 });
});

test("no button sits inside a link or a button on the board", async ({ fake, page }) => {
  fake.setBoard(boardOf(6));
  await ready(page, fake);
  await expect(page.locator(".px-card__link").first()).toBeVisible();
  expect(await page.locator("a button, button button, a a").count()).toBe(0);
});

test("the copy button keeps its space; it shows on hover and always on touch, with a 24 px target there", async ({
  fake,
  page,
}) => {
  const b = boardOf(3);
  fake.setBoard(b);
  await ready(page, fake);
  const copy = page.locator(".px-card").first().locator(".px-copy");
  await expect(copy).toHaveCount(1);
  const touch = await page.evaluate(() => matchMedia("(hover: none), (pointer: coarse)").matches);
  if (touch) {
    await expect(copy).toHaveCSS("opacity", "1");
    const box = await copy.boundingBox();
    expect(Math.min(box?.width ?? 0, box?.height ?? 0)).toBeGreaterThanOrEqual(24);
  } else {
    await expect(copy).toHaveCSS("opacity", "0");
    await page.locator(".px-card").first().hover();
    await expect(copy).toHaveCSS("opacity", "1");
  }
});
