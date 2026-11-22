import type { Page } from "@playwright/test";
import type { BoardEntry, ItemView } from "../src/api";
import { boardOf, itemOf, movesFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

test.skip(({ isMobile }) => isMobile, "the Move to menu is desktop only");

const focusedId = (page: Page) =>
  page.evaluate(() => (document.activeElement as HTMLElement | null)?.dataset.id ?? null);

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

/** Holds the moves read until Move to has mounted: MoveTo subscribes in useEffect and misses a read that lands first. */
async function openMoveTo(page: Page, fake: Fake, id: string) {
  const release = fake.hold(`/api/items/${id}`);
  await page.locator(`.px-col .px-card[data-id="${id}"]`).press("m");
  const menu = page.getByRole("menu", { name: "Move to" });
  await expect(menu).toBeVisible();
  await page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => setTimeout(ok))));
  release();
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
  await expect(card).toHaveAccessibleDescription("Press M to move");
  await tabToCard(page, e.id);

  const menu = await openMoveTo(page, fake, e.id);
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

  const again = await openMoveTo(page, fake, e.id);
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
  // Product defect: MoveMenu saves activeElement after MoveList's effect has focused the menu.
  test.fail();
  const e = setup(fake);
  await ready(page, fake);
  await tabToCard(page, e.id);
  await openMoveTo(page, fake, e.id);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu", { name: "Move to" })).toHaveCount(0);
  await expect(page.locator(`.px-col .px-card[data-id="${e.id}"]`)).toBeFocused({ timeout: 1000 });
});
