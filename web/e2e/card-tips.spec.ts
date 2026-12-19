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

async function ready(page: Page, fake: Fake) {
  fake.setBoard(boardOf(24));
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
