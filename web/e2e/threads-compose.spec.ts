import type { Locator, Page } from "@playwright/test";
import { itemFor, post, thread } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

// The aborted or missing (404) compose chunk logs one resource error per load attempt.
const ABORTED = "Failed to load resource: net::ERR_FAILED";
const GONE = "Failed to load resource: the server responded with a status of 404 (Not Found)";
const test = shared.extend<{ aborted: boolean }>({
  aborted: [false, { option: true }],
  page: async ({ context, aborted }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => !(aborted && (e === ABORTED || e === GONE))),
      "console errors, page errors or CSP violations",
    ).toEqual([]);
  },
});

const ID = "it_0000000001";
const TH = "th_000000000a";
const BASE = `/items/${ID}/threads`;
const COMPOSER = /\/assets\/Composer-[^/]+\.js$/;
const CHUNKS = /\/assets\/(Composer|MarkdownEditor|upload)-[^/]+\.js$/;

function loads(page: Page, re: RegExp): string[] {
  const seen: string[] = [];
  page.on("request", (r) => re.test(new URL(r.url()).pathname) && seen.push(r.url()));
  return seen;
}

async function open(page: Page, fake: Fake, path = `${BASE}?thread=${TH}`) {
  fake.setItem(
    itemFor("in-progress", {
      id: ID,
      threads: [
        thread({
          id: TH,
          posts: [
            post({ body: "Lazy editor?", bodyHtml: "<p>Lazy editor?</p>", needsReply: true }),
          ],
        }),
      ],
    }),
  );
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

const reply = (page: Page) => page.getByLabel("Reply", { exact: true });
const editor = (page: Page) => page.locator(".px-ed");

test("reading a thread fetches no compose or editor chunk", async ({ fake, page }) => {
  const seen = loads(page, CHUNKS);
  await open(page, fake);
  await expect(page.getByRole("region", { name: "Lazy editor?" }).getByRole("article")).toHaveCount(
    1,
  );
  await expect.poll(() => fake.streams()).toBe(1);
  await page.waitForLoadState("load");
  expect(seen).toEqual([]);
  await expect(editor(page)).toHaveCount(0);
});

test("first focus fetches the compose chunk once", async ({ fake, page }) => {
  const seen = loads(page, COMPOSER);
  await open(page, fake);
  await expect(reply(page)).toBeVisible();
  await reply(page).focus();
  await expect(editor(page)).toBeVisible();
  await reply(page).blur();
  await reply(page).focus();
  await reply(page).click();
  expect(seen).toHaveLength(1);
});

test("text typed before the editor lands is kept with the caret", async ({ fake, page }) => {
  let release = () => {};
  const gate = new Promise<void>((ok) => (release = ok));
  await page.route(COMPOSER, async (r) => {
    await gate;
    await r.continue();
  });
  await open(page, fake);
  await reply(page).click();
  await reply(page).pressSequentially("abc");
  await reply(page).press("ArrowLeft");
  await expect(editor(page)).toHaveCount(0);
  release();
  await expect(editor(page)).toBeVisible();
  await expect(reply(page)).toHaveValue("abc");
  await expect(reply(page)).toBeFocused();
  expect(await reply(page).evaluate((el: HTMLTextAreaElement) => el.selectionStart)).toBe(2);
  await page.keyboard.type("X");
  await expect(reply(page)).toHaveValue("abXc");
});

test("New thread loads the compose chunk without a focus", async ({ fake, page }) => {
  const seen = loads(page, COMPOSER);
  await open(page, fake, `${BASE}?thread=new`);
  await expect(page.getByRole("region", { name: "New thread" })).toBeVisible();
  await expect(editor(page)).toBeVisible();
  expect(seen).toHaveLength(1);
});

test.describe("aborted compose chunk", () => {
  test.use({ aborted: true });
  test("an aborted compose chunk shows Can't load the editor; Retry renders it, draft kept", async ({
    fake,
    page,
  }) => {
    const seen = loads(page, COMPOSER);
    await page.route(COMPOSER, (r) => r.abort());
    await open(page, fake);
    await reply(page).click();
    await reply(page).pressSequentially("keep me");
    const alert = page.getByRole("alert").filter({ hasText: "Can't load the editor" });
    await expect(alert).toBeVisible();
    await expect(reply(page)).toHaveValue("keep me");
    const failed = seen.length;
    await page.unroute(COMPOSER);
    await alert.getByRole("button", { name: "Retry" }).click();
    await expect(editor(page)).toBeVisible();
    await expect(reply(page)).toHaveValue("keep me");
    await expect(alert).toHaveCount(0);
    expect(seen.length, "Retry fetches the chunk again").toBe(failed + 1);
  });
});

// A tab opened before the daemon was updated asks for a compose chunk the new build no longer has: 404 every time.
test.describe("compose chunk gone after an update", () => {
  test.use({ aborted: true });
  const gone = (page: Page) => page.route(COMPOSER, (r) => r.fulfill({ status: 404 }));
  const mark = (page: Page) => page.evaluate(() => Object.assign(window, { pxMark: 1 }));
  const marked = (page: Page) => page.evaluate(() => "pxMark" in window);

  test("empty reply: Retry fails again, so the page reloads and the editor loads", async ({
    fake,
    page,
  }) => {
    await gone(page);
    await open(page, fake);
    await mark(page);
    await reply(page).click();
    const alert = page.getByRole("alert").filter({ hasText: "Can't load the editor" });
    await Promise.all([
      page.waitForEvent("framenavigated"),
      alert.getByRole("button", { name: "Retry" }).click(),
    ]);
    expect(await marked(page)).toBe(false);
    // The reloaded page is the new build: its chunk exists.
    await page.unroute(COMPOSER);
    await reply(page).click();
    await expect(editor(page)).toBeVisible();
  });

  test("reply with text: Retry fails again and says to copy it and reload; no reload", async ({
    fake,
    page,
  }) => {
    await gone(page);
    await open(page, fake);
    await mark(page);
    await reply(page).click();
    await reply(page).pressSequentially("keep me");
    const alert = page.getByRole("alert").filter({ hasText: "Can't load the editor" });
    await alert.getByRole("button", { name: "Retry" }).click();
    const stale = page
      .getByRole("alert")
      .filter({ hasText: "Pernix was updated. Copy your reply, then reload the page." });
    await expect(stale.getByRole("button", { name: "Reload" })).toBeVisible();
    await expect(alert).toHaveCount(0);
    await expect(reply(page)).toHaveValue("keep me");
    expect(await marked(page)).toBe(true);
  });
});

// R5.3: the keyboard takes half of the phone; the top lets go, so field and button stay free.
test.describe("typing on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
  for (const [place, path] of [
    ["page", `${BASE}?thread=${TH}`],
    ["dialog", `/board?item=${ID}&tab=threads&thread=${TH}`],
  ])
    test(`${place}: field and Reply are free, one tap sends, then the top is back`, async ({
      fake,
      page,
    }) => {
      await open(page, fake, path);
      const top = page.locator(".px-item__top");
      const position = () => top.evaluate((el) => getComputedStyle(el).position);
      await expect(reply(page)).toBeVisible();
      expect(await position()).toBe("sticky");
      await reply(page).tap();
      await expect(editor(page)).toBeVisible();
      await page.setViewportSize({ width: 390, height: 450 });
      await reply(page).pressSequentially("one\ntwo\nthree");
      expect(await position()).toBe("static");
      const free = (l: Locator) =>
        l.evaluate((el) => {
          const r = el.getBoundingClientRect();
          const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
          return r.top >= 0 && r.bottom < innerHeight + 1 && el.contains(hit);
        });
      await reply(page).scrollIntoViewIfNeeded();
      await expect.poll(() => free(reply(page))).toBe(true);
      const send = page.getByRole("button", { name: "Reply", exact: true });
      await send.scrollIntoViewIfNeeded();
      await expect.poll(() => free(send)).toBe(true);
      // By coordinates: one press where the button stands, without a retry.
      const b = await send.boundingBox();
      if (!b) throw new Error("no Reply button");
      await page.touchscreen.tap(b.x + b.width / 2, b.y + b.height / 2);
      await expect.poll(() => fake.commands().length).toBe(1);
      await page.locator(".px-thread").getByRole("article").first().tap();
      await expect.poll(position).toBe("sticky");
      expect(fake.commands()).toHaveLength(1);
    });
});
