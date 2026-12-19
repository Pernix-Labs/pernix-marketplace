import type { Page } from "@playwright/test";
import type { BoardEntry, Status } from "../src/api";
import { boardOf, itemOf } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const isMobile = (page: Page) => (page.viewportSize()?.width ?? 0) < 640;
const reads = (fake: Fake, r: string) => fake.requests.filter((x) => x === r).length;
const col = (page: Page, s: Status) => page.locator(`.px-col[data-status="${s}"]`);
const card = (page: Page, id: string) => page.locator(`.px-card[data-id="${id}"]`);
const DV1 =
  "This browser session has ended. Your items are safe. Run pernix open in a terminal to continue.";

function setup(fake: Fake): BoardEntry {
  const b = boardOf(24);
  const e = b.entries.find((x) => x.status === "in-progress") as BoardEntry;
  // Latest change, so mobile opens on its column.
  e.statusSince = Math.max(...b.entries.map((x) => x.statusSince)) + 1;
  fake.setBoard(b);
  fake.setItem(itemOf(e));
  return e;
}

async function ready(page: Page, fake: Fake, path = "/board") {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  if (path === "/board") await expect(page.locator(".px-conn--connected")).toBeVisible();
  else await expect.poll(() => fake.streams()).toBe(1); // mobile item header has no badge
}

/** Neither `m` nor a desktop drag starts a move, and no moves read is sent. */
async function expectNoMove(page: Page, fake: Fake, id: string) {
  const n = reads(fake, `GET /api/items/${id}`);
  await card(page, id).locator(".px-card__link").press("m");
  if (!isMobile(page)) {
    const box = await card(page, id).boundingBox();
    if (!box) throw new Error("card has no box");
    await page.mouse.move(box.x + 20, box.y + 20);
    await page.mouse.down();
    await page.mouse.move(box.x + 80, box.y + 60, { steps: 5 });
    await expect(page.locator(".px-card--ghost")).toHaveCount(0);
    await expect(page.locator("html")).not.toHaveClass(/px-drag/);
    // Release off the card: a release on a link that cannot drag would open the item.
    await page.mouse.move(box.x + 20, box.y - 8, { steps: 2 });
    await page.mouse.up();
    await expect(page).toHaveURL(/\/board$/);
  }
  await expect(page.getByRole("menu", { name: "Move to" })).toHaveCount(0);
  expect(reads(fake, `GET /api/items/${id}`)).toBe(n);
}

const offline = async (page: Page, fake: Fake) => {
  fake.down(true);
  await expect(page.locator(".px-conn--reconnecting, .px-toasts").first()).toBeVisible();
  await page.clock.runFor(10_000);
  await expect(page.getByRole("alert")).toContainText("Can't reach pernixd");
};

async function openMoveTo(page: Page, id: string) {
  await card(page, id).locator(".px-card__link").press("m");
  const menu = page.getByRole("menu", { name: "Move to" });
  await expect(menu).toBeVisible();
  return menu;
}

test("offline with data: board dims, drag and Move to are off", async ({ fake, page }) => {
  const e = setup(fake);
  await page.clock.install();
  await ready(page, fake);
  await expect(card(page, e.id)).toBeVisible();
  await expect(page.locator(".px-board--dim")).toHaveCount(0);
  await offline(page, fake);
  await expect(page.getByRole("alert")).toContainText("Changes are off until it reconnects.");
  await expect(page.locator(".px-board--dim")).toBeVisible();
  await expect(card(page, e.id)).toBeVisible();
  await expect(card(page, e.id)).toHaveCSS("opacity", "1");
  await expectNoMove(page, fake, e.id);
});

test("offline with data: item page hides Move to", async ({ fake, page }) => {
  const e = setup(fake);
  await page.clock.install();
  await ready(page, fake, `/items/${e.id}`);
  const move = page.getByRole("button", { name: "Move to…" });
  await expect(move).toBeVisible();
  await offline(page, fake);
  await expect(page.locator("main h1")).toHaveText(e.title);
  await expect(move).toHaveCount(0);
  await expect(page.getByRole("button", { name: "More" })).toHaveCount(0);
});

test("session ended: board stays read-only", async ({ fake, page }) => {
  const e = setup(fake);
  await ready(page, fake);
  await expect(card(page, e.id)).toBeVisible();
  fake.endSessions();
  const dialog = page.getByRole("dialog", { name: "Your session ended" });
  await expect(dialog).toContainText(DV1);
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(card(page, e.id)).toBeVisible();
  await expectNoMove(page, fake, e.id);
});

test("session ended: item page stays read-only", async ({ fake, page }) => {
  const e = setup(fake);
  await ready(page, fake, `/items/${e.id}`);
  const move = page.getByRole("button", { name: "Move to…" });
  await expect(move).toBeVisible();
  fake.endSessions();
  const dialog = page.getByRole("dialog", { name: "Your session ended" });
  await expect(dialog).toContainText(DV1);
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(page.locator("main h1")).toHaveText(e.title);
  await expect(move).toHaveCount(0);
  await expect(page.getByRole("button", { name: "More" })).toHaveCount(0);
});

test("reconnecting rolls back a failing in-flight move", async ({ fake, page }) => {
  const e = setup(fake);
  await ready(page, fake);
  const from = col(page, "in-progress");
  await expect(from.locator(card(page, e.id))).toBeVisible();
  const menu = await openMoveTo(page, e.id);
  const next = menu.getByRole("menuitemradio", { name: /^Code Review/ });
  await expect(next).toHaveAttribute("data-state", "allowed");
  const release = fake.hold(`/api/items/${e.id}/commands`);
  fake.onCommand(() => "destroy");
  await next.click();
  await expect.poll(() => reads(fake, `POST /api/items/${e.id}/commands`)).toBe(1);
  await expect(from.locator(card(page, e.id))).toHaveCount(0);
  if (!isMobile(page))
    await expect(col(page, "code-review").locator(card(page, e.id))).toBeVisible();

  fake.down(true);
  await expect(page.locator(".px-conn--reconnecting")).toBeVisible();
  release();
  await expect(
    page.locator(".px-toasts").getByText(`Couldn't move ${e.id}. Nothing changed.`),
  ).toBeVisible();
  await expect(from.locator(card(page, e.id))).toBeVisible();
  await expect(page.locator(`.px-col[data-status="code-review"] [data-id="${e.id}"]`)).toHaveCount(
    0,
  );

  fake.down(false);
  await expect(page.locator(".px-conn--connected")).toBeVisible({ timeout: 15_000 });
  await expect(from.locator(card(page, e.id))).toBeVisible();
});
