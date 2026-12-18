import type { Locator, Page } from "@playwright/test";
import { AT, PAYLOAD, payload } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

// The fake serves hostile HTML unsanitised on purpose, proving CSP is the second wall behind daemon sanitising.
const BLOCKED = [
  /^Executing inline event handler violates .*The action has been blocked\.$/,
  /^CSP violation: script-src-attr inline$/,
  /^Running the JavaScript URL violates .*The action has been blocked\.$/,
  /^CSP violation: script-src-elem inline$/,
];
const test = shared.extend({
  page: async ({ context }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => !BLOCKED.some((x) => x.test(e))),
      "console errors, page errors or CSP violations",
    ).toEqual([]);
  },
});

const BASE = `/items/${PAYLOAD}`;

async function signIn(page: Page, fake: Fake, path: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

async function inert(page: Page, scope: Locator) {
  const url = page.url();
  await expect(scope.locator("img[src='x']")).toBeAttached();
  await expect(scope.getByRole("link", { name: "open" })).toBeAttached();
  await scope.getByRole("link", { name: "open" }).click();
  await expect.poll(() => page.evaluate(() => "__px" in window)).toBe(false);
  expect(await page.evaluate(() => (window as { __px?: number }).__px)).toBeUndefined();
  expect(page.url()).toBe(url);
}

test("doc body", async ({ fake, page }) => {
  await signIn(page, fake, `${BASE}/docs?doc=design`);
  await inert(page, page.locator(".px-docs__body"));
});

test("review report", async ({ fake, page }) => {
  await signIn(page, fake, `${BASE}/reports?report=${AT.review1}`);
  await inert(page, page.getByRole("region", { name: "Report", exact: true }));
});

test("note bodyHtml", async ({ fake, page }) => {
  await signIn(page, fake, `${BASE}/attachments/${AT.design}`);
  await expect(page.locator(".px-note")).toHaveCount(2);
  // The draft (note 2) is the open card; the sent note 1 sits in the collapsed Sent notes list.
  await inert(page, page.locator(".px-note").nth(0));
});

test("note preview (/api/render)", async ({ fake, page }) => {
  fake.onRender(() => ({ status: 200, body: { html: payload } }));
  await signIn(page, fake, `${BASE}/attachments/${AT.design}`);
  await page.getByRole("button", { name: "Lines 1 to 12", exact: true }).click();
  await page.getByRole("button", { name: /^Add note on / }).click();
  await page.getByRole("textbox", { name: "Note" }).fill("anything");
  await page.getByRole("button", { name: "Preview" }).click();
  await inert(page, page.locator(".px-ed__preview"));
});
