import type { Page } from "@playwright/test";
import type { Status } from "../src/api";
import { boardOf, event, LIVENESS, withLiveness } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const LABEL: Record<Status, string> = {
  draft: "Draft",
  planned: "Planned",
  specifying: "Specifying",
  "in-progress": "In Progress",
  "code-review": "Code Review",
  qa: "QA",
  pr: "PR",
  done: "Done",
  abandoned: "Abandoned",
};
const STATUSES = Object.keys(LABEL) as Status[];
const isMobile = (page: Page) => (page.viewportSize()?.width ?? 0) < 640;

async function ready(page: Page, fake: Fake, path = "/board") {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

/** Mobile shows one column; pick it through the status sheet. */
async function showStatus(page: Page, s: Status) {
  await page.locator(".px-switch__current").click();
  const sheet = page.getByRole("dialog", { name: "Status" });
  await sheet
    .locator(".px-switch__row")
    .filter({ has: page.locator(".px-switch__name", { hasText: new RegExp(`^${LABEL[s]}$`) }) })
    .click();
  await expect(sheet).toHaveCount(0);
}

const col = (page: Page, s: Status) => page.locator(`.px-col[data-status="${s}"]`);
const latest = (b: ReturnType<typeof boardOf>) =>
  b.entries.reduce((a, e) => (e.statusSince > a.statusSince ? e : a)).status;

test("Normal: every status column with its count and cards", async ({ fake, page }) => {
  const b = boardOf(24);
  fake.setBoard(b);
  await ready(page, fake);
  const n = (s: Status) => b.entries.filter((e) => e.status === s).length;
  if (isMobile(page)) {
    const s = latest(b);
    await expect(page.locator(".px-col")).toHaveCount(1);
    await expect(page.getByRole("list", { name: `${LABEL[s]}, ${n(s)} items` })).toBeVisible();
    await expect(col(page, s).locator(".px-card")).toHaveCount(Math.min(n(s), 4));
    return;
  }
  await expect(page.locator(".px-col")).toHaveCount(STATUSES.length);
  for (const s of STATUSES) {
    await expect(col(page, s).locator(".px-col__name")).toHaveText(LABEL[s]);
    await expect(col(page, s).locator(".px-col__count")).toHaveText(String(n(s)));
    await expect(col(page, s).locator(".px-card")).toHaveCount(Math.min(n(s), 4));
  }
  const first = b.entries[0];
  await expect(page.locator(`[data-id="${first.id}"]`)).toHaveAccessibleName(
    new RegExp(`^${first.id}, ${first.title}, ${LABEL[first.status]}`),
  );
  await expect(page.locator(".px-fb-count")).toHaveText("24 items");
});

test("Many items: Show n more reveals the rest of the column", async ({ fake, page }) => {
  fake.setBoard(boardOf(40)); // 5 Draft entries: 4 shown + 1 more
  await ready(page, fake);
  if (isMobile(page)) await showStatus(page, "draft");
  const draft = col(page, "draft");
  await expect(draft.locator(".px-card")).toHaveCount(4);
  await draft.getByRole("button", { name: "Show 1 more" }).click();
  await expect(draft.locator(".px-card")).toHaveCount(5);
  await expect(draft.getByRole("button", { name: /^Show \d+ more$/ })).toHaveCount(0);
});

test("Empty: No items yet, New item opens /items/new", async ({ fake, page }) => {
  fake.setBoard({ entries: [], at: 0 });
  await ready(page, fake);
  await expect(page.getByRole("heading", { name: "No items yet" })).toBeVisible();
  await expect(
    page.getByText(
      "The foreman adds items as it plans. You can add one too, or run pernix item create.",
    ),
  ).toBeVisible();
  await page.getByRole("link", { name: "New item" }).click();
  await expect(page).toHaveURL(`${fake.url}/items/new`);
  await expect(page.locator("main h1")).toHaveText("New item");
});

test("Loading: skeleton while the first board read is held", async ({ fake, page }) => {
  fake.setBoard(boardOf(24));
  const release = fake.hold("/api/board");
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-skelcard").first()).toBeVisible();
  await expect(page.getByText("Loading items", { exact: true })).toBeAttached();
  await expect(page.locator(".px-card")).toHaveCount(0);
  release();
  await expect(page.locator(".px-card").first()).toBeVisible();
  await expect(page.locator(".px-skelcard")).toHaveCount(0);
});

test("Filtered: only matches, no empty-column placeholders", async ({ fake, page }) => {
  fake.setBoard(boardOf(24));
  await ready(page, fake);
  await page.getByRole("textbox", { name: "Search items" }).fill("Board item 2");
  // "Board item 2" and "Board item 20".."24"
  if (!isMobile(page)) {
    await expect(page.locator(".px-fb-count")).toHaveText("6 of 24 items");
    await expect(page.getByRole("button", { name: "Clear filters" })).toBeVisible();
    await expect(page.locator(".px-card")).toHaveCount(6);
  }
  if (isMobile(page)) await showStatus(page, "planned"); // Board item 2
  await expect(page.locator(".px-card").first()).toBeVisible();
  for (const t of await page.locator(".px-card__title").allTextContents())
    expect(t).toMatch(/^Board item 2\d?$/);
  await expect(page.locator(".px-col__empty")).toHaveCount(0);
});

test("dark theme: board surfaces follow the color scheme", async ({ fake, page }) => {
  fake.setBoard(boardOf(24));
  await page.emulateMedia({ colorScheme: "light" });
  await ready(page, fake);
  const card = page.locator(".px-card").first();
  await expect(card).toBeVisible();
  const look = () =>
    card.evaluate((el) => [
      getComputedStyle(document.documentElement).getPropertyValue("--canvas").trim(),
      getComputedStyle(el).backgroundColor,
      getComputedStyle(el).color,
    ]);
  const light = await look();
  await page.emulateMedia({ colorScheme: "dark" });
  const dark = await look();
  for (let i = 0; i < light.length; i++) expect(dark[i]).not.toBe(light[i]);
});

test("rail: segment scrolls its column into view and in-view marks follow", async ({
  fake,
  page,
}) => {
  test.skip(isMobile(page), "desktop rail only");
  fake.setBoard(boardOf(24));
  await ready(page, fake);
  const seg = (s: Status) =>
    page.locator(".px-rail__seg").filter({ hasText: new RegExp(`^${LABEL[s]}\\d+$`) });
  await expect(seg("draft")).toHaveClass(/px-rail__seg--on/);
  await expect(seg("abandoned")).not.toHaveClass(/px-rail__seg--on/);
  await expect(page.getByRole("button", { name: "Previous column" })).toBeDisabled();
  await seg("abandoned").click();
  await expect(seg("abandoned")).toHaveClass(/px-rail__seg--on/);
  await expect(seg("draft")).not.toHaveClass(/px-rail__seg--on/);
  await expect(page.getByRole("button", { name: "Next column" })).toBeDisabled();
  await expect(page.getByRole("button", { name: "Previous column" })).toBeEnabled();
  expect(await page.locator(".px-board__cols").evaluate((el) => el.scrollLeft)).toBeGreaterThan(0);
  await seg("draft").click();
  await expect(seg("draft")).toHaveClass(/px-rail__seg--on/);
  await expect(seg("abandoned")).not.toHaveClass(/px-rail__seg--on/);
});

test("mobile switcher opens on the status of the latest change", async ({ fake, page }) => {
  test.skip(!isMobile(page), "mobile switcher only");
  const b = boardOf(24);
  const qa = b.entries.find((e) => e.status === "qa");
  if (qa) qa.statusSince = Math.max(...b.entries.map((e) => e.statusSince)) + 1;
  fake.setBoard(b);
  await ready(page, fake);
  const s = latest(b);
  expect(s).toBe("qa");
  await expect(page.locator(".px-switch__name")).toHaveText(LABEL[s]);
  await expect(page.locator(".px-col")).toHaveAttribute("data-status", s);
});

test("mobile switcher: an empty first snapshot does not pin the initial status", async ({
  fake,
  page,
}) => {
  test.skip(!isMobile(page), "mobile switcher only");
  fake.setBoard({ entries: [], at: 0 });
  await ready(page, fake);
  await expect(page.getByText("No items yet")).toBeVisible();
  const b = boardOf(24);
  const qa = b.entries.find((e) => e.status === "qa");
  if (qa) qa.statusSince = Math.max(...b.entries.map((e) => e.statusSince)) + 1;
  fake.setBoard(b);
  fake.emit(event(b.entries[0].id));
  await expect(page.locator(".px-switch__name")).toHaveText(LABEL.qa);
});

test("no horizontal page scroll at 1440, 393 and 320", async ({ fake, page }) => {
  fake.setBoard(boardOf(24));
  await ready(page, fake);
  for (const width of isMobile(page) ? [393, 320] : [1440]) {
    await page.setViewportSize({ width, height: 852 });
    await expect(page.locator(".px-card").first()).toBeVisible();
    const [sw, iw] = await page.evaluate(() => [
      document.documentElement.scrollWidth,
      window.innerWidth,
    ]);
    expect(sw, `scrollWidth at ${width}`).toBeLessThanOrEqual(iw);
  }
});

test("entry chunk: item chunk only after board paint, once, from the idle prefetch", async ({
  fake,
  page,
}) => {
  fake.setBoard(boardOf(24));
  const chunk = /\/assets\/ItemPage-[^/]*\.js$/;
  const requested: string[] = [];
  page.on("request", (r) => {
    if (chunk.test(new URL(r.url()).pathname)) requested.push(r.url());
  });
  await ready(page, fake);
  const timing = () =>
    page.evaluate((src) => {
      const re = new RegExp(src);
      return {
        paint: performance.getEntriesByName("pernix:board-paint")[0]?.startTime ?? null,
        chunks: performance
          .getEntriesByType("resource")
          .filter((e) => re.test(new URL(e.name).pathname))
          .map((e) => e.startTime),
      };
    }, chunk.source);
  await expect.poll(async () => (await timing()).chunks.length, { timeout: 10_000 }).toBe(1);
  const t = await timing();
  expect(t.paint).not.toBeNull();
  expect(t.chunks[0]).toBeGreaterThanOrEqual(t.paint as number);
  expect(requested).toHaveLength(1);
});

test("liveness dot per state on agent cards; none for unknown (R4.1, DV11)", async ({
  fake,
  page,
}) => {
  const b = withLiveness(boardOf(24));
  fake.setBoard(b);
  await ready(page, fake);
  for (const state of LIVENESS) {
    const e = b.entries.find((x) => x.liveness === state);
    if (!e) throw new Error(`no ${state} entry`);
    if (isMobile(page)) await showStatus(page, e.status);
    const card = col(page, e.status).locator(`.px-card[data-id="${e.id}"]`);
    await expect(card).toBeVisible();
    const dot = card.locator(".px-assignee__dot");
    if (state === "unknown") {
      await expect(dot).toHaveCount(0);
      await expect(card).not.toHaveAccessibleName(/unknown$/);
    } else {
      await expect(dot).toHaveClass(`px-assignee__dot px-assignee__dot--${state}`);
      await expect(card).toHaveAccessibleName(new RegExp(`, ${state}$`));
    }
  }
});
