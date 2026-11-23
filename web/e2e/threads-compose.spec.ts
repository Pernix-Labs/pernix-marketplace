import type { Page } from "@playwright/test";
import { itemFor, post, thread } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

// The aborted compose chunk logs one resource error per load attempt.
const ABORTED = "Failed to load resource: net::ERR_FAILED";
const test = shared.extend<{ aborted: boolean }>({
  aborted: [false, { option: true }],
  page: async ({ context, aborted }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => !(aborted && e === ABORTED)),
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
