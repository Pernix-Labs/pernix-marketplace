import type { Locator, Page } from "@playwright/test";
import type { BoardEntry } from "../src/api";
import { boardOf, itemOf, movesFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

test.skip(({ isMobile }) => !isMobile, "long-press and sheets are mobile only");

const reads = (fake: Fake, r: string) => fake.requests.filter((x) => x === r).length;
const card = (page: Page, id: string) => page.locator(`.px-col .px-card[data-id="${id}"]`);

function setup(fake: Fake): BoardEntry {
  const b = boardOf(24);
  const e = b.entries.find((x) => x.status === "in-progress") as BoardEntry;
  e.statusSince = Math.max(...b.entries.map((x) => x.statusSince)) + 1;
  fake.setBoard(b);
  fake.setItem(itemOf(e, { moves: movesFor("in-progress", "assignee-required") }));
  return e;
}

async function ready(page: Page, fake: Fake, path: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect.poll(() => fake.streams()).toBe(1);
}

async function expectRows(sheet: Locator) {
  const row = (name: string) => sheet.getByRole("menuitemradio", { name: new RegExp(`^${name}`) });
  await expect(sheet.getByRole("menuitemradio")).toHaveText([
    "SpecifyingAsks for a reason",
    "In Progress",
    "Code ReviewNeeds an assignee. Assign it first, or ask the foreman to start it.",
    "AbandonedAsks for a reason",
  ]);
  await expect(row("Code Review")).toHaveAttribute("data-state", "rejected");
  await expect(row("Code Review").locator(".px-icon")).toBeVisible();
  await expect(row("In Progress")).toHaveAttribute("aria-checked", "true");
}

async function expectStacked(sheet: Locator, primary: string) {
  const buttons = sheet.locator(".px-sheet__foot .px-btn");
  await expect(buttons).toHaveText([primary, "Cancel"]);
  const [a, b] = [await buttons.nth(0).boundingBox(), await buttons.nth(1).boundingBox()];
  if (!a || !b) throw new Error("no box");
  expect(b.y).toBeGreaterThanOrEqual(a.y + a.height);
  expect(b.x).toBe(a.x);
  expect(b.width).toBe(a.width);
}

test("long-press on a card opens the Move to sheet with rejected rows", async ({ fake, page }) => {
  const e = setup(fake);
  await ready(page, fake, "/board");
  const box = await card(page, e.id).boundingBox();
  if (!box) throw new Error("no box");
  // MoveTo subscribes in useEffect and misses a moves read that lands first: hold it until mount.
  const release = fake.hold(`/api/items/${e.id}`);
  await page.mouse.move(box.x + 20, box.y + 20);
  await page.mouse.down();
  const sheet = page.getByRole("dialog", { name: "Move to…" });
  await expect(sheet).toBeVisible();
  await page.mouse.up();
  await page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => setTimeout(ok))));
  release();
  await expect(sheet.locator(".mv-sub")).toHaveText(new RegExp(`^${e.id} · .+ · In Progress$`));
  await expectRows(sheet);
  await expect(page).toHaveURL(/\/board$/);

  await sheet.getByRole("menuitemradio", { name: /^Abandoned/ }).click();
  const dialog = page.getByRole("dialog", { name: `Abandon ${e.id}?` });
  await expect(dialog).toHaveClass(/px-sheet/);
  await expect(sheet).toHaveCount(0);
  await expectStacked(dialog, "Abandon item");
});

test("item page More opens the Move to sheet with no extra item read", async ({ fake, page }) => {
  const e = setup(fake);
  await ready(page, fake, `/items/${e.id}`);
  await expect(page.locator("main h1")).toHaveText(e.title);
  const n = reads(fake, `GET /api/items/${e.id}`);
  await page.getByRole("button", { name: "More" }).click();
  const sheet = page.getByRole("dialog", { name: "Move to…" });
  await expectRows(sheet);
  await sheet.getByRole("menuitemradio", { name: /^Specifying/ }).click();
  const dialog = page.getByRole("dialog", { name: `Move ${e.id} back to Specifying?` });
  await expect(dialog).toHaveClass(/px-sheet/);
  await expectStacked(dialog, "Move to Specifying");
  expect(reads(fake, `GET /api/items/${e.id}`)).toBe(n);
});
