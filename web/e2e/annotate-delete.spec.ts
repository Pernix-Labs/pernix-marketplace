import type { Page } from "@playwright/test";
import type { NoteView } from "../src/api";
import { advance, settled } from "./clock";
import { AT, SPEC } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const DESIGN = `/items/${SPEC}/attachments/${AT.design}`;
const COMMANDS = `/api/items/${SPEC}/commands`;

async function open(page: Page, fake: Fake) {
  await page.clock.install();
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(DESIGN);
  await expect(page.locator(".px-note")).toHaveCount(2);
}

/** Freeze the page clock so only advance() moves it (a running clock races the 6 s window).
 *  Not for navigation tests: page loads need the clock running. */
async function pause(page: Page) {
  await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1_000);
}

const card = (page: Page, n: number) =>
  page
    .locator(".px-note")
    .filter({ has: page.locator(".px-note__num", { hasText: new RegExp(`^${n}$`) }) });
const toast = (page: Page) => page.locator(".px-toast", { hasText: "Note deleted" });
const deletes = (fake: Fake) => fake.commands().filter((c) => c.body?.kind === "delete-note");
const fakeNotes = async (page: Page) => {
  const r = await page.request.get(`/api/items/${SPEC}/attachments/${AT.design}/notes`);
  return ((await r.json()) as { notes: NoteView[] }).notes;
};
const shown = (page: Page) => page.locator(".px-note .px-note__num").allTextContents();

async function remove(page: Page, fake: Fake, n: number) {
  await card(page, n).getByRole("button", { name: "Delete note" }).click();
  await expect(card(page, n)).toHaveCount(0);
  await expect(toast(page)).toBeVisible();
  // The page clock also drives rAF, so effects (the beforeunload listener) need a tick.
  await advance(page, fake, 100);
}

test("Undo inside 6 s: no delete-note, card back with number and text", async ({ page, fake }) => {
  await open(page, fake);
  await pause(page);
  await remove(page, fake, 2);
  await advance(page, fake, 5_000);
  expect(deletes(fake)).toEqual([]);
  await toast(page).getByRole("button", { name: "Undo" }).click();
  await expect(card(page, 2)).toContainText("Note 2");
  await expect(card(page, 2).getByRole("button", { name: "Edit note" })).toBeVisible();
  await advance(page, fake, 7_000);
  expect(deletes(fake)).toEqual([]);
  await expect(toast(page)).toHaveCount(0);
});

test("window end: exactly one delete-note", async ({ page, fake }) => {
  await open(page, fake);
  await pause(page);
  await remove(page, fake, 2);
  await advance(page, fake, 5_800);
  expect(deletes(fake)).toEqual([]);
  await advance(page, fake, 200);
  await expect.poll(() => deletes(fake).length).toBe(1);
  expect(deletes(fake)[0].body).toEqual({ kind: "delete-note", note: "nt_0000000002" });
  await advance(page, fake, 10_000);
  expect(deletes(fake)).toHaveLength(1);
  // No item event: the 200 item view alone keeps the card gone (F11).
  await expect.poll(() => shown(page)).toEqual(["1"]);
  await advance(page, fake, 1_000);
  expect(await shown(page)).toEqual(["1"]);
});

test("an open menu holds the Undo window: no delete-note while it is open, the window resumes after", async ({
  page,
  fake,
}) => {
  await open(page, fake);
  await pause(page);
  await remove(page, fake, 2);
  await page.getByRole("button", { name: "Account menu" }).click();
  await expect(page.getByRole("menu", { name: "Account menu" })).toBeVisible();
  await advance(page, fake, 6_500);
  expect(deletes(fake)).toEqual([]);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu", { name: "Account menu" })).toHaveCount(0);
  await expect(toast(page).getByRole("button", { name: "Undo" })).toBeVisible();
  await advance(page, fake, 5_000);
  expect(deletes(fake)).toEqual([]);
  await advance(page, fake, 1_000);
  await expect.poll(() => deletes(fake).length).toBe(1);
});

test("in-app link inside the window: one request at once, return equals the fake", async ({
  page,
  fake,
}) => {
  await open(page, fake);
  await remove(page, fake, 2);
  await page
    .getByRole("navigation", { name: "Spec docs" })
    .getByRole("link", { name: /Requirements/ })
    .click();
  await expect(page).toHaveURL(`/items/${SPEC}/docs?doc=requirements`);
  // No clock advance: the flush on leave sends now, not at the window end.
  await expect.poll(() => deletes(fake).length).toBe(1);
  await page.goBack();
  await expect(page).toHaveURL(DESIGN);
  const want = (await fakeNotes(page)).map((n) => String(n.number));
  expect(want).toEqual(["1"]);
  await expect.poll(() => shown(page)).toEqual(want);
  await advance(page, fake, 7_000);
  expect(deletes(fake)).toHaveLength(1);
});

test("reload inside the window: beforeunload, accept -> nothing sent, note still a draft", async ({
  page,
  fake,
}) => {
  await open(page, fake);
  await remove(page, fake, 2);
  const asked: string[] = [];
  page.once("dialog", (d) => {
    asked.push(d.type());
    void d.accept();
  });
  await page.reload();
  expect(asked).toEqual(["beforeunload"]);
  await expect(page.locator(".px-note")).toHaveCount(2);
  await advance(page, fake, 7_000);
  expect(deletes(fake)).toEqual([]);
  await expect(card(page, 2)).toContainText("Note 2");
  await expect(card(page, 2).getByRole("button", { name: "Edit note" })).toBeVisible();
  expect((await fakeNotes(page)).find((n) => n.number === 2)?.state).toBe("draft");
});

test("Request changes inside the window: delete completes before request-changes", async ({
  page,
  fake,
}) => {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  const r = await page.request.post(COMMANDS, {
    headers: { "Idempotency-Key": "seed-note-3" },
    data: {
      kind: "add-note",
      target: AT.design,
      lines: { start: 10, end: 12 },
      body: "Note 3",
    },
  });
  expect(r.ok()).toBe(true);
  await page.clock.install();
  await page.goto(DESIGN);
  await expect(page.locator(".px-note")).toHaveCount(3);
  await pause(page);
  await remove(page, fake, 2);
  await expect(page.locator(".px-reqbar")).toContainText("Request changes (1)");

  const before = fake.requests.length;
  const posts = () => fake.requests.slice(before).filter((x) => x === `POST ${COMMANDS}`).length;
  const release = fake.hold(COMMANDS);
  await page.locator(".px-reqbar").getByRole("button", { name: "Request changes" }).click();
  await expect.poll(posts).toBe(1);
  await settled(page, fake);
  expect(posts()).toBe(1);
  release();
  await expect(page.locator(".px-reqsent")).toBeVisible();
  expect(
    fake
      .commands()
      .slice(1)
      .map((c) => c.body),
  ).toEqual([
    { kind: "delete-note", note: "nt_0000000002" },
    { kind: "request-changes", target: AT.design },
  ]);
  const notes = await fakeNotes(page);
  expect(notes.map((n) => [n.number, n.state])).toEqual([
    [1, "sent"],
    [3, "sent"],
  ]);
});
