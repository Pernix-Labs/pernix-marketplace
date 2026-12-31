import type { Page } from "@playwright/test";
import type { ItemView } from "../src/api";
import { ASSIGN, boardOf, NEEDS_NOW, needsBoard } from "./fake/fixtures";
import { expect, test } from "./test";

async function ready(page: Page, fake: { issueToken(): string }, path = "/board") {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

test("an id copies exactly the id, the button shows a checkmark and is disabled, and the click stays on the board", async ({
  fake,
  page,
}) => {
  const b = boardOf(3);
  fake.setBoard(b);
  await ready(page, fake);
  const id = b.entries[0].id;
  const card = page.locator(`.px-card[data-id="${id}"]`);
  const copy = card.getByRole("button", { name: `Copy ${id}` });
  await copy.click();
  await expect(copy).toHaveAttribute("aria-disabled", "true");
  await expect(copy).toHaveClass(/px-copy--done/);
  await expect(copy).toBeFocused();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(id);
  expect(new URL(page.url()).pathname).toBe("/board");
  await expect(copy).not.toHaveAttribute("aria-disabled", "true", { timeout: 5000 });
});

test("no button sits inside a link or a button on the board", async ({ fake, page }) => {
  fake.setBoard(boardOf(6));
  await ready(page, fake);
  await expect(page.locator(".px-card__link").first()).toBeVisible();
  expect(await page.locator("a button, button button, a a").count()).toBe(0);
});

test("the copy button keeps its space; it shows on hover and always on touch, with a 24 px target there", async ({
  fake,
  page,
}) => {
  const b = boardOf(3);
  fake.setBoard(b);
  await ready(page, fake);
  const copy = page.locator(".px-card").first().locator(".px-copy");
  await expect(copy).toHaveCount(1);
  const touch = await page.evaluate(() => matchMedia("(hover: none), (pointer: coarse)").matches);
  if (touch) {
    await expect(copy).toHaveCSS("opacity", "1");
    const box = await copy.boundingBox();
    expect(Math.min(box?.width ?? 0, box?.height ?? 0)).toBeGreaterThanOrEqual(24);
  } else {
    await expect(copy).toHaveCSS("opacity", "0");
    await page.locator(".px-card").first().hover();
    await expect(copy).toHaveCSS("opacity", "1");
  }
});

test("F7: on the Needs list the id is a link to its item and the copy button sits beside the link", async ({
  fake,
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  fake.setBoard(needsBoard);
  await page.clock.setFixedTime(NEEDS_NOW);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/needs-you");
  await expect(page.getByRole("heading", { level: 1, name: "Needs you" })).toBeVisible();
  const link = page.locator(".px-needs__li a.px-needs__idlink").first();
  const id = (await link.textContent()) ?? "";
  expect(id).toMatch(/^it_/);
  await expect(link).toHaveAttribute("href", new RegExp(`^/items/${id}(/|$)`));
  await expect(
    page
      .locator(".px-needs__li")
      .first()
      .getByRole("button", { name: `Copy ${id}` }),
  ).toBeVisible();
  expect(await page.locator(".px-needs__li a button, .px-needs__li button a").count()).toBe(0);
});

test("F4: an id in a sentence sits on the baseline of the words around it", async ({
  fake,
  page,
}) => {
  // Replaced by an item the board does not know: the notice names its id inside its sentence.
  const v: ItemView = {
    ...ASSIGN.working,
    status: "abandoned",
    outcome: { superseded: "it_4e1b9c0a11" },
    flags: [],
  };
  fake.setItem(v);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${v.id}`);
  // First: the id in the title sentence. The action "Open it_…" has a second one.
  const id = page.locator(".px-banner .px-copyable").first();
  await expect(id).toContainText("4e1b9c0");
  // Same font on both sides, so equal text boxes mean equal baselines.
  const [word, inside] = await id.evaluate((el) =>
    [el.previousSibling, el.firstChild].map((n) => {
      const r = document.createRange();
      r.selectNodeContents(n as Node);
      return r.getBoundingClientRect().bottom;
    }),
  );
  expect(inside).toBeCloseTo(word, 1);
});

test("a copy button that scrolls under the form's sticky footer stays under it", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(!isMobile, "the footer is the mobile layout");
  const v: ItemView = {
    ...ASSIGN.ready,
    deps: [{ target: "it_0000000002", until: "start", addedAt: 1 }],
  };
  fake.setItem(v);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${v.id}/edit`);
  const copy = page.getByRole("button", { name: "Copy it_0000000002" }).first();
  await expect(copy).toBeVisible();
  const top = await copy.evaluate((el) => {
    const mid = (x: Element) => {
      const r = x.getBoundingClientRect();
      return r.top + r.height / 2;
    };
    const footer = document.querySelector(".px-form__footer") as Element;
    window.scrollTo(0, 0);
    window.scrollBy({ top: mid(el) - mid(footer), behavior: "instant" });
    const r = el.getBoundingClientRect();
    const at = document.elementFromPoint(r.left + r.width / 2, mid(el));
    return { gap: Math.abs(mid(el) - mid(footer)), inFooter: footer.contains(at) };
  });
  expect(top.gap).toBeLessThan(5);
  expect(top.inFooter).toBe(true);
});
