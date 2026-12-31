import type { Page } from "@playwright/test";
import type { BoardEntry, ItemView } from "../src/api";
import { advance, settled } from "./clock";
import { boardOf, itemOf, movesFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { choose, entry, more } from "./menu";
import { expect, test } from "./test";

test.skip(({ isMobile }) => isMobile, "the Move to menu is desktop only");

const focusedId = (page: Page) =>
  page.evaluate(
    () =>
      (document.activeElement as HTMLElement | null)?.closest<HTMLElement>("[data-id]")?.dataset
        .id ?? null,
  );

const NO_NEEDS = {
  reason: false,
  quote: false,
  override: false,
  confirmDrop: false,
  supersededBy: false,
  prRef: false,
};

function setup(fake: Fake): BoardEntry {
  const b = boardOf(24);
  fake.setBoard(b);
  const e = b.entries.find((x) => x.status === "in-progress") as BoardEntry;
  const moves = movesFor("in-progress", "assignee-required").map((m) =>
    m.to === "qa" ? { to: m.to, verdict: { allowed: { needs: NO_NEEDS } } } : m,
  ) as ItemView["moves"];
  fake.setItem(itemOf(e, { moves }));
  return e;
}

async function tabToCard(page: Page, id: string) {
  for (let i = 0; i < 80 && (await focusedId(page)) !== id; i++) await page.keyboard.press("Tab");
  expect(await focusedId(page)).toBe(id);
}

async function openMoveTo(page: Page, id: string) {
  await page.locator(`.px-col .px-card[data-id="${id}"] .px-card__link`).press("m");
  const menu = page.getByRole("menu", { name: "Move to" });
  await expect(menu).toBeVisible();
  await expect(menu.locator('[data-state="allowed"]').first()).toBeFocused();
  return menu;
}

async function ready(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

test("Tab to a card, m opens Move to, arrows and Enter choose, locked rows skip", async ({
  fake,
  page,
}) => {
  const e = setup(fake);
  await ready(page, fake);
  const card = page.locator(`.px-col .px-card[data-id="${e.id}"]`);
  await expect(card.locator(".px-card__link")).toHaveAccessibleDescription(
    "Press M to move, Left or Right arrow for the icons",
  );
  await tabToCard(page, e.id);

  const menu = await openMoveTo(page, e.id);
  const row = (name: string) => menu.getByRole("menuitemradio", { name: new RegExp(`^${name}`) });
  await expect(menu.getByRole("menuitemradio")).toHaveText([
    "SpecifyingAsks for a reason",
    "In Progress",
    "Code ReviewNeeds an assignee. Assign it first, or ask the foreman to start it.",
    "QA",
    "AbandonedAsks for a reason",
  ]);
  await expect(row("In Progress")).toHaveAttribute("aria-checked", "true");
  await expect(row("Code Review")).toHaveAttribute("aria-disabled", "true");

  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(row("Code Review")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(menu).toBeVisible();
  expect(fake.requests).not.toContain(`POST /api/items/${e.id}/commands`);

  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);

  const again = await openMoveTo(page, e.id);
  await page.keyboard.press("ArrowUp");
  await expect(again.getByRole("menuitemradio", { name: /^Abandoned/ })).toBeFocused();
  await page.keyboard.press("ArrowUp");
  await expect(again.getByRole("menuitemradio", { name: /^QA/ })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(again).toHaveCount(0);
  await expect(page.locator(`.px-col[data-status="qa"] .px-card[data-id="${e.id}"]`)).toBeVisible();
  await expect(page.locator(".px-sr-only[role=status]")).toHaveText(`Moved ${e.id} to QA.`);
  expect(fake.requests.filter((r) => r === `POST /api/items/${e.id}/commands`)).toHaveLength(1);
});

test("Escape returns focus to the card", async ({ fake, page }) => {
  const e = setup(fake);
  await ready(page, fake);
  await tabToCard(page, e.id);
  await openMoveTo(page, e.id);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu", { name: "Move to" })).toHaveCount(0);
  await expect(page.locator(`.px-col .px-card[data-id="${e.id}"] .px-card__link`)).toBeFocused({
    timeout: 1000,
  });
});

test("Tab closes the Move to menu", async ({ fake, page }) => {
  const e = setup(fake);
  await ready(page, fake);
  await tabToCard(page, e.id);
  await openMoveTo(page, e.id);
  await page.keyboard.press("Tab");
  await expect(page.getByRole("menu", { name: "Move to" })).toHaveCount(0);
});

test("going offline closes an open Move to menu", async ({ fake, page }) => {
  const e = setup(fake);
  await ready(page, fake);
  await tabToCard(page, e.id);
  await openMoveTo(page, e.id);
  fake.down(true);
  await expect(page.getByRole("menu", { name: "Move to" })).toHaveCount(0);
  expect(fake.requests).not.toContain(`POST /api/items/${e.id}/commands`);
});

test("a short window, moves on the board entry: Move to scrolls its first allowed row into view", async ({
  fake,
  page,
}) => {
  const b = boardOf(24);
  const e = b.entries.find((x) => x.status === "in-progress") as BoardEntry;
  const base = movesFor("in-progress", "assignee-required");
  const no = base.find((m) => typeof m.verdict === "object" && "rejected" in m.verdict)?.verdict;
  const last = base.at(-1)?.to;
  // Only the last row is allowed, so it lies below the menu's height cap.
  e.moves = base.map((m) =>
    m.to === last
      ? { to: m.to, verdict: { allowed: { needs: NO_NEEDS } } }
      : m.to === e.status
        ? m
        : { to: m.to, verdict: no },
  ) as ItemView["moves"];
  fake.setBoard(b);
  await page.setViewportSize({ width: 1280, height: 240 });
  await ready(page, fake);
  const menu = await openMoveTo(page, e.id);
  const box = menu.locator("xpath=..");
  await expect.poll(() => box.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true);
  await expect
    .poll(() =>
      menu.locator('[data-state="allowed"]').evaluate((el) => {
        const r = el.getBoundingClientRect();
        const m = (el.closest(".px-mv-menu") as HTMLElement).getBoundingClientRect();
        return r.top >= m.top && r.bottom <= m.bottom;
      }),
    )
    .toBe(true);
});

async function itemPage(page: Page, fake: Fake, e: BoardEntry) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${e.id}`);
  await expect(page.locator("main h1")).toHaveText(e.title);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

test("item header: Escape in Move to returns focus to the More button", async ({ fake, page }) => {
  const e = setup(fake);
  await itemPage(page, fake, e);
  const button = more(page);
  await button.focus();
  await page.keyboard.press("Enter");
  await expect(entry(page, "Move to…")).toBeFocused();
  await page.keyboard.press("Enter");
  const menu = page.getByRole("menu", { name: "Move to" });
  await expect(menu.locator('[data-state="allowed"]').first()).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  await expect(button).toBeFocused();
});

test("item header move is announced and its own event causes no second read", async ({
  fake,
  page,
}) => {
  const e = setup(fake);
  await page.clock.install();
  await itemPage(page, fake, e);
  const get = `GET /api/items/${e.id}`;
  const n = fake.requests.filter((r) => r === get).length;
  await choose(page, "Move to…");
  await page
    .getByRole("menu", { name: "Move to" })
    .getByRole("menuitemradio", { name: /^QA/ })
    .click();
  await expect(page.locator(".px-item [role=status][aria-live=polite]")).toHaveText(
    `Moved ${e.id} to QA.`,
  );
  await expect(page.locator(".px-ihead__meta")).toContainText("QA");
  await advance(page, fake, 301); // past the 300 ms re-read debounce after the fake's event
  await settled(page, fake);
  await expect(page.locator(".px-ihead__meta")).toContainText("QA");
  expect(fake.requests.filter((r) => r === get).length).toBe(n);
});
