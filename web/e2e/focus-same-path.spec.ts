import type { Page } from "@playwright/test";
import { applied, SPEC, spec, thread } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const ITEM = `/items/${SPEC}`;
const heading = (page: Page) => page.locator('main h1[tabindex="-1"]');

async function open(page: Page, fake: Fake, path: string) {
  fake.setItem({ ...spec, threads: [thread({ id: "th_0000000001" })] });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(heading(page)).toBeVisible();
}

test("phone: opening a thread moves focus to the item heading", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(!isMobile, "phone thread list");
  await open(page, fake, `${ITEM}/threads`);
  await page.locator('main a[href*="?thread=th_"]').first().click();
  await expect(page).toHaveURL(/\?thread=th_0000000001$/);
  await expect(heading(page)).toBeFocused();
});

test("phone: opening a report moves focus to the item heading", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(!isMobile, "phone report list");
  await open(page, fake, `${ITEM}/reports`);
  await page.locator('main a[href*="?report="]').first().click();
  await expect(page).toHaveURL(/\?report=/);
  await expect(heading(page)).toBeFocused();
});

test("a posted new thread moves focus to the item heading", async ({ fake, page }) => {
  await open(page, fake, `${ITEM}/threads?thread=new`);
  const created = thread({ id: "th_0000000002" });
  fake.onCommand((id, b) => {
    if ((b as { kind?: string }).kind !== "open-thread") return { status: 200, body: applied(id) };
    const v = { ...spec, threads: [created] };
    fake.setItem(v);
    const op = { "thread-opened": { thread: created.id, post: created.posts[0]?.id ?? "" } };
    return { status: 200, body: applied(v, [op]) };
  });
  await page.getByLabel("Message", { exact: true }).fill("foo");
  await page.getByRole("button", { name: "Post", exact: true }).click();
  await expect(page).not.toHaveURL(/thread=new/);
  await expect(heading(page)).toBeFocused();
});

test("Open <doc> of a missing doc moves focus to the item heading", async ({ fake, page }) => {
  await open(page, fake, `${ITEM}/docs?doc=test-cases`);
  await page.getByRole("link", { name: "Open Design" }).click();
  await expect(page).toHaveURL(/doc=design$/);
  await expect(heading(page)).toBeFocused();
});
