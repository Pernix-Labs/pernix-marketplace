import type { Page } from "@playwright/test";
import type { BoardEntry, Status } from "../src/api";
import { advance, settled } from "./clock";
import { boardOf, event, itemOf, movesFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const LABEL: Partial<Record<Status, string>> = {
  draft: "Draft",
  planned: "Planned",
  specifying: "Specifying",
  "in-progress": "In Progress",
};
const isMobile = (page: Page) => (page.viewportSize()?.width ?? 0) < 640;
const reads = (fake: Fake, r: string) => fake.requests.filter((x) => x === r).length;
const col = (page: Page, s: Status) => page.locator(`.px-col[data-status="${s}"]`);
const card = (page: Page, id: string) => page.locator(`.px-card[data-id="${id}"]`);

async function ready(page: Page, fake: Fake, path = "/board") {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  if (path === "/board") await expect(page.locator(".px-conn--connected")).toBeVisible();
  else await expect.poll(() => fake.streams()).toBe(1); // mobile item header has no badge
}

/** Desktop shows every column; mobile picks one through the status sheet. */
async function showStatus(page: Page, s: Status) {
  if (!isMobile(page)) return;
  await page.locator(".px-switch__current").click();
  const sheet = page.getByRole("dialog", { name: "Status" });
  await sheet
    .locator(".px-switch__row")
    .filter({ has: page.locator(".px-switch__name", { hasText: new RegExp(`^${LABEL[s]}$`) }) })
    .click();
  await expect(sheet).toHaveCount(0);
  await expect(page.locator(".px-switch__current")).toBeFocused(); // the sheet hands focus back
}

function setup(fake: Fake) {
  const b = boardOf(24);
  fake.setBoard(b);
  const of = (s: Status) => b.entries.find((e) => e.status === s) as BoardEntry;
  const latest = Math.max(...b.entries.map((e) => e.statusSince));
  const change = (id: string, p: Partial<BoardEntry>) =>
    fake.setBoard({ ...b, entries: b.entries.map((e) => (e.id === id ? { ...e, ...p } : e)) });
  return { b, of, latest, change };
}

async function openMoveTo(page: Page, id: string) {
  await card(page, id).locator(".px-card__link").press("m");
  const menu = page.getByRole("menu", { name: "Move to" });
  await expect(menu).toBeVisible();
  return menu;
}

test("event + new board moves the card to its new column", async ({ fake, page }) => {
  const { of, latest, change } = setup(fake);
  const e = of("planned");
  await ready(page, fake);
  await showStatus(page, "planned");
  await expect(col(page, "planned").locator(card(page, e.id))).toBeVisible();
  change(e.id, { status: "specifying", statusSince: latest + 1 });
  fake.emit(event(e.id));
  await expect(col(page, "planned").locator(card(page, e.id))).toHaveCount(0);
  await showStatus(page, "specifying");
  await expect(col(page, "specifying").locator(card(page, e.id))).toBeVisible();
});

test("field change keeps the card's slot", async ({ fake, page }) => {
  const { b, latest, change } = setup(fake);
  await ready(page, fake);
  await showStatus(page, "draft");
  const ids = () =>
    col(page, "draft")
      .locator(".px-card")
      .evaluateAll((cs) => cs.map((c) => c.dataset.id));
  const before = await ids();
  expect(before.length).toBeGreaterThan(1);
  const first = before[0] as string;
  expect(b.entries.find((e) => e.id === first)?.statusSince).toBeLessThan(latest);
  change(first, { title: "Renamed live", statusSince: latest + 1 }); // a full sort would put it last
  fake.emit(event(first));
  await expect(card(page, first).locator(".px-card__title")).toHaveText("Renamed live");
  expect(await ids()).toEqual(before);
});

test("item page re-reads only on its own item's events", async ({ fake, page }) => {
  const { of } = setup(fake);
  const e = of("in-progress");
  const other = of("planned");
  fake.setItem(itemOf(e));
  await page.clock.install();
  await ready(page, fake, `/items/${e.id}`);
  await expect(page.locator("main h1")).toHaveText(e.title);
  const get = `GET /api/items/${e.id}`;
  const n = reads(fake, get);
  const boardN = reads(fake, "GET /api/board");
  fake.emit(event(other.id));
  await expect.poll(() => reads(fake, "GET /api/board")).toBe(boardN + 1);
  await advance(page, fake, 301); // past the item page's 300 ms debounce
  await settled(page, fake);
  expect(reads(fake, get)).toBe(n);

  fake.setItem({ ...itemOf(e), title: "Live title" });
  fake.emit(event(e.id));
  await expect(page.locator("main h1")).toHaveText("Live title");
  expect(reads(fake, get)).toBe(n + 1);
});

test("resync re-reads the board and the open item", async ({ fake, page }) => {
  const { of, change } = setup(fake);
  const e = of("in-progress");
  fake.setItem(itemOf(e));
  await ready(page, fake);
  const boardN = reads(fake, "GET /api/board");
  change(of("planned").id, { title: "After resync" });
  fake.resync();
  await expect.poll(() => reads(fake, "GET /api/board")).toBeGreaterThan(boardN);
  await showStatus(page, "planned");
  await expect(card(page, of("planned").id).locator(".px-card__title")).toHaveText("After resync");

  await showStatus(page, "in-progress");
  await card(page, e.id).click();
  const head = page.getByRole("dialog").locator("h1");
  await expect(head).toHaveText(e.title);
  const get = `GET /api/items/${e.id}`;
  const n = reads(fake, get);
  fake.setItem({ ...itemOf(e), title: "Item after resync" });
  fake.resync();
  await expect(head).toHaveText("Item after resync");
  expect(reads(fake, get)).toBeGreaterThan(n);
});

test("event during an open Move to re-reads the moves", async ({ fake, page }) => {
  const { of } = setup(fake);
  const e = of("in-progress");
  fake.setItem(itemOf(e));
  await ready(page, fake);
  await showStatus(page, "in-progress");
  const menu = await openMoveTo(page, e.id);
  const next = menu.getByRole("menuitemradio", { name: /^Code Review/ });
  await expect(next).toHaveAttribute("data-state", "allowed");
  const get = `GET /api/items/${e.id}`;
  const n = reads(fake, get);
  fake.setItem(itemOf(e, { moves: movesFor("in-progress", "assignee-required") }));
  fake.emit(event(e.id));
  await expect(next).toHaveAttribute("data-state", "rejected");
  expect(reads(fake, get)).toBe(n + 1);
  await expect(menu).toBeVisible();
});

test("project change re-reads the open board without an item event", async ({ fake, page }) => {
  const { of, change } = setup(fake);
  const e = of("planned");
  await ready(page, fake);
  await showStatus(page, "planned");
  const name = card(page, e.id).locator(".px-agent__name");
  await expect(name).toHaveText("Opus");
  const boardN = reads(fake, "GET /api/board");
  change(e.id, {
    startAgent: { state: "planned", agent: "claude", model: "claude-sonnet-5-5", effort: "medium" },
  });
  fake.emitProject(e.project);
  await expect(name).toHaveText("Sonnet 5.5");
  expect(reads(fake, "GET /api/board")).toBe(boardN + 1);
});
