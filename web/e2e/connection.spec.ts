import type { Page } from "@playwright/test";
import { advance } from "./clock";
import { board, entry, event } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const connected = ".px-conn--connected";

async function ready(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(connected)).toBeVisible();
}
const count = (fake: Fake, r: string) => fake.requests.filter((x) => x === r).length;
const toast = (page: Page) => page.locator(".px-toasts").getByText(/Reconnecting to pernixd…$/);

/** Emits one event and waits for its debounced board read, so the page holds a cursor. */
async function cursor(fake: Fake) {
  const reads = count(fake, "GET /api/board");
  fake.emit(event("item-1"));
  await expect.poll(() => count(fake, "GET /api/board")).toBe(reads + 1);
}

test("dropped stream: Reconnecting toast, then Connected", async ({ fake, page }) => {
  await ready(page, fake);
  const back = page.getByRole("status").getByText("Connected to pernixd", { exact: true });
  await expect(back).toHaveCount(0); // never on first ready
  fake.dropStreams();
  await expect(toast(page)).toBeVisible();
  await expect(page.locator(".px-conn--reconnecting")).toBeVisible();
  await expect(page.locator(connected)).toBeVisible();
  await expect(toast(page)).toHaveCount(0);
  await expect(back).toHaveCount(1); // R7.7: announced through the polite region
  await expect(back).toHaveClass("px-sr-only");
  expect(fake.streams()).toBe(1);
});

test("down: Offline banner with data time, recovers on the next 5 s retry", async ({
  fake,
  page,
}) => {
  await page.clock.install();
  await ready(page, fake);
  fake.down(true);
  await expect(toast(page)).toBeVisible();
  await page.clock.runFor(10_000);
  const banner = page.getByRole("alert");
  await expect(banner).toContainText("Can't reach pernixd");
  await expect(banner).toContainText(/Showing data from \d\d:\d\d\. Changes are off/);
  await expect(page.locator(".px-conn--offline")).toBeVisible();
  for (let i = 0; i < 2; i++) {
    const n = fake.requests.length;
    await advance(page, fake, 5_000);
    await expect.poll(() => fake.requests.length).toBeGreaterThan(n);
    expect(fake.streams()).toBe(0);
    await expect(banner).toBeVisible();
  }
  fake.down(false);
  // The last refused attempt may still be settling; recovery must come from a 5 s retry, never a reload.
  await page.evaluate(() => {
    (window as unknown as { px: number }).px = 1;
  });
  for (let i = 0; i < 2 && !(await page.locator(connected).isVisible()); i++) {
    await advance(page, fake, 5_000);
    await page
      .locator(connected)
      .waitFor({ timeout: 1_000 })
      .catch(() => {});
  }
  await expect(page.locator(connected)).toBeVisible({ timeout: 1_000 });
  await expect(banner).toHaveCount(0);
  expect(await page.evaluate(() => (window as unknown as { px?: number }).px)).toBe(1);
});

test("watchdog: 36 s of silence reconnects without a keepalive", async ({ fake, page }) => {
  await page.clock.install();
  await ready(page, fake);
  await page.evaluate(() => {
    // Seeded and deduped: board renders after ready mutate the DOM without changing the badge.
    const seen: string[] = [document.querySelector(".px-conn")?.className ?? ""];
    (window as unknown as { seen: string[] }).seen = seen;
    new MutationObserver(() => {
      const t = document.querySelector(".px-conn")?.className ?? "";
      if (seen.at(-1) !== t) seen.push(t);
    }).observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
      attributes: true,
    });
  });
  const opened = count(fake, "GET /api/events");
  await page.clock.runFor(36_000);
  await expect(page.locator(connected)).toBeVisible();
  expect(count(fake, "GET /api/events")).toBe(opened + 1);
  expect(fake.streams()).toBe(1);
  const seen = await page.evaluate(() => (window as unknown as { seen: string[] }).seen);
  expect(seen).toEqual([
    "px-conn px-conn--connected",
    "px-conn px-conn--reconnecting",
    "px-conn px-conn--connected",
  ]);
});

test("replay: reconnect carries since and delivers the missed event, no resync read", async ({
  fake,
  page,
}) => {
  await page.clock.install();
  await ready(page, fake);
  await cursor(fake);
  const since = /^GET \/api\/events\?since=/;
  expect(fake.requests.filter((r) => since.test(r))).toEqual([]);
  // Freeze page time so the event's 500 ms board debounce is observable.
  const now = await page.evaluate(() => Date.now());
  await page.clock.pauseAt(now + 100);
  fake.dropStreams();
  await expect(toast(page)).toBeVisible();
  fake.setBoard({ ...board, entries: [entry(1), entry(2)] });
  fake.emit(event("item-2"));
  const reads = count(fake, "GET /api/board");
  await page.clock.runFor(1_000);
  await expect(page.locator(connected)).toBeVisible();
  const reopen = fake.requests.filter((r) => since.test(r));
  expect(reopen).toHaveLength(1);
  expect(reopen[0]).toMatch(/since=[0-9a-f]+-1$/);
  expect(count(fake, "GET /api/board")).toBe(reads);
  await page.clock.runFor(500);
  await expect.poll(() => count(fake, "GET /api/board")).toBe(reads + 1);
  const link = page.getByRole("navigation", { name: "Main" }).getByRole("link", {
    name: /^Needs you/,
  });
  await expect(link).toHaveAccessibleName("Needs you");
});

test("newBoot: old cursor resyncs and the board is re-read", async ({ fake, page }) => {
  await ready(page, fake);
  await cursor(fake);
  const reads = count(fake, "GET /api/board");
  fake.newBoot();
  await expect.poll(() => count(fake, "GET /api/board")).toBe(reads + 1);
  expect(
    fake.requests.filter((r) => /^GET \/api\/events\?since=[0-9a-f]+-1$/.test(r)),
  ).toHaveLength(1);
  await expect(page.locator(connected)).toBeVisible();
  expect(fake.streams()).toBe(1);
});

test("New item is disabled while not ready", async ({ fake, page }) => {
  await ready(page, fake);
  const button = page.getByRole("button", { name: "New item" });
  await expect(button).toBeEnabled();
  fake.down(true);
  await expect(page.locator(".px-conn--reconnecting")).toBeVisible();
  await expect(button).toBeDisabled();
  fake.down(false);
  await expect(page.locator(connected)).toBeVisible();
  await expect(button).toBeEnabled();
});

test("cold start while down: no-data error page, then Retry now recovers", async ({
  fake,
  page,
}) => {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  fake.down(true);
  await page.goto("/board");
  await expect(page.getByRole("heading", { name: "Can't reach pernixd" })).toBeVisible();
  await expect(page.getByText(/Retrying in \d+ s/)).toBeVisible();
  await expect(page.locator(".px-conn--offline")).toBeVisible();
  fake.down(false);
  await page.getByRole("button", { name: "Retry now" }).click();
  await expect(page.locator(connected)).toBeVisible();
  await expect(page.locator("main h1")).toHaveText("Board");
});
