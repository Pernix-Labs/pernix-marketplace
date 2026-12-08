import type { Page } from "@playwright/test";
import { boardOf } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

// R6 / design C13: on desktop the board fills the viewport and only column lists scroll.
async function ready(page: Page, fake: Fake, width = 1280) {
  await page.setViewportSize({ width, height: 800 });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

const layout = (page: Page) =>
  page.evaluate(() => {
    const cols = document.querySelector<HTMLElement>(".px-board__cols");
    if (!cols) throw new Error("no columns");
    return {
      inner: innerHeight,
      scroll: document.scrollingElement?.scrollHeight,
      pad: Number.parseFloat(getComputedStyle(cols).paddingBottom),
      bar: cols.offsetHeight - cols.clientHeight,
      cols: cols.getBoundingClientRect().bottom,
      wide: cols.scrollWidth > cols.clientWidth,
      bottoms: [...document.querySelectorAll(".px-col")].map(
        (c) => c.getBoundingClientRect().bottom,
      ),
    };
  });

test.describe("desktop", () => {
  test.skip(({ isMobile }) => isMobile, "desktop board");

  test("1280×800, one card per column: columns reach the viewport bottom, page does not scroll", async ({
    fake,
    page,
  }) => {
    fake.setBoard(boardOf(9));
    await ready(page, fake);
    await expect(page.locator(".px-card").first()).toBeVisible();
    const m = await layout(page);
    expect(m.scroll).toBe(m.inner);
    // The horizontal scrollbar of the columns sits at the viewport bottom.
    expect(m.wide).toBe(true);
    expect(m.cols).toBeCloseTo(m.inner, 0);
    expect(m.bottoms.length).toBeGreaterThan(0);
    for (const b of m.bottoms) expect(m.inner - b).toBeCloseTo(m.pad + m.bar, 0);
  });

  test("an overflowing column scrolls its list only", async ({ fake, page }) => {
    fake.setBoard(boardOf(120)); // 14 Draft entries
    await ready(page, fake);
    const draft = page.locator('.px-col[data-status="draft"]');
    await draft.getByRole("button", { name: /^Show \d+ more$/ }).click();
    await expect(draft.locator(".px-card")).toHaveCount(14);
    const m = await layout(page);
    expect(m.scroll).toBe(m.inner);
    for (const b of m.bottoms) expect(m.inner - b).toBeCloseTo(m.pad + m.bar, 0);
    const list = draft.locator(".px-col__cards");
    const moved = await list.evaluate((e) => {
      e.scrollTop = e.scrollHeight;
      return { top: e.scrollTop, page: scrollY };
    });
    expect(moved.top).toBeGreaterThan(0);
    expect(moved.page).toBe(0);
  });

  test("a short viewport keeps 240 px columns and scrolls the page", async ({ fake, page }) => {
    fake.setBoard(boardOf(9));
    await ready(page, fake);
    await page.setViewportSize({ width: 1280, height: 300 });
    await expect(page.locator(".px-card").first()).toBeVisible();
    const h = await page
      .locator(".px-board__cols")
      .evaluate((e) => e.getBoundingClientRect().height);
    expect(h).toBeGreaterThanOrEqual(240);
    const m = await layout(page);
    expect(m.scroll).toBeGreaterThan(m.inner);
  });

  test("Empty and No match keep the centred layout", async ({ fake, page }) => {
    fake.setBoard({ entries: [], at: 0 });
    await ready(page, fake);
    await expect(page.getByRole("heading", { name: "No items yet" })).toBeVisible();
    await expect(page.locator(".px-board__cols")).toHaveCount(0);
    const centred = () =>
      page.evaluate(() => {
        const c = document.querySelector(".px-board__center")?.getBoundingClientRect();
        const m = document.querySelector("main")?.getBoundingClientRect();
        return !!c && !!m && Math.abs(c.bottom - m.bottom) < 1;
      });
    expect(await centred()).toBe(true);

    fake.setBoard(boardOf(9));
    await page.reload();
    // The loading view's search box is replaced on load: typing before that is lost.
    await expect(page.locator(".px-card").first()).toBeVisible();
    await page.getByRole("textbox", { name: "Search items" }).fill("zzz no such item");
    await expect(page.getByRole("heading", { name: "No items match" })).toBeVisible();
    await expect(page.locator(".px-board__cols")).toHaveCount(0);
    expect(await centred()).toBe(true);
  });
});

test("list layout (< 640 px) still scrolls the page", async ({ fake, page }) => {
  fake.setBoard(boardOf(120));
  await ready(page, fake, 375);
  await expect(page.locator(".px-board__list .px-card").first()).toBeVisible();
  await expect(page.locator(".px-board__cols")).toHaveCount(0);
  await page
    .locator(".px-board__list")
    .getByRole("button", { name: /^Show \d+ more$/ })
    .click();
  const m = await page.evaluate(() => ({
    inner: innerHeight,
    scroll: document.scrollingElement?.scrollHeight ?? 0,
  }));
  expect(m.scroll).toBeGreaterThan(m.inner);
});
