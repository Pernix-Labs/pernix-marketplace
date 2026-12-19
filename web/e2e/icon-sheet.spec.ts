import type { Page } from "@playwright/test";
import { boardOf } from "./fake/fixtures";
import { expect, test } from "./test";

const TITLE = "What the icons mean";
const GROUPS = ["Type", "Category", "Priority", "Size", "Effort", "Docs", "Agent"];
const NOTES = ["Medium is not shown on cards", "Tiny is not shown on Tasks"];
const isMobile = (page: Page) => (page.viewportSize()?.width ?? 0) < 640;
const opener = (page: Page) => page.getByRole("button", { name: TITLE, exact: true });
const sheet = (page: Page) => page.getByRole("dialog", { name: TITLE });
const overflow = (page: Page) =>
  page.evaluate(() =>
    Math.max(
      ...[
        document.documentElement,
        ...document.querySelectorAll<HTMLElement>(
          ".px-dialog__body, .px-sheet__body, .px-iconsheet",
        ),
      ].map((el) => el.scrollWidth - el.clientWidth),
    ),
  );

test("icon sheet explains every icon, closes on Escape and keeps the filter", async ({
  fake,
  page,
}) => {
  fake.setBoard(boardOf(24));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  const search = page.getByRole("textbox", { name: "Search items" });
  await search.fill("item");
  const url = page.url();

  if (isMobile(page)) {
    const box = await opener(page).boundingBox();
    expect(box?.width ?? 0).toBeGreaterThanOrEqual(44);
    expect(box?.height ?? 0).toBeGreaterThanOrEqual(44);
  }
  await opener(page).click();
  const dialog = sheet(page);
  await expect(dialog).toBeVisible();

  for (const g of GROUPS) {
    const heading = dialog.getByRole("heading", { name: g, exact: true });
    await heading.scrollIntoViewIfNeeded();
    await expect(heading).toBeInViewport();
  }
  for (const n of NOTES) {
    const note = dialog.getByText(n);
    await note.scrollIntoViewIfNeeded();
    await expect(note).toBeVisible();
  }
  expect(await overflow(page)).toBeLessThanOrEqual(0);

  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(opener(page)).toBeFocused();
  expect(page.url()).toBe(url);
  await expect(search).toHaveValue("item");
});
