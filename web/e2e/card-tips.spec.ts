import type { Locator, Page } from "@playwright/test";
import { boardOf, entry, itemFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

test.beforeEach(({ isMobile }, info) => {
  test.skip(
    isMobile !== info.tags.includes("@phone"),
    "desktop tests skip the phone, the @phone test skips the desktop",
  );
});

const tip = (page: Page) => page.getByRole("tooltip");
const live = (page: Page) => page.locator("[data-copy-live]");

async function box(l: Locator) {
  const b = await l.boundingBox();
  if (!b) throw new Error("no box");
  return b;
}

const inside = (icon: Locator, frame: string) =>
  icon.evaluate((el, sel) => {
    const f = el.closest(sel)?.getBoundingClientRect();
    const r = el.getBoundingClientRect();
    return !!f && r.top >= f.top && r.bottom <= f.bottom && r.left >= f.left && r.right <= f.right;
  }, frame);

/** Above the icon with a 6 px gap, centred on it or held 8 px from the window edge. */
async function expectPlaced(page: Page, icon: Locator) {
  await expect(tip(page)).toHaveText((await icon.getAttribute("data-tip")) ?? "");
  const b = await box(icon);
  const t = await box(tip(page));
  const { width } = page.viewportSize() ?? { width: 0 };
  const left = Math.min(Math.max(b.x + b.width / 2 - t.width / 2, 8), width - t.width - 8);
  expect(Math.abs(b.y - (t.y + t.height) - 6)).toBeLessThan(1);
  expect(Math.abs(t.x - left)).toBeLessThan(1);
}

/** Every card carries a priority and a size icon. */
function fullBoard() {
  const board = boardOf(24);
  return {
    ...board,
    entries: board.entries.map((e) => ({
      ...e,
      priority: "urgent" as const,
      size: "large" as const,
    })),
  };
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

test("a menu over the cards closes an open tooltip and no tooltip opens through it", async ({
  fake,
  page,
}) => {
  await ready(page, fake, fullBoard());
  const card = (await shownCards(page))[0];
  const own = await box(card.locator("[data-tip]").first());
  await card.locator(".px-card__link").focus();
  await page.mouse.move(own.x + own.width / 2, own.y + own.height / 2);
  await expect(tip(page)).toBeVisible();
  await page.keyboard.press("m");
  await expect(
    page.getByRole("menu", { name: "Move to" }).getByRole("menuitemradio"),
  ).not.toHaveCount(0);
  await expect(tip(page)).toBeHidden();

  const covered = await page.locator(".px-card [data-tip]").evaluateAll((els) =>
    els
      .map((el) => el.getBoundingClientRect())
      .map((r) => ({ x: r.x + r.width / 2, y: r.y + r.height / 2 }))
      .filter((p) => document.elementFromPoint(p.x, p.y)?.closest(".px-mv-menu")),
  );
  expect(covered.length).toBeGreaterThan(0);
  for (const p of covered) {
    await page.mouse.move(p.x, p.y);
    await expect(tip(page)).toBeHidden();
  }
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu", { name: "Move to" })).toHaveCount(0);
  const last = covered[covered.length - 1];
  await page.mouse.move(last.x + 1, last.y);
  await expect(tip(page)).toBeVisible();
});

test("a tooltip closes when the pointer leaves the window", async ({ fake, page }) => {
  await ready(page, fake);
  const b = await box((await shownCards(page))[0].locator("[data-tip]").first());
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
  await expect(tip(page)).toBeVisible();
  await page.mouse.move(-20, b.y);
  await expect(tip(page)).toBeHidden();
});

test("the pointer crosses the gap to a tooltip above its icon, and sideways to the next icon switches at once", async ({
  fake,
  page,
}) => {
  await ready(page, fake, fullBoard());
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
  // The sticky header would cover the icon at the window top, so the test takes it out of flow.
  await page.locator(".px-header").evaluate((h) => {
    h.style.position = "static";
  });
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
  expect(await inside(icon, ".px-col__cards")).toBe(false);
  await page.keyboard.press("ArrowRight");
  await expect(tip(page)).toHaveText((await icon.getAttribute("data-tip")) ?? "");
  expect(await inside(icon, ".px-col__cards")).toBe(true);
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

test("an icon cut at the side of the board scrolls into view and keeps its tooltip", async ({
  fake,
  page,
}) => {
  await page.setViewportSize({ width: 900, height: 700 });
  await ready(page, fake, fullBoard());
  const card = page.locator(".px-col").nth(4).locator(".px-card").first();
  const icon = card.locator("[data-tip]").first();
  await icon.evaluate((el) => {
    const cols = el.closest(".px-board__cols");
    const right = cols?.getBoundingClientRect().right ?? 0;
    cols?.scrollBy({ left: el.getBoundingClientRect().left - right + 4, behavior: "instant" });
  });
  await card.locator(".px-card__link").evaluate((el: HTMLElement) => {
    el.focus({ preventScroll: true });
  });
  expect(await inside(icon, ".px-board__cols")).toBe(false);
  await page.keyboard.press("ArrowRight");
  // A smooth scroll moves the icon after the tooltip opened and closes it on the way.
  await expect.poll(() => inside(icon, ".px-board__cols")).toBe(true);
  await expectPlaced(page, icon);
});

test("a tooltip near the right window edge does not shift the next one", async ({ fake, page }) => {
  await ready(page, fake, fullBoard());
  const card = page.locator(".px-col", { hasText: "Code Review" }).locator(".px-card").nth(1);
  for (const icon of [card.locator(".px-glyph--size"), card.locator(".px-agent, .px-who")]) {
    await icon.hover({ force: true });
    await expectPlaced(page, icon);
  }
});

test("arrows pressed right after Tab keep their tooltip while the board still scrolls", async ({
  fake,
  page,
}) => {
  await page.setViewportSize({ width: 900, height: 700 });
  await ready(page, fake, fullBoard());
  const cols = page.locator(".px-board__cols");
  const left = () => cols.evaluate((c) => c.scrollLeft);
  // Ten frames in a row without movement.
  const atRest = () =>
    cols.evaluate(async (c) => {
      for (let still = 0, x = c.scrollLeft; still < 10; x = c.scrollLeft) {
        await new Promise((r) => requestAnimationFrame(r));
        still = c.scrollLeft === x ? still + 1 : 0;
      }
    });
  // The pointer rests on the board, so cards slide under it; the wheel below needs it there.
  await page.mouse.move(450, 300);
  const links = page.locator(".px-card__link");
  await links.first().evaluate((el: HTMLElement) => el.focus());
  const focused = page.locator(".px-card:has(.px-card__link:focus)");
  const count = await links.count();
  const icon = focused.locator("[data-tip]").nth(1);
  for (let i = 1; i < count; i++) {
    do await page.keyboard.press("Tab");
    while ((await focused.count()) === 0);
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("ArrowRight");
    await atRest();
    await expectPlaced(page, icon);
  }
  await expect(links.last()).toBeFocused();

  const before = await left();
  expect(before).toBeGreaterThan(0);
  await page.mouse.wheel(-40, 0);
  await expect.poll(left).not.toBe(before);
  await expect(tip(page)).toBeHidden();
});

test('the focus ring of the "i" is 3:1 on each chip after Escape closed the tooltip', async ({
  fake,
  page,
}) => {
  const id = "it_0000000001";
  const at = Date.now() - 40 * 60_000;
  const red = {
    kind: "attention" as const,
    reason: { "agent-stopped": { woken: at } },
    raisedAt: at,
  };
  const chips = {
    grey: { standing: { wait: { until: Date.now(), what: "load test" } } },
    red: { flags: [red], standing: { red } },
  };
  const ratios: Record<string, number> = {};
  for (const [name, chip] of Object.entries(chips)) {
    const e = { ...entry(1), id, status: "in-progress" as const, ...chip };
    await ready(page, fake, { ...boardOf(0), entries: [e] });
    const info = page.locator(".px-card .px-info");
    for (const colorScheme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme });
      await info.focus();
      await page.keyboard.press("Shift+Tab");
      await page.keyboard.press("Tab");
      await expect(info).toBeFocused();
      await page.keyboard.press("Escape");
      await expect(tip(page)).toHaveCount(0);
      await expect(info).toBeFocused();
      ratios[`${name} ${colorScheme}`] = await info.evaluate((el) => {
        const g = document.createElement("canvas").getContext("2d");
        if (!g) throw new Error("no canvas");
        const light = (color: string) => {
          g.fillStyle = color;
          g.fillRect(0, 0, 1, 1);
          const [r = 0, gr = 0, b = 0] = [...g.getImageData(0, 0, 1, 1).data].map((v) => {
            const c = v / 255;
            return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
          });
          return 0.2126 * r + 0.7152 * gr + 0.0722 * b + 0.05;
        };
        const chipOf = el.closest(".px-flag");
        if (!chipOf) throw new Error("no chip");
        const a = light(getComputedStyle(el).outlineColor);
        const b = light(getComputedStyle(chipOf).backgroundColor);
        return Math.round((Math.max(a, b) / Math.min(a, b)) * 10) / 10;
      });
    }
  }
  expect(Object.keys(ratios)).toHaveLength(4);
  for (const [chip, ratio] of Object.entries(ratios))
    expect.soft(ratio, chip).toBeGreaterThanOrEqual(3);
});

test.describe("on a touch screen", () => {
  test.use({ hasTouch: true });

  test('a tap on the "i" of a chip shows its text and opens nothing; in the item dialog Escape closes only the tooltip', async ({
    fake,
    page,
  }) => {
    const id = "it_0000000001";
    const standing = { wait: { until: Date.now(), what: "load test" } };
    fake.setItem(itemFor("in-progress", { id, standing }));
    await ready(page, fake, {
      ...boardOf(0),
      entries: [{ ...entry(1), id, status: "in-progress", standing }],
    });
    const info = (host: string) => page.locator(`${host} .px-info`);
    const tapped = async (host: string) => {
      await info(host).tap();
      await expect(tip(page)).toHaveText("Load test");
    };

    await tapped(".px-card");
    await expect(page).toHaveURL(/\/board$/);
    await expect(page.locator(".px-ihead")).toHaveCount(0);

    await page.locator(".px-card__title").tap();
    await expect(page.locator(".px-ihead")).toBeVisible();
    await tapped(".px-ihead");
    await page.keyboard.press("Escape");
    await expect(tip(page)).toHaveCount(0);
    await expect(page.locator(".px-ihead")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator(".px-ihead")).toHaveCount(0);
  });
});

test('a click on an "i" before the tooltip code is here opens its tooltip once it is', async ({
  fake,
  page,
}) => {
  const id = "it_0000000001";
  const standing = { wait: { until: Date.now(), what: "load test" } };
  fake.setItem(itemFor("in-progress", { id, standing }));
  for (const [path, host] of [
    ["/board", ".px-card"],
    [`/items/${id}`, ".px-ihead"],
  ]) {
    let release = () => {};
    const held = new Promise<void>((done) => {
      release = done;
    });
    await page.route("**/assets/tips-*.js", async (route) => {
      await held;
      await route.continue();
    });
    await ready(page, fake, {
      ...boardOf(0),
      entries: [{ ...entry(1), id, status: "in-progress", standing }],
    });
    if (path !== "/board") await page.goto(path);
    await page.locator(`${host} .px-info`).click();
    await expect(tip(page)).toHaveCount(0);
    release();
    await expect(tip(page)).toHaveText("Load test");
    await page.unroute("**/assets/tips-*.js");
  }
});

test("two chips in one row of a card stand on the same top line", { tag: "@phone" }, async ({
  fake,
  page,
}) => {
  const now = Date.now();
  await ready(page, fake, {
    ...boardOf(0),
    entries: [
      {
        ...entry(1),
        id: "it_0000000001",
        status: "planned",
        flags: [
          {
            kind: "blocked",
            reason: { dependency: { target: "it_0000000002", until: "start", abandoned: false } },
            raisedAt: now - 120 * 60_000,
          },
        ],
        standing: { quietSince: now - 30 * 60_000 },
      },
    ],
  });
  // The chips, not their wrappers: a chip outside its span stands 2 px higher.
  const chips = page.locator(".px-card__flags .px-flag");
  await expect(chips).toHaveCount(2);
  const top = async (l: Locator) => (await box(l)).y;
  expect(await top(chips.nth(0))).toBe(await top(chips.nth(1)));
});
