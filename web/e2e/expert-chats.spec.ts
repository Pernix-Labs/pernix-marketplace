import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import {
  CHAT_TERMINAL,
  CHATS,
  CHATS_NOW,
  chatCodex,
  chatNoAnswer,
  chatStopped,
  chats,
  NO_CHATS,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend({
  page: async ({ context }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(errors, "console errors").toEqual([]);
  },
});

const region = (page: Page) => page.getByRole("region", { name: "Expert chats" });
const row = (page: Page, id: string) => page.locator(`[data-session="${id}"]`);
const dialog = (page: Page) => page.getByRole("dialog", { name: "PostgreSQL DBA" });

async function open(page: Page, fake: Fake, id = CHATS) {
  await page.clock.setFixedTime(CHATS_NOW);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${id}`);
  await expect.poll(() => fake.streams()).toBe(1);
  await expect(region(page)).toBeVisible();
}

async function axe(page: Page) {
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(violations.map((v) => v.id)).toEqual([]);
}

test("list rows, empty state and axe", async ({ page, fake }) => {
  await open(page, fake);
  const r = region(page);
  await expect(r.locator(".px-xc__name")).toHaveText(Array(4).fill("PostgreSQL DBA"));
  await expect(r.locator(".px-xc__meta")).toHaveText([
    "Architect asked 2 questions · Today 14:02",
    "Coordinator asked 1 question · Today 13:40 · No answer",
    "Architect asked 1 question · Today 14:08 · Answering…",
    "Architect asked 1 question · Today 14:09 · Waiting for you",
  ]);
  const q = row(page, chats.a.id).locator(".px-xc__q");
  await expect(q).toHaveCSS("text-overflow", "ellipsis");
  expect(await q.evaluate((e) => e.scrollWidth > e.clientWidth)).toBe(true);
  await expect(r).not.toContainText("cs_");
  await axe(page);
  await page.goto(`/items/${NO_CHATS}`);
  await expect(region(page).locator(".px-xc__empty")).toHaveText(
    "No expert chats yet. They show here when an agent asks an expert.",
  );
});

test("a finished chat opens from text and blank space, closes three ways", async ({
  page,
  fake,
}) => {
  await open(page, fake);
  const a = row(page, chats.a.id);
  await a.locator(".px-xc__q").click();
  const d = dialog(page);
  await expect(d).toBeVisible();
  // The tag shows the model; the name and the time are the line's own text.
  await expect(d.locator(".px-xc__from strong + span")).toHaveText([
    "14:02",
    "Expert · 14:05",
    "14:06",
    "Expert · 14:07",
    "14:07",
  ]);
  await expect(d.locator(".px-xc__from strong")).toHaveText([
    "Architect",
    "PostgreSQL DBA",
    "Architect",
    "PostgreSQL DBA",
    "Pernix",
  ]);
  await expect(d.locator(".px-xc__files")).toHaveText("Files to read: design.md (61 KB)");
  await expect(d.locator(".px-xc__muted")).toHaveText([
    "Files changed while the expert worked: a.txt",
    "The answer was too long and was cut.",
  ]);
  await expect(d.getByRole("button", { name: "Stop" })).toHaveCount(0);
  await expect(d.getByRole("button", { name: "Open terminal" })).toHaveCount(0);
  await axe(page);
  await d.getByRole("button", { name: "Copy id" }).click();
  await expect(page.locator("[data-copy-live]")).toHaveText("Copied");
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(chats.a.id);
  await d.getByRole("button", { name: "Close" }).click();
  await expect(d).toHaveCount(0);
  await expect(a).toBeFocused();

  const box = await a.boundingBox();
  if (!box) throw new Error("row has no box");
  await a.click({ position: { x: box.width - 48, y: 6 } });
  await expect(d).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(d).toHaveCount(0);
  await expect(a).toBeFocused();

  await a.click();
  await expect(d).toBeVisible();
  await page.mouse.click(4, 4);
  await expect(d).toHaveCount(0);
  await expect(a).toBeFocused();

  await row(page, chats.b.id).click();
  await expect(d.locator(".px-xc__muted")).toHaveText(
    "No answer: the expert stopped without reporting back.",
  );
});

test("waiting chat: Open terminal focuses S-d's terminal", async ({ page, fake }) => {
  await open(page, fake);
  await row(page, chats.d.id).click();
  const d = dialog(page);
  await expect(d.locator(".px-xc__live")).toHaveText("Waiting for you in its terminal.");
  await d.getByRole("button", { name: "Open terminal" }).click();
  await expect
    .poll(() => fake.mutations().filter((m) => m.path === "/api/terminal/focus"))
    .toEqual([expect.objectContaining({ body: { handle: CHAT_TERMINAL } })]);
});

test("Stop: stopping, then the streamed stopped line and no footer", async ({
  page,
  fake,
  isMobile,
}) => {
  await open(page, fake);
  await row(page, chats.c.id).click();
  const d = dialog(page);
  await expect(d.locator(".px-xc__live")).toHaveText("Answering…");
  await expect(d.getByRole("button", { name: "Open terminal" })).toBeVisible();
  await d.getByRole("button", { name: "Stop" }).click();
  await expect
    .poll(() => fake.mutations().map((m) => m.path))
    .toContain(`/api/items/${CHATS}/consultations/${chats.c.id}/stop`);
  await expect(d.locator(".px-xc__live")).toHaveText("Stopping…");
  await expect(d.locator(isMobile ? ".px-sheet__foot" : ".px-dialog__foot")).toBeVisible();
  await expect(d.getByRole("button", { name: "Stop" })).toBeDisabled();
  fake.setConsults(CHATS, [chats.a, chats.b, chatStopped(), chats.d]);
  await expect(d.locator(".px-xc__muted")).toHaveText("No answer: stopped by You at 14:10.");
  await expect(d.locator(isMobile ? ".px-sheet__foot" : ".px-dialog__foot")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(row(page, chats.c.id).locator(".px-xc__meta")).toHaveText(
    "Architect asked 1 question · Today 14:08 · No answer",
  );
});

test("S-c on another computer: Stop without Open terminal", async ({ page, fake }) => {
  fake.setConsults(CHATS, [chats.a, chats.b, { ...chats.c, terminal: undefined }, chats.d]);
  await open(page, fake);
  await row(page, chats.c.id).click();
  const d = dialog(page);
  await expect(d.getByRole("button", { name: "Stop" })).toBeVisible();
  await expect(d.getByRole("button", { name: "Open terminal" })).toHaveCount(0);
});

test("review CONV-2: a resync rereads the chats", async ({ page, fake }) => {
  await open(page, fake);
  const get = `GET /api/items/${CHATS}/consultations`;
  const n = fake.requests.filter((r) => r === get).length;
  fake.resync();
  await expect.poll(() => fake.requests.filter((r) => r === get).length).toBeGreaterThan(n);
});

shared.describe("refused Stop", () => {
  // The browser logs the refusal's 403 as a console error.
  shared.use({ noise: /status of 403/ });
  shared("review CONV-3: a refused Stop shows pernixd's reason", async ({ page, fake }) => {
    const message = "only the asker, the foreman or the human can stop";
    await page.route(`**/api/items/${CHATS}/consultations/${chats.c.id}/stop`, (r) =>
      r.fulfill({
        status: 403,
        contentType: "application/json",
        body: JSON.stringify({ kind: "rule", detail: { rule: "consult" }, message }),
      }),
    );
    await open(page, fake);
    await row(page, chats.c.id).click();
    const d = dialog(page);
    await d.getByRole("button", { name: "Stop" }).click();
    await expect(d.getByRole("alert")).toHaveText(message);
  });
});

test("a Codex expert shows the Codex logo and no model name", async ({ page, fake }) => {
  fake.setConsults(CHATS, [chatCodex]);
  await open(page, fake);
  await row(page, chatCodex.id).click();
  const d = dialog(page);
  // Both answered turns show the expert's line with the Codex logo.
  await expect(d.locator('img[src="/agents/codex.png"]')).toHaveCount(2);
  await expect(d.getByText("Expert · 14:05", { exact: true })).toBeVisible();
});

test("a chat whose last turn has no answer names its agent and keeps Open terminal", async ({
  page,
  fake,
}) => {
  fake.setConsults(CHATS, [chatNoAnswer]);
  await open(page, fake);
  await row(page, chatNoAnswer.id).click();
  const d = dialog(page);
  await expect(
    d.getByText("OpenCode ended without an answer. Look at its terminal.", { exact: true }),
  ).toBeVisible();
  await expect(d.getByRole("button", { name: "Open terminal" })).toBeVisible();
  await expect(d.getByRole("button", { name: "Stop" })).toHaveCount(0);
});
