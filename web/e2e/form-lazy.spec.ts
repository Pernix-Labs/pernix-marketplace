import type { Locator, Page } from "@playwright/test";
import { itemFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { entry, more } from "./menu";
import { collectErrors, expect, test as shared } from "./test";

// The aborted form chunk logs one resource error per load attempt.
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

const FORM_CHUNK = /\/assets\/FormPage-[^/]+\.js$/;
const ITEM_CHUNK = /\/assets\/ItemPage-[^/]+\.js$/;
const ID = "it_0000000001";
const PAGES = [
  { path: "/items/new", h1: "New item" },
  { path: `/items/${ID}/edit`, h1: `Edit ${ID}` },
];

function formLoads(page: Page): string[] {
  const loads: string[] = [];
  page.on("request", (r) => FORM_CHUNK.test(new URL(r.url()).pathname) && loads.push(r.url()));
  return loads;
}

async function signIn(page: Page, fake: Fake) {
  fake.setItem(itemFor("planned", { id: ID, title: "Lazy form" }));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
}

const title = (page: Page) => page.getByLabel("Title", { exact: true });

for (const p of PAGES) {
  test(`${p.path}: a held form chunk shows the skeleton, then the page`, async ({ fake, page }) => {
    let open = () => {};
    const gate = new Promise<void>((ok) => (open = ok));
    await page.route(FORM_CHUNK, async (r) => {
      await gate;
      await r.continue();
    });
    await signIn(page, fake);
    await page.goto(p.path);
    const skeleton = page.locator('main [aria-busy="true"]');
    await expect(skeleton).toBeVisible();
    const h1 = skeleton.getByRole("heading", { level: 1, name: p.h1 });
    await expect(h1).toBeAttached();
    await expect(h1).toHaveClass(/px-sr-only/);
    await expect(title(page)).toHaveCount(0);
    open();
    await expect(title(page)).toBeVisible();
    await expect(skeleton).toHaveCount(0);
  });

  test(`${p.path}: a failed form chunk shows Can't load this page; Retry renders it`, async ({
    fake,
    page,
  }) => {
    const loads = formLoads(page);
    await page.route(FORM_CHUNK, (r) => r.abort());
    await signIn(page, fake);
    await page.goto(p.path);
    await expect(
      page.getByRole("heading", { level: 1, name: "Can't load this page" }),
    ).toBeAttached();
    const retry = page.getByRole("button", { name: "Retry" });
    await expect(retry).toBeVisible();
    await expect(title(page)).toHaveCount(0);
    const failed = loads.length;
    await page.unroute(FORM_CHUNK);
    await retry.click();
    await expect(title(page)).toBeVisible();
    expect(loads.length, "Retry fetches the chunk again").toBe(failed + 1);
  });
}

type Control = {
  name: string;
  path: string;
  ready: (p: Page) => Promise<void>;
  at: (p: Page) => Locator;
  next?: (p: Page) => Promise<void>;
  opened: (p: Page) => Locator;
};
const CONTROLS: Control[] = [
  {
    name: "New item",
    path: "/board",
    ready: (p) => expect(p.locator(".px-conn--connected")).toBeVisible(),
    at: (p) => p.getByRole("banner").getByRole("button", { name: "New item" }),
    opened: (p) => p.getByRole("dialog", { name: "New item" }),
  },
  {
    name: "item Edit",
    path: `/items/${ID}`,
    ready: (p) => expect(p.locator("main h1")).toHaveText("Lazy form"),
    at: more,
    next: (p) => entry(p, "Edit").click(),
    opened: title,
  },
];
const GESTURES = {
  pointerenter: (l: Locator) => l.hover(),
  focus: (l: Locator) => l.focus(),
};

for (const c of CONTROLS) {
  for (const [g, act] of Object.entries(GESTURES)) {
    test(`${g} on ${c.name} starts one form-chunk fetch, once per session`, async ({
      fake,
      page,
    }) => {
      const loads = formLoads(page);
      await signIn(page, fake);
      await page.goto(c.path);
      await c.ready(page);
      expect(loads).toEqual([]);
      await act(c.at(page));
      await expect.poll(() => loads.length).toBe(1);
      // Repeat every intent, then open it: the memoised chunk is reused.
      await page.mouse.move(0, 0);
      await c.at(page).blur();
      await c.at(page).hover();
      await c.at(page).focus();
      await c.at(page).click();
      await c.next?.(page);
      await expect(c.opened(page)).toBeVisible();
      expect(loads).toHaveLength(1);
    });
  }
}

test("an idle board and item page fetch no form chunk", async ({ fake, page }) => {
  const loads = formLoads(page);
  const item = page.waitForResponse((r) => ITEM_CHUNK.test(new URL(r.url()).pathname));
  await signIn(page, fake);
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await item;
  await page.goto(`/items/${ID}`);
  await expect(page.locator("main h1")).toHaveText("Lazy form");
  expect(loads).toEqual([]);
});
