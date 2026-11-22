import type { Locator, Page } from "@playwright/test";
import type { BoardEntry } from "../src/api";
import { boardOf } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

type Dim = "Project" | "Repo" | "Flag";
const b = boardOf(24);
const TOTAL = b.entries.length;
const isMobile = (page: Page) => (page.viewportSize()?.width ?? 0) < 640;
const count = (pred: (e: BoardEntry) => boolean) => b.entries.filter(pred).length;

async function ready(page: Page, fake: Fake) {
  fake.setBoard(b);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

const filtersSheet = (page: Page) => page.getByRole("dialog", { name: "Filters" });

async function openSheet(page: Page) {
  if (!(await filtersSheet(page).isVisible()))
    await page.getByRole("button", { name: /^Filters/ }).click();
  await expect(filtersSheet(page)).toBeVisible();
  return filtersSheet(page);
}

async function closeSheet(page: Page) {
  await filtersSheet(page)
    .getByRole("button", { name: /^Show \d+ items$/ })
    .click();
  await expect(filtersSheet(page)).toHaveCount(0);
}

/** Desktop: the chip's popover. Mobile: the select sheet swapped in from Filters. */
async function openDim(page: Page, d: Dim): Promise<Locator> {
  if (isMobile(page)) {
    const sheet = await openSheet(page);
    await sheet.getByRole("button", { name: d, exact: true }).click();
  } else {
    await page.locator(".px-fb-bar .px-fb-chip__main").filter({ hasText: d }).click();
  }
  const menu = page.getByRole("dialog", { name: d });
  await expect(menu).toBeVisible();
  return menu;
}

const row = (menu: Locator, label: string) =>
  menu.locator("label.px-check", { hasText: new RegExp(`^${label}$`) });

async function pick(page: Page, d: Dim, labels: string[]) {
  const menu = await openDim(page, d);
  for (const l of labels) await row(menu, l).click();
  await menu.getByRole("button", { name: "Done" }).click();
  if (isMobile(page)) await closeSheet(page);
  else await expect(menu).toHaveCount(0);
}

async function pickType(page: Page, label: "Spec" | "One-Off") {
  if (!isMobile(page)) return pick(page, "Type" as Dim, [label]);
  const sheet = await openSheet(page);
  await sheet.getByRole("button", { name: label, exact: true }).click();
  await closeSheet(page);
}

async function mine(page: Page) {
  if (!isMobile(page)) return page.getByRole("button", { name: "Mine", exact: true }).click();
  const sheet = await openSheet(page);
  await sheet.getByRole("switch", { name: "Mine" }).click();
  await closeSheet(page);
}

async function expectShown(page: Page, n: number) {
  if (!isMobile(page)) {
    await expect(page.locator(".px-fb-count")).toHaveText(
      n === TOTAL ? `${TOTAL} items` : `${n} of ${TOTAL} items`,
    );
    return;
  }
  const sheet = await openSheet(page);
  await expect(sheet.getByRole("button", { name: `Show ${n} items` })).toBeVisible();
  await closeSheet(page);
}

const inAlpha = (e: BoardEntry) => e.project === "alpha";
const isMine = (e: BoardEntry) =>
  e.assignee === "human" || e.flags.some((f) => f.kind === "waiting-human");

test("each dimension filters on its own", async ({ fake, page }) => {
  await ready(page, fake);
  const cases: [string, () => Promise<unknown>, number][] = [
    ["project", () => pick(page, "Project", ["alpha"]), count(inAlpha)],
    ["repo", () => pick(page, "Repo", ["repo-b1"]), count((e) => e.repo === "repo-b1")],
    ["type", () => pickType(page, "Spec"), count((e) => e.type === "spec")],
    [
      "flag",
      () => pick(page, "Flag", ["Blocked"]),
      count((e) => e.flags.some((f) => f.kind === "blocked")),
    ],
    ["mine", () => mine(page), count(isMine)],
    [
      "text",
      () => page.getByRole("textbox", { name: "Search items" }).fill("item 1"),
      count((e) => e.title.includes("item 1")),
    ],
  ];
  for (const [name, apply, n] of cases) {
    await test.step(name, async () => {
      expect(n).toBeGreaterThan(0);
      expect(n).toBeLessThan(TOTAL);
      await apply();
      await expectShown(page, n);
      await page.evaluate(() => localStorage.clear());
      await page.reload();
      await expectShown(page, TOTAL);
    });
  }
});

test("combinations narrow together", async ({ fake, page }) => {
  await ready(page, fake);
  await pick(page, "Project", ["alpha", "beta"]);
  await pickType(page, "One-Off");
  await mine(page);
  const n = count(
    (e) => ["alpha", "beta"].includes(e.project) && e.type === "one-off" && isMine(e),
  );
  expect(n).toBeGreaterThan(0);
  await expectShown(page, n);
  const chip = isMobile(page) ? page.locator(".px-fb-applied") : page.locator(".px-fb-bar");
  await expect(chip.locator(".px-fb-chip__main").filter({ hasText: "Project" })).toHaveText(
    /alpha \+1/,
  );
});

test("Project narrows Repo and drops repos of unchosen projects", async ({ fake, page }) => {
  await ready(page, fake);
  await pick(page, "Project", ["alpha"]);
  const menu = await openDim(page, "Repo");
  await expect(menu.locator(".px-fb-note")).toHaveText(
    isMobile(page) ? "Repos of alpha." : "Repos of the chosen projects.",
  );
  await expect(menu.locator("label.px-check")).toHaveText(["repo-a1", "repo-a2"]);
  await row(menu, "repo-a1").click();
  await menu.getByRole("button", { name: "Done" }).click();
  if (isMobile(page)) await closeSheet(page);
  await expectShown(
    page,
    count((e) => e.repo === "repo-a1"),
  );

  await pick(page, "Project", ["alpha", "beta"]);
  await expectShown(
    page,
    count((e) => e.project === "beta"),
  );
  const repo = await openDim(page, "Repo");
  await expect(repo.getByRole("checkbox", { checked: true })).toHaveCount(0);
  await expect(repo.locator("label.px-check")).toHaveText(["repo-b1", "repo-b2"]);
});

test("No match shows the empty state and Clear filters restores the board", async ({
  fake,
  page,
}) => {
  await ready(page, fake);
  await page.getByRole("textbox", { name: "Search items" }).fill("zzz");
  const empty = page.locator(".px-empty");
  await expect(empty.getByRole("heading", { name: "No items match" })).toBeVisible();
  await expect(empty).toContainText(`1 filter hides all ${TOTAL} items.`);
  await empty.getByRole("button", { name: "Clear filters" }).click();
  await expect(page.getByRole("textbox", { name: "Search items" })).toHaveValue("");
  await expect(page.locator(".px-card").first()).toBeVisible();
  await expectShown(page, TOTAL);
});

test("filters persist across reload", async ({ fake, page }) => {
  await ready(page, fake);
  await pickType(page, "Spec");
  await page.getByRole("textbox", { name: "Search items" }).fill("item");
  await page.reload();
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  expect(
    JSON.parse((await page.evaluate(() => localStorage.getItem("pernix.board.filters"))) ?? ""),
  ).toEqual({
    v: 1,
    projects: [],
    repos: [],
    mine: false,
    types: ["spec"],
    flags: [],
    text: "item",
  });
  await expect(page.getByRole("textbox", { name: "Search items" })).toHaveValue("item");
  await expectShown(
    page,
    count((e) => e.type === "spec"),
  );
});

test("/ focuses search on desktop", async ({ fake, page }) => {
  test.skip(isMobile(page), "keyboard shortcut is desktop only");
  await ready(page, fake);
  const search = page.getByRole("textbox", { name: "Search items" });
  await expect(search).not.toBeFocused();
  await page.keyboard.press("/");
  await expect(search).toBeFocused();
  await expect(search).toHaveValue("");
  await page.keyboard.type("/1");
  await expect(search).toHaveValue("/1");
});

test("mobile filter sheet: badge, Reset filters keeps search, Show n items", async ({
  fake,
  page,
}) => {
  test.skip(!isMobile(page), "mobile sheet only");
  await ready(page, fake);
  await page.getByRole("textbox", { name: "Search items" }).fill("item");
  await pick(page, "Project", ["alpha"]);
  await mine(page);
  const opener = page.getByRole("button", { name: /^Filters/ });
  await expect(opener.locator(".px-badge")).toHaveText("2");
  const sheet = await openSheet(page);
  await expect(sheet.getByRole("switch", { name: "Mine" })).toHaveAttribute("aria-checked", "true");
  await sheet.getByRole("button", { name: "Reset filters" }).click();
  await expect(sheet.getByRole("switch", { name: "Mine" })).toHaveAttribute(
    "aria-checked",
    "false",
  );
  await expect(sheet.getByRole("button", { name: `Show ${TOTAL} items` })).toBeVisible();
  await closeSheet(page);
  await expect(page.getByRole("textbox", { name: "Search items" })).toHaveValue("item");
  await expect(page.locator(".px-fb-applied")).toHaveCount(0);
});

test("mobile select sheet swaps in place of Filters and Done swaps back", async ({
  fake,
  page,
}) => {
  test.skip(!isMobile(page), "mobile sheet only");
  await ready(page, fake);
  await openSheet(page);
  const menu = await openDim(page, "Project");
  await expect(page.getByRole("dialog")).toHaveCount(1);
  await expect(filtersSheet(page)).toHaveCount(0);
  await expect(menu.getByRole("button", { name: "Clear" })).toBeVisible();
  await menu.getByRole("button", { name: "Done" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(1);
  await expect(filtersSheet(page)).toBeVisible();
});

test("an applied chip clears its dimension", async ({ fake, page }) => {
  await ready(page, fake);
  await pick(page, "Project", ["alpha"]);
  await pick(page, "Flag", ["Blocked", "Paused"]);
  await page.getByRole("button", { name: "Clear Project" }).click();
  await expectShown(
    page,
    count((e) => e.flags.some((f) => ["blocked", "paused"].includes(f.kind))),
  );
  await page.getByRole("button", { name: "Clear Flag" }).click();
  await expectShown(page, TOTAL);
  await expect(page.getByRole("button", { name: /^Clear (Project|Flag)$/ })).toHaveCount(0);
});
