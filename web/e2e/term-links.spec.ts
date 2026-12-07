import type { Page } from "@playwright/test";
import { ASSIGN, HANDLE, handlePost, thread } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

const FOCUS_503 =
  "Failed to load resource: the server responded with a status of 503 (Service Unavailable)";
const test = shared.extend({
  page: async ({ context }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => e !== FOCUS_503),
      "console errors, page errors or CSP violations",
    ).toEqual([]);
  },
});

const NAME = `Focus terminal ${HANDLE}`;
const TH = "th_00e0ad0010";
const v = { ...ASSIGN.working, threads: [thread({ id: TH, posts: [handlePost] })] };

async function signIn(page: Page, fake: Fake, path: string) {
  fake.setItem(v);
  await page.clock.install();
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect.poll(() => fake.streams()).toBe(1);
}

const clip = (page: Page) => page.evaluate(() => navigator.clipboard.readText());
const tip = (page: Page) => page.locator(".px-tip");
const focuses = (fake: Fake) =>
  fake.mutations().filter((m) => m.method === "POST" && m.path === "/api/terminal/focus");

test("assignment handle: focus ok shows nothing; focus fails copies with Copied", async ({
  fake,
  page,
  isMobile,
}) => {
  await signIn(page, fake, isMobile ? `/items/${v.id}` : `/items/${v.id}/assignments`);
  await page.evaluate(() => navigator.clipboard.writeText(""));
  const link = page.getByRole("button", { name: NAME, exact: true });
  await expect(link).toHaveText(HANDLE);

  await link.click();
  await expect.poll(() => focuses(fake).length).toBe(1);
  expect(focuses(fake)[0].body).toEqual({ handle: HANDLE });
  await expect(tip(page)).toBeHidden();
  expect(await clip(page)).toBe("");

  fake.focusTerminal(false);
  await link.click();
  await expect.poll(() => clip(page)).toBe(HANDLE);
  await expect(tip(page)).toHaveText("Copied");
  await expect(link).toBeFocused();
  await expect(page.getByText(/orca|socket|fallback|unavailable/i)).toHaveCount(0);
  await page.clock.runFor(1500);
  await expect(tip(page)).toBeHidden();
});

test("inline-code handle in a post is the same control; prose and fenced code stay text", async ({
  fake,
  page,
}) => {
  await signIn(page, fake, `/items/${v.id}/threads?thread=${TH}`);
  const body = page.locator(".px-post .px-md");
  await expect(body).toContainText("prose");
  const link = body.getByRole("button", { name: NAME, exact: true });
  await expect(link).toHaveCount(1);
  await expect(link).toHaveText(HANDLE);
  await expect(body.locator("pre button")).toHaveCount(0);

  fake.focusTerminal(false);
  await page.evaluate(() => navigator.clipboard.writeText(""));
  await link.press("Enter");
  await expect.poll(() => clip(page)).toBe(HANDLE);
  await expect(tip(page)).toHaveText("Copied");
  expect(focuses(fake)).toHaveLength(1);
});
