import type { Locator, Page } from "@playwright/test";
import type { BoardEntry } from "../src/api";
import { boardOf, itemOf, type MoveScenario, movesFor, ruleError } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { choose } from "./menu";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend<{ expected: string[] }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  expected: async ({}, use) => use([]),
  page: async ({ context, expected }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    for (const x of expected) {
      const i = errors.indexOf(x);
      expect(i, `expected console error: ${x}`).toBeGreaterThanOrEqual(0);
      errors.splice(i, 1);
    }
    expect(errors, "console errors, page errors or CSP violations").toEqual([]);
  },
});

test.skip(({ isMobile }) => !isMobile, "long-press and sheets are mobile only");

const reads = (fake: Fake, r: string) => fake.requests.filter((x) => x === r).length;
const card = (page: Page, id: string) => page.locator(`.px-col .px-card[data-id="${id}"]`);

function setup(fake: Fake, scenario: MoveScenario = "assignee-required"): BoardEntry {
  const b = boardOf(24);
  const e = b.entries.find((x) => x.status === "in-progress") as BoardEntry;
  e.statusSince = Math.max(...b.entries.map((x) => x.statusSince)) + 1;
  fake.setBoard(b);
  fake.setItem(itemOf(e, { moves: movesFor("in-progress", scenario) }));
  return e;
}

async function ready(page: Page, fake: Fake, path: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect.poll(() => fake.streams()).toBe(1);
}

async function expectRows(sheet: Locator) {
  const row = (name: string) => sheet.getByRole("menuitemradio", { name: new RegExp(`^${name}`) });
  await expect(sheet.getByRole("menuitemradio")).toHaveText([
    "SpecifyingAsks for a reason",
    "In Progress",
    "Code ReviewNeeds an assignee. Assign it first, or ask the foreman to start it.",
    "AbandonedAsks for a reason",
  ]);
  await expect(row("Code Review")).toHaveAttribute("data-state", "rejected");
  await expect(row("Code Review").locator(".px-icon")).toBeVisible();
  await expect(row("In Progress")).toHaveAttribute("aria-checked", "true");
}

async function expectStacked(sheet: Locator, primary: string) {
  const buttons = sheet.locator(".px-sheet__foot .px-btn");
  await expect(buttons).toHaveText([primary, "Cancel"]);
  const [a, b] = [await buttons.nth(0).boundingBox(), await buttons.nth(1).boundingBox()];
  if (!a || !b) throw new Error("no box");
  expect(b.y).toBeGreaterThanOrEqual(a.y + a.height);
  expect(b.x).toBe(a.x);
  expect(b.width).toBe(a.width);
}

test("long-press on a card opens the Move to sheet with rejected rows", async ({ fake, page }) => {
  const e = setup(fake);
  await ready(page, fake, "/board");
  const box = await card(page, e.id).boundingBox();
  if (!box) throw new Error("no box");
  await page.mouse.move(box.x + 20, box.y + 20);
  await page.mouse.down();
  const sheet = page.getByRole("dialog", { name: "Move to…" });
  await expect(sheet).toBeVisible();
  await page.mouse.up();
  await expect(sheet.locator(".px-mv-sub")).toHaveText(new RegExp(`^${e.id} · .+ · In Progress$`));
  await expectRows(sheet);
  await expect(page).toHaveURL(/\/board$/);

  await sheet.getByRole("menuitemradio", { name: /^Abandoned/ }).click();
  const dialog = page.getByRole("dialog", { name: `Abandon ${e.id}?` });
  await expect(dialog).toHaveClass(/px-sheet/);
  await expect(sheet).toHaveCount(0);
  await expectStacked(dialog, "Abandon item");
});

test("item page More opens the Move to sheet with no extra item read", async ({ fake, page }) => {
  const e = setup(fake);
  await ready(page, fake, `/items/${e.id}`);
  await expect(page.locator("main h1")).toHaveText(e.title);
  const n = reads(fake, `GET /api/items/${e.id}`);
  await choose(page, "Move to…");
  const sheet = page.getByRole("dialog", { name: "Move to…" });
  await expectRows(sheet);
  await sheet.getByRole("menuitemradio", { name: /^Specifying/ }).click();
  const dialog = page.getByRole("dialog", { name: `Move ${e.id} back to Specifying?` });
  await expect(dialog).toHaveClass(/px-sheet/);
  await expectStacked(dialog, "Move to Specifying");
  expect(reads(fake, `GET /api/items/${e.id}`)).toBe(n);
});

async function longPress(page: Page, id: string) {
  const box = await card(page, id).boundingBox();
  if (!box) throw new Error("no box");
  await page.mouse.move(box.x + 20, box.y + 20);
  await page.mouse.down();
  const sheet = page.getByRole("dialog", { name: "Move to…" });
  await expect(sheet).toBeVisible();
  await page.mouse.up();
  return sheet;
}

test("Override opens as a sheet from a held round cap (engine shape)", async ({ fake, page }) => {
  const e = setup(fake, "override");
  await ready(page, fake, "/board");
  const sheet = await longPress(page, e.id);
  await sheet.getByRole("menuitemradio", { name: /^Code Review/ }).click();
  const dialog = page.getByRole("dialog", { name: "Override the round cap" });
  await expect(dialog).toHaveClass(/px-sheet/);
  await expect(dialog).toContainText(`Lets ${e.id} enter Code Review round 1.`);
  await expectStacked(dialog, "Override");
});

test("Failed precondition opens as a sheet", async ({ fake, page, expected }) => {
  expected.push("Failed to load resource: the server responded with a status of 409 (Conflict)");
  const e = setup(fake, "allowed");
  fake.onCommand(() => ({
    status: 409,
    body: ruleError({
      preconditions: {
        row: "T6",
        checked: ["title-valid", "description-set"],
        failed: ["description-set"],
        primary: "description-missing",
      },
    }),
  }));
  await ready(page, fake, "/board");
  const sheet = await longPress(page, e.id);
  await sheet.getByRole("menuitemradio", { name: /^Code Review/ }).click();
  const dialog = page.getByRole("dialog", { name: "Can't move to Code Review" });
  await expect(dialog).toHaveClass(/px-sheet/);
  await expect(dialog).toContainText("Needs a description.");
  await expect(dialog.getByRole("button", { name: "Got it" })).toHaveClass(/px-btn--touch/);
});
