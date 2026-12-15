import type { Page } from "@playwright/test";
import type { BoardEntry, Status } from "../src/api";
import { boardOf, itemOf, movesFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

async function setup(page: Page, fake: Fake, from: Status) {
  const b = boardOf(24);
  const e = b.entries.find((x) => x.status === from) as BoardEntry;
  const other = b.entries.find((x) => x.id !== e.id) as BoardEntry;
  fake.setBoard(b);
  fake.setItem(itemOf(e, { moves: movesFor(from, "superseded-by") }));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  return { e, other };
}

/** Abandoned in the open Move to list (a drop has none), then the dialog to its end. */
async function abandon(page: Page, fake: Fake, id: string, other: string, list = true) {
  if (list) await page.getByRole("menuitemradio", { name: /^Abandoned/ }).click();
  const dialog = page.getByRole("dialog", { name: `Abandon ${id}?` });
  const primary = dialog.getByRole("button", { name: "Abandon item" });
  await expect(primary).toBeDisabled();
  await dialog.getByLabel("Reason").fill("No longer needed");
  await dialog.getByLabel("Superseded by (optional)").selectOption(other);
  await primary.click();
  await expect(dialog).toHaveCount(0);
  await expect
    .poll(() => fake.commands().map((c) => c.body))
    .toEqual([
      {
        kind: "move",
        to: "abandoned",
        reason: "No longer needed",
        quote: null,
        supersededBy: other,
        pr: null,
      },
    ]);
}

for (const from of ["draft", "planned"] as const) {
  test(`${from}: abandon from the item page`, async ({ fake, page }) => {
    const { e, other } = await setup(page, fake, from);
    await page.goto(`/items/${e.id}`);
    await expect(page.locator("main h1")).toHaveText(e.title);
    await page.locator(".px-ihead__actions").getByRole("button", { name: "Move to…" }).click();
    await abandon(page, fake, e.id, other.id);
  });

  test(`${from}: abandon from the board card`, async ({ fake, page, isMobile }) => {
    const { e, other } = await setup(page, fake, from);
    await page.goto(`/board?status=${from}`);
    await expect.poll(() => fake.streams()).toBe(1);
    const card = page.locator(`.px-col .px-card[data-id="${e.id}"]`);
    if (isMobile) {
      const box = await card.boundingBox();
      if (!box) throw new Error("no box");
      await page.mouse.move(box.x + 20, box.y + 20);
      await page.mouse.down();
      await expect(page.getByRole("dialog", { name: "Move to…" })).toBeVisible();
      await page.mouse.up();
    } else await card.locator(".px-card__link").press("m");
    await abandon(page, fake, e.id, other.id);
  });

  test(`${from}: abandon by a drag on the board`, async ({ fake, page, isMobile }) => {
    test.skip(isMobile, "drag is desktop only");
    const { e, other } = await setup(page, fake, from);
    await page.goto("/board");
    await expect.poll(() => fake.streams()).toBe(1);
    const card = await page.locator(`.px-col .px-card[data-id="${e.id}"]`).boundingBox();
    if (!card) throw new Error("no box");
    const y = card.y + 20;
    await page.mouse.move(card.x + 20, y);
    await page.mouse.down();
    await page.mouse.move(card.x + 30, y + 10, { steps: 2 });
    await expect(page.locator(".px-card--ghost")).toHaveCount(1);
    // The board reads its columns again on the scroll event, so the drop must come after it.
    await page.locator(".px-board__cols").evaluate(
      (el) =>
        new Promise<void>((done) => {
          el.addEventListener("scroll", () => done(), { once: true });
          el.scrollTo({ left: el.scrollWidth, behavior: "instant" });
        }),
    );
    const abandoned = page.locator('.px-col[data-status="abandoned"]');
    const box = await abandoned.boundingBox();
    if (!box) throw new Error("no box");
    await page.mouse.move(box.x + box.width / 2, y, { steps: 4 });
    await expect(abandoned.locator(".px-col__drop")).toHaveText("Drop to move to Abandoned");
    await page.mouse.up();
    await abandon(page, fake, e.id, other.id, false);
  });
}
