import type { Page } from "@playwright/test";
import { boardOf } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

// P163: real touch input through CDP, so the browser also decides about scrolling.
test.skip(({ isMobile }) => !isMobile, "the phone board only");

type At = [x: number, y: number];

async function open(page: Page, fake: Fake, status: string) {
  fake.setBoard(boardOf(400));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  const chunk = page.waitForResponse(/\/assets\/swipe-/);
  await page.goto(`/board?status=${status}`);
  await page.evaluate((u) => import(u), (await chunk).url());
  await expect(page.locator(".px-switch")).toBeVisible();
}

async function touch(page: Page) {
  const cdp = await page.context().newCDPSession(page);
  const send = (type: "touchStart" | "touchMove" | "touchEnd", ...points: At[]) =>
    cdp.send("Input.dispatchTouchEvent", {
      type,
      touchPoints: points.map(([x, y], id) => ({ x, y, id })),
    });
  const swipe = async ([x0, y0]: At, [x1, y1]: At, steps = 8) => {
    await send("touchStart", [x0, y0]);
    for (let i = 1; i <= steps; i++)
      await send("touchMove", [x0 + ((x1 - x0) * i) / steps, y0 + ((y1 - y0) * i) / steps]);
    await send("touchEnd");
  };
  return { send, swipe };
}

const name = (page: Page) => page.locator(".px-switch__current .px-switch__name");
async function expectStatus(page: Page, label: string, status: string) {
  await expect(name(page)).toHaveText(label);
  await expect(page).toHaveURL(new RegExp(`/board\\?status=${status}$`));
  await expect(page.locator(".px-col")).toHaveCount(1);
  expect(await page.evaluate(() => scrollX)).toBe(0);
}

test("left shows the next status, right the previous one, with the URL", async ({ fake, page }) => {
  await open(page, fake, "planned");
  const { swipe } = await touch(page);
  const depth = await page.evaluate(() => history.length);
  await swipe([300, 400], [120, 400]);
  await expectStatus(page, "Specifying", "specifying");
  await swipe([120, 400], [300, 400]);
  await expectStatus(page, "Planned", "planned");
  expect(await page.evaluate(() => history.length)).toBe(depth);
});

test("one swipe moves one status, however long or fast", async ({ fake, page }) => {
  await open(page, fake, "planned");
  const { swipe } = await touch(page);
  await swipe([365, 400], [2, 400], 2);
  await expectStatus(page, "Specifying", "specifying");
  await swipe([365, 400], [2, 400], 60);
  await expectStatus(page, "In Progress", "in-progress");
});

test("the first and last status stay, as with the disabled buttons", async ({ fake, page }) => {
  await open(page, fake, "draft");
  const { swipe } = await touch(page);
  await swipe([100, 400], [320, 400]);
  await expectStatus(page, "Draft", "draft");
  await open(page, fake, "abandoned");
  await swipe([320, 400], [100, 400]);
  await expectStatus(page, "Abandoned", "abandoned");
  await swipe([100, 400], [320, 400]);
  await expectStatus(page, "Done", "done");
});

test("short, mostly vertical, returned, two-finger and edge swipes change nothing", async ({
  fake,
  page,
}) => {
  await open(page, fake, "planned");
  const { send, swipe } = await touch(page);
  await swipe([200, 400], [165, 400]);
  await swipe([250, 600], [150, 300]);
  await send("touchStart", [300, 400]);
  await send("touchMove", [200, 400]);
  await send("touchMove", [290, 400]);
  await send("touchEnd");
  await send("touchStart", [300, 400]);
  await send("touchStart", [300, 400], [330, 500]);
  await send("touchMove", [150, 400], [180, 500]);
  await send("touchEnd");
  await swipe([5, 400], [250, 400]);
  await swipe([388, 400], [150, 400]);
  await expectStatus(page, "Planned", "planned");
  await swipe([300, 400], [120, 400]);
  await expectStatus(page, "Specifying", "specifying");
});

test("vertical scroll keeps working and changes no status", async ({ fake, page }) => {
  await open(page, fake, "planned");
  await page.getByRole("button", { name: /^Show \d+ more$/ }).click();
  const { swipe } = await touch(page);
  await page.evaluate(() => scrollTo(0, 0));
  await swipe([200, 700], [190, 300], 12);
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(100);
  await expectStatus(page, "Planned", "planned");
});

test("tapping a card opens it", async ({ fake, page }) => {
  await open(page, fake, "planned");
  const { send } = await touch(page);
  const card = page.locator(".px-card").first();
  const id = await card.getAttribute("data-id");
  const box = await card.boundingBox();
  if (!box) throw new Error("no box");
  await send("touchStart", [box.x + 60, box.y + 20]);
  await send("touchEnd");
  await expect(page).toHaveURL(new RegExp(`/board\\?.*item=${id}$`));
  await expect(page.getByRole("dialog")).toBeVisible();
});

test("a swipe that starts on a card moves the status and opens nothing; below a short column it works too", async ({
  fake,
  page,
}) => {
  await open(page, fake, "planned");
  const { swipe } = await touch(page);
  const box = await page.locator(".px-card").first().boundingBox();
  if (!box) throw new Error("no box");
  await swipe([box.x + 250, box.y + 30], [box.x + 60, box.y + 30]);
  await expectStatus(page, "Specifying", "specifying");
  fake.setBoard({ ...boardOf(400), entries: boardOf(400).entries.slice(0, 1) });
  await page.reload();
  await expect(page.locator(".px-card").or(page.locator(".px-col__empty"))).toHaveCount(1);
  await swipe([300, 740], [120, 740]);
  await expectStatus(page, "In Progress", "in-progress");
});

test("an open status sheet keeps the swipe", async ({ fake, page }) => {
  await open(page, fake, "planned");
  const { swipe } = await touch(page);
  await page.locator(".px-switch__current").click();
  const sheet = page.getByRole("dialog", { name: "Status" });
  await expect(sheet).toBeVisible();
  await swipe([300, 200], [100, 200]);
  await expect(sheet).toBeVisible();
  await expect(page).toHaveURL(/status=planned$/);
});
