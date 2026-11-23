import type { Page } from "@playwright/test";
import { item, movesFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

// The aborted Move to chunk logs one resource error per load attempt (hover prefetch, click, preload).
const ABORTED = "Failed to load resource: net::ERR_FAILED";
const test = shared.extend({
  page: async ({ context }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => e !== ABORTED),
      "console errors",
    ).toEqual([]);
  },
});

const MOVE_CHUNK = /\/assets\/MoveTo-[^/]+\.js$/;

async function ready(page: Page, fake: Fake) {
  fake.setItem({ ...item("it_0000000001"), title: "Lazy item", moves: movesFor("in-progress") });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/items/it_0000000001");
  await expect(page.locator("main h1")).toHaveText("Lazy item");
}
const control = (page: Page, isMobile: boolean) =>
  page.getByRole("button", { name: isMobile ? "More" : "Move to…" });
const menu = (page: Page) => page.getByRole("menu", { name: "Move to" });

test("item page does not load Move to until a gesture; focus prefetches it", async ({
  fake,
  page,
  isMobile,
}) => {
  const loads: string[] = [];
  page.on("request", (r) => MOVE_CHUNK.test(new URL(r.url()).pathname) && loads.push(r.url()));
  await ready(page, fake);
  expect(loads).toEqual([]);
  await control(page, isMobile).focus();
  await expect.poll(() => loads.length).toBeGreaterThan(0);
  await page.keyboard.press("Enter");
  await expect(menu(page)).toBeVisible();
});

test("a held Move to chunk shows the loading state, then the menu", async ({
  fake,
  page,
  isMobile,
}) => {
  let open = () => {};
  const gate = new Promise<void>((ok) => (open = ok));
  await page.route(MOVE_CHUNK, async (r) => {
    await gate;
    await r.continue();
  });
  await ready(page, fake);
  await control(page, isMobile).click();
  await expect(page.getByRole("status").filter({ hasText: "Loading Move to…" })).toBeVisible();
  open();
  await expect(menu(page)).toBeVisible();
  await expect(page.getByText("Loading Move to…")).toHaveCount(0);
});

test("a failed Move to chunk shows Can't load Move to; Retry opens the menu", async ({
  fake,
  page,
  isMobile,
}) => {
  await page.route(MOVE_CHUNK, (r) => r.abort());
  await ready(page, fake);
  await control(page, isMobile).click();
  const alert = page.getByRole("alert").filter({ hasText: "Can't load Move to" });
  await expect(alert).toBeVisible();
  await expect(menu(page)).toHaveCount(0);
  await page.unroute(MOVE_CHUNK);
  await alert.getByRole("button", { name: "Retry" }).press(" ");
  await expect(menu(page)).toBeVisible();
  await expect(alert).toHaveCount(0);
});
