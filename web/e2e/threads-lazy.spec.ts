import type { Locator, Page } from "@playwright/test";
import { itemFor, post, thread, withEvents } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

// An aborted chunk logs one resource error per load attempt.
const ABORTED = "Failed to load resource: net::ERR_FAILED";
const test = shared.extend({
  page: async ({ context }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => e !== ABORTED),
      "console errors, page errors or CSP violations",
    ).toEqual([]);
  },
});

const ID = "it_0000000001";
const BASE = `/items/${ID}/threads`;
const THREADS_CHUNK = /\/assets\/ThreadsTab-[^/]+\.js$/;
const CARD_CHUNK = /\/assets\/AttachmentsCard-[^/]+\.js$/;

function loads(page: Page, re: RegExp): string[] {
  const seen: string[] = [];
  page.on("request", (r) => re.test(new URL(r.url()).pathname) && seen.push(r.url()));
  return seen;
}

async function open(page: Page, fake: Fake, path = `/items/${ID}`) {
  fake.setItem(
    itemFor("in-progress", {
      id: ID,
      title: "Lazy tabs",
      threads: [thread({ posts: [post({ body: "Lazy?", bodyHtml: "<p>Lazy?</p>" })] })],
      history: withEvents(3, ID),
    }),
  );
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

const tabs = (page: Page) => page.getByRole("navigation", { name: "Item" });
const threadsTab = (page: Page) => tabs(page).getByRole("link", { name: /^Threads/ });
const threadList = (page: Page) => page.getByRole("region", { name: "Thread list" });
const skeleton = (page: Page) => page.locator('main .px-panel[aria-busy="true"]');

test("a held Threads chunk shows the skeleton, then the list", async ({ fake, page }) => {
  let release = () => {};
  const gate = new Promise<void>((ok) => (release = ok));
  await page.route(THREADS_CHUNK, async (r) => {
    await gate;
    await r.continue();
  });
  await open(page, fake, BASE);
  await expect(skeleton(page)).toBeVisible();
  await expect(threadList(page)).toHaveCount(0);
  release();
  await expect(threadList(page)).toBeVisible();
  await expect(skeleton(page)).toHaveCount(0);
});

test("an aborted Threads chunk shows Can't load this tab; Retry renders it", async ({
  fake,
  page,
}) => {
  const seen = loads(page, THREADS_CHUNK);
  await page.route(THREADS_CHUNK, (r) => r.abort());
  await open(page, fake, BASE);
  await expect(page.getByRole("heading", { name: "Can't load this tab" })).toBeVisible();
  await expect(threadList(page)).toHaveCount(0);
  const failed = seen.length;
  await page.unroute(THREADS_CHUNK);
  await page.getByRole("button", { name: "Retry" }).click();
  await expect(threadList(page)).toBeVisible();
  await expect(page.getByRole("heading", { name: "Can't load this tab" })).toHaveCount(0);
  expect(seen.length, "Retry fetches the chunk again").toBe(failed + 1);
});

const GESTURES = {
  pointerover: (l: Locator) => l.hover(),
  focus: (l: Locator) => l.focus(),
};

for (const [g, act] of Object.entries(GESTURES)) {
  test(`${g} on the Threads tab starts exactly one chunk fetch`, async ({ fake, page }) => {
    const seen = loads(page, THREADS_CHUNK);
    await open(page, fake);
    await expect(page.locator("main h1")).toHaveText("Lazy tabs");
    expect(seen).toEqual([]);
    await act(threadsTab(page));
    await expect.poll(() => seen.length).toBe(1);
    // Repeat every intent, then open the tab: the memoised chunk is reused.
    await page.mouse.move(0, 0);
    await threadsTab(page).blur();
    await threadsTab(page).hover();
    await threadsTab(page).focus();
    await threadsTab(page).click();
    await expect(threadList(page)).toBeVisible();
    expect(seen).toHaveLength(1);
  });
}

test("an aborted attachments chunk shows the card error; Retry renders the card", async ({
  fake,
  page,
}) => {
  const seen = loads(page, CARD_CHUNK);
  await page.route(CARD_CHUNK, (r) => r.abort());
  await open(page, fake);
  const err = page.getByRole("heading", { name: "Can't load attachments" });
  await expect(err).toBeVisible();
  await expect(page.locator("main h1")).toHaveText("Lazy tabs");
  const failed = seen.length;
  await page.unroute(CARD_CHUNK);
  await page.getByRole("button", { name: "Retry" }).click();
  await expect(page.getByRole("region", { name: "Attachments" })).toBeVisible();
  await expect(err).toHaveCount(0);
  expect(seen.length, "Retry fetches the chunk again").toBe(failed + 1);
});

test("tab row: Docs only for Spec, Reports always; mobile has no History or Assignments tab, History ends Overview", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake);
  await expect(page.locator("main h1")).toHaveText("Lazy tabs");
  const names = isMobile
    ? ["Overview", "Threads", "Reports"]
    : ["Overview", "Threads", "Reports", "History", "Assignments"];
  const row = async (want: string[]) => {
    const links = tabs(page).getByRole("link");
    await expect(links).toHaveCount(want.length);
    for (const [i, n] of want.entries())
      await expect(links.nth(i)).toHaveAccessibleName(new RegExp(`^${n}`));
  };
  await row(names);
  await expect(tabs(page)).not.toContainText(/Docs/);
  if (isMobile) await expect(page.locator(".px-item__main > :last-child h2")).toHaveText("History");
  const doc = {
    gate: "draft",
    current: null,
    submittedAt: null,
    approval: null,
    changesOn: null,
  } as const;
  fake.setItem(
    itemFor("in-progress", {
      id: ID,
      title: "Lazy tabs",
      type: "spec",
      docs: [doc, doc, doc, doc],
    }),
  );
  await page.reload();
  await expect(page.locator("main h1")).toHaveText("Lazy tabs");
  await row(["Overview", "Docs", ...names.slice(1)]);
});
