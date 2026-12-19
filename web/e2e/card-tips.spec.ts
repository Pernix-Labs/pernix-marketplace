import type { Locator, Page } from "@playwright/test";
import { boardOf } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

test.skip(({ isMobile }) => isMobile, "card tooltips are desktop only");

const tip = (page: Page) => page.getByRole("tooltip");
const live = (page: Page) => page.locator("[data-copy-live]");

async function box(l: Locator) {
  const b = await l.boundingBox();
  if (!b) throw new Error("no box");
  return b;
}

async function ready(page: Page, fake: Fake, board = boardOf(24)) {
  fake.setBoard(board);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

/** The first card of every column that lies fully inside the window, left to right. */
async function shownCards(page: Page): Promise<Locator[]> {
  const { width } = page.viewportSize() ?? { width: 0 };
  const cols = page.locator(".px-col");
  const out: Locator[] = [];
  for (let i = 0; i < (await cols.count()); i++) {
    const b = await cols.nth(i).boundingBox();
    const card = cols.nth(i).locator(".px-card").first();
    if (b && b.x >= 0 && b.x + b.width <= width && (await card.count()) > 0) out.push(card);
  }
  return out;
}

test("mouse on an icon in the first and last visible column shows its text inside the window", async ({
  fake,
  page,
}) => {
  await ready(page, fake);
  const cards = await shownCards(page);
  expect(cards.length).toBeGreaterThan(1);
  const { width, height } = page.viewportSize() ?? { width: 0, height: 0 };
  const edges = [
    { card: cards[0], pick: "first" },
    { card: cards[cards.length - 1], pick: "last" },
  ] as const;
  for (const { card, pick } of edges) {
    const icon =
      pick === "first" ? card.locator("[data-tip]").first() : card.locator("[data-tip]").last();
    const b = await box(icon);
    await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
    await expect(tip(page)).toHaveText((await icon.getAttribute("data-tip")) ?? "");
    const t = await box(tip(page));
    expect(t.x).toBeGreaterThanOrEqual(0);
    expect(t.y).toBeGreaterThanOrEqual(0);
    expect(t.x + t.width).toBeLessThanOrEqual(width);
    expect(t.y + t.height).toBeLessThanOrEqual(height);
    await page.mouse.move(0, 0);
    await expect(tip(page)).toBeHidden();
  }
});

test("arrow keys walk the icons and speak each; Escape closes and keeps focus", async ({
  fake,
  page,
}) => {
  await ready(page, fake);
  const card = (await shownCards(page))[0];
  const link = card.locator(".px-card__link");
  const tips = await card
    .locator("[data-tip]")
    .evaluateAll((els) => els.map((e) => e.getAttribute("data-tip") ?? ""));
  expect(tips.length).toBeGreaterThan(1);
  await link.focus();

  await page.keyboard.press("ArrowRight");
  await expect(tip(page)).toHaveText(tips[0]);
  await expect(live(page)).toHaveText(tips[0]);
  await page.keyboard.press("ArrowRight");
  await expect(tip(page)).toHaveText(tips[1]);
  await expect(live(page)).toHaveText(tips[1]);

  await page.keyboard.press("Escape");
  await expect(tip(page)).toBeHidden();
  await expect(link).toBeFocused();

  await page.keyboard.press("ArrowLeft");
  await expect(tip(page)).toHaveText(tips[tips.length - 1]);
  await page.keyboard.press("ArrowRight");
  await expect(tip(page)).toHaveText(tips[tips.length - 1]);
});

test("middle click on an icon opens the item in a new tab", async ({ fake, page, context }) => {
  await ready(page, fake);
  const card = (await shownCards(page))[0];
  const id = await card.getAttribute("data-id");
  const b = await box(card.locator("[data-tip]").first());
  const [opened] = await Promise.all([
    context.waitForEvent("page"),
    page.mouse.click(b.x + b.width / 2, b.y + b.height / 2, { button: "middle" }),
  ]);
  await expect(opened).toHaveURL(new RegExp(`/items/${id}$`));
  await opened.close();
});

test("drag from an icon moves the card and no tooltip is open", async ({ fake, page }) => {
  await ready(page, fake);
  await expect(page.locator("[inert]")).toHaveCount(0);
  const card = (await shownCards(page))[0];
  const b = await box(card.locator("[data-tip]").first());
  const x = b.x + b.width / 2;
  const y = b.y + b.height / 2;
  await page.mouse.move(x, y);
  await expect(tip(page)).toBeVisible();
  await page.mouse.down();
  await expect(tip(page)).toBeHidden();
  await page.mouse.move(x + 30, y + 30, { steps: 2 });
  await expect(page.locator(".px-card--ghost")).toHaveCount(1);
  await expect(tip(page)).toBeHidden();
  await page.keyboard.press("Escape");
  await page.mouse.up();
  await expect(page.locator(".px-card--ghost")).toHaveCount(0);
});

async function stepY(page: Page, x: number, from: number, to: number) {
  const dir = to >= from ? 1 : -1;
  for (let y = from; dir > 0 ? y <= to : y >= to; y += dir) {
    await page.mouse.move(x, y);
    await expect(tip(page)).toBeVisible();
  }
}

test("Escape closes a tooltip opened by the mouse while focus is on the page", async ({
  fake,
  page,
}) => {
  await ready(page, fake);
  const icon = (await shownCards(page))[0].locator("[data-tip]").first();
  const b = await box(icon);
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
  await expect(tip(page)).toBeVisible();
  expect(await page.evaluate(() => document.activeElement === document.body)).toBe(true);
  await page.keyboard.press("Escape");
  await expect(tip(page)).toBeHidden();
});

test("the pointer crosses the gap to a tooltip above its icon, and sideways to the next icon switches at once", async ({
  fake,
  page,
}) => {
  const board = boardOf(24);
  const entries = board.entries.map((e) => ({
    ...e,
    priority: "urgent" as const,
    size: "large" as const,
  }));
  await ready(page, fake, { ...board, entries });
  const icons = (await shownCards(page))[0].locator(".px-card__icons [data-tip]");
  const a = await box(icons.nth(0));
  const next = await box(icons.nth(1));
  const x = a.x + a.width / 2;
  const y = a.y + a.height / 2;
  await page.mouse.move(x, y);
  await expect(tip(page)).toBeVisible();
  const t = await box(tip(page));
  expect(t.y + t.height).toBeLessThan(a.y);
  await stepY(page, x, Math.floor(a.y), Math.ceil(t.y));
  await page.mouse.move(x, y);
  await page.mouse.move(next.x + next.width / 2, y, { steps: 4 });
  await expect(tip(page)).toHaveText((await icons.nth(1).getAttribute("data-tip")) ?? "");
});

test("the pointer crosses the gap to a tooltip below its icon in 1 px steps", async ({
  fake,
  page,
}) => {
  // Scrolled to the bottom, the icon sits near the window top: no room above it.
  await page.setViewportSize({ width: 1440, height: 200 });
  await ready(page, fake);
  await page.evaluate(() => window.scrollTo(0, Number.MAX_SAFE_INTEGER));
  const icon = (await shownCards(page))[0].locator("[data-tip]").first();
  const b = await box(icon);
  expect(b.y).toBeLessThan(30);
  const x = b.x + b.width / 2;
  await page.mouse.move(x, b.y + b.height / 2);
  await expect(tip(page)).toBeVisible();
  const t = await box(tip(page));
  expect(t.y).toBeGreaterThan(b.y + b.height);
  await stepY(page, x, Math.floor(b.y + b.height), Math.floor(t.y + t.height));
});

test("an icon clipped by its column scrolls into view before its tooltip opens", async ({
  fake,
  page,
}) => {
  const board = boardOf(24);
  await ready(page, fake, {
    ...board,
    entries: board.entries.map((e) => ({
      ...e,
      status: "draft",
      title: "A title long enough to wrap over several lines in a narrow card ".repeat(3),
    })),
  });
  const col = page.locator(".px-col__cards").first();
  // Scroll so the icons of card 2 are above the column top while its link stays visible.
  await col.evaluate((c) => {
    const card = c.querySelectorAll(".px-card")[1];
    c.scrollTop += card.getBoundingClientRect().top - c.getBoundingClientRect().top + 30;
  });
  const card = col.locator(".px-card").nth(1);
  await card.locator(".px-card__link").focus();
  const icon = card.locator("[data-tip]").first();
  const inColumn = () =>
    icon.evaluate((el) => {
      const cols = el.closest(".px-col__cards")?.getBoundingClientRect();
      const r = el.getBoundingClientRect();
      return !!cols && r.top >= cols.top && r.bottom <= cols.bottom;
    });
  expect(await inColumn()).toBe(false);
  await page.keyboard.press("ArrowRight");
  await expect(tip(page)).toHaveText((await icon.getAttribute("data-tip")) ?? "");
  expect(await inColumn()).toBe(true);
  const { width, height } = page.viewportSize() ?? { width: 0, height: 0 };
  const t = await box(tip(page));
  expect(t.x).toBeGreaterThanOrEqual(0);
  expect(t.y).toBeGreaterThanOrEqual(0);
  expect(t.x + t.width).toBeLessThanOrEqual(width);
  expect(t.y + t.height).toBeLessThanOrEqual(height);
  const c = await box(page.locator(".px-col__cards").first());
  await page.mouse.move(c.x + c.width / 2, c.y + c.height - 4);
  await page.mouse.wheel(0, -40);
  await expect(tip(page)).toBeHidden();
});
