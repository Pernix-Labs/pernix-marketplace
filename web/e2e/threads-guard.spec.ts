import type { Dialog, Page } from "@playwright/test";
import { itemFor, post, thread } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const ID = "it_0000000001";
const A = "th_000000000a";
const B = "th_000000000b";
const BASE = `/items/${ID}/threads`;

async function open(page: Page, fake: Fake) {
  const t = (id: string, body: string) =>
    thread({ id, posts: [post({ id: `po_${id}`, body, bodyHtml: `<p>${body}</p>` })] });
  fake.setItem(itemFor("in-progress", { id: ID, threads: [t(A, "First"), t(B, "Second")] }));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`${BASE}?thread=${A}`);
  await expect(page.getByRole("region", { name: "First" })).toBeVisible();
}

const reply = (page: Page) => page.getByLabel("Reply", { exact: true });
const pending = (page: Page) => page.getByRole("article", { name: "You, now" });
const discard = (page: Page) => page.getByRole("dialog", { name: "Discard changes?" });

// A real click and keys give the sticky user activation Chromium needs before it shows beforeunload.
async function type(page: Page, text: string) {
  await reply(page).click();
  await expect(page.locator(".px-ed")).toBeVisible();
  await reply(page).pressSequentially(text);
}

const STATES: {
  name: string;
  make(page: Page, fake: Fake): Promise<void>;
  kept(page: Page): Promise<void>;
}[] = [
  {
    name: "Failed post",
    async make(page, fake) {
      fake.onCommand(() => "destroy");
      await type(page, "Lost reply");
      await page.getByRole("button", { name: "Reply", exact: true }).click();
      await expect(pending(page)).toContainText("Couldn't send.");
    },
    kept: (page) => expect(pending(page)).toContainText("Lost reply"),
  },
  {
    name: "Sending post",
    async make(page, fake) {
      fake.hold(`/api/items/${ID}/commands`);
      await type(page, "Slow reply");
      await page.getByRole("button", { name: "Reply", exact: true }).click();
      await expect(pending(page)).toContainText("Sending");
    },
    kept: (page) => expect(pending(page)).toContainText("Slow reply"),
  },
  {
    name: "typed draft",
    make: (page) => type(page, "Unsent draft"),
    kept: (page) => expect(reply(page)).toHaveValue("Unsent draft"),
  },
];

async function dismissed(page: Page, leave: () => Promise<unknown>): Promise<string> {
  const dialog = page.waitForEvent("dialog");
  void leave().catch(() => {});
  const d: Dialog = await dialog;
  await d.dismiss();
  return d.type();
}

for (const s of STATES) {
  test(`${s.name}: reload and tab close raise beforeunload; dismissed keeps it`, async ({
    fake,
    page,
  }) => {
    await open(page, fake);
    await s.make(page, fake);
    expect(await dismissed(page, () => page.reload())).toBe("beforeunload");
    await s.kept(page);
    expect(await dismissed(page, () => page.close({ runBeforeUnload: true }))).toBe("beforeunload");
    expect(page.isClosed()).toBe(false);
    await s.kept(page);
  });
}

test("in-app link with a Failed post opens Discard; Keep editing stays", async ({ fake, page }) => {
  await open(page, fake);
  await STATES[0].make(page, fake);
  await page.getByRole("link", { name: "Overview" }).click();
  await expect(discard(page)).toBeVisible();
  await discard(page).getByRole("button", { name: "Keep editing" }).click();
  await expect(discard(page)).toHaveCount(0);
  await expect(page).toHaveURL(`${BASE}?thread=${A}`);
  await STATES[0].kept(page);
  await page.getByRole("link", { name: "Overview" }).click();
  await discard(page).getByRole("button", { name: "Discard" }).click();
  await expect(page).toHaveURL(`/items/${ID}`);
});

test("switching threads inside the tab keeps drafts without a Discard dialog", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake);
  await type(page, "Draft for first");
  if (isMobile) {
    await page.locator(".px-threads__back").click();
    await expect(page).toHaveURL(BASE);
  }
  await page.getByRole("link", { name: /^Second/ }).click();
  await expect(discard(page)).toHaveCount(0);
  await expect(page.getByRole("region", { name: "Second" })).toBeVisible();
  await expect(reply(page)).toHaveValue("");
  if (isMobile) await page.locator(".px-threads__back").click();
  await page.getByRole("link", { name: /^First/ }).click();
  await expect(discard(page)).toHaveCount(0);
  await expect(reply(page)).toHaveValue("Draft for first");
});

test("nothing reaches browser storage after a failed post and a typed draft", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await STATES[0].make(page, fake);
  await reply(page).pressSequentially("Another draft");
  const stored = () =>
    page.evaluate(async () => ({
      local: localStorage.length,
      session: sessionStorage.length,
      idb: (await indexedDB.databases()).length,
    }));
  expect(await stored()).toEqual({ local: 0, session: 0, idb: 0 });
});

// Discard drops the item's unsent text, so a later visit with nothing typed leaves freely.
for (const s of [STATES[0], STATES[2]]) {
  test(`${s.name}: after Discard, a later visit leaves without asking`, async ({
    fake,
    page,
    isMobile,
  }) => {
    await open(page, fake);
    await s.make(page, fake);
    await page.getByRole("link", { name: "Overview" }).click();
    await discard(page).getByRole("button", { name: "Discard" }).click();
    await expect(page).toHaveURL(`/items/${ID}`);
    await page.getByRole("link", { name: "Threads" }).first().click();
    if (isMobile) await expect(page).toHaveURL(BASE);
    else await page.getByRole("link", { name: /^Second/ }).click();
    await page.getByRole("link", { name: "Overview" }).click();
    await expect(page).toHaveURL(`/items/${ID}`);
    await expect(discard(page)).toHaveCount(0);
  });
}
