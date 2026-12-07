import type { Page } from "@playwright/test";
import { AT, docBody, HANDLE, SPEC } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

// R5 / design C12: a ghost "+" at the far right of the last selected line replaces the Selection bar.
const DESIGN = `/items/${SPEC}/attachments/${AT.design}`;
const rows = (page: Page) => page.locator(".px-annotate__row");
const plus = (page: Page) => page.locator('button[aria-label^="Add note on"]');
const line = (page: Page, n: number) =>
  page.getByRole("button", { name: `Line ${n}`, exact: true });

async function open(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(DESIGN);
  await expect(rows(page)).toHaveCount(4);
}

test("drag-select: one + centred on the last line at the doc's right edge, Escape hides it", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "pointer drag is desktop");
  await open(page, fake);
  const from = await rows(page).nth(1).locator(".px-annotate__block").boundingBox();
  const last = rows(page).nth(2).locator(".px-annotate__block");
  const to = await last.boundingBox();
  if (!from || !to) throw new Error("no block boxes");
  await page.mouse.move(from.x + 4, from.y + 6);
  await page.mouse.down();
  await page.mouse.move(to.x + 20, to.y + to.height - 6, { steps: 5 });
  await page.mouse.up();
  await expect(plus(page)).toHaveCount(1);
  await expect(plus(page)).toHaveAccessibleName("Add note on lines 3–8");
  await expect(page.locator(".px-selbar")).toHaveCount(0);
  const b = await plus(page).boundingBox();
  const doc = await page.locator(".px-annotate__doc").boundingBox();
  if (!b || !doc) throw new Error("no boxes");
  expect(b).toMatchObject({ width: 24, height: 24 });
  expect(b.x + b.width).toBeCloseTo(doc.x + doc.width, 0);
  // The last client rect of the selection is a line inside the last block.
  const mid = b.y + b.height / 2;
  expect(mid).toBeGreaterThan(to.y);
  expect(mid).toBeLessThan(to.y + to.height);
  await page.keyboard.press("Escape");
  await expect(plus(page)).toHaveCount(0);

  // A click on plain text elsewhere in the doc collapses the selection and hides "+".
  await page.mouse.move(from.x + 4, from.y + 6);
  await page.mouse.down();
  await page.mouse.move(to.x + 20, to.y + to.height - 6, { steps: 5 });
  await page.mouse.up();
  await expect(plus(page)).toHaveCount(1);
  const other = await rows(page).nth(3).locator(".px-annotate__block").boundingBox();
  if (!other) throw new Error("no block box");
  await page.mouse.click(other.x + 4, other.y + 6);
  await expect(plus(page)).toHaveCount(0);

  // R5.4: an arrow key that collapses the selection hides "+". Chromium keeps a non-editable selection on a plain
  // arrow (Firefox, Safari and caret browsing collapse it), so the collapse is made here and the key settles it.
  await page.mouse.move(from.x + 4, from.y + 6);
  await page.mouse.down();
  await page.mouse.move(to.x + 20, to.y + to.height - 6, { steps: 5 });
  await page.mouse.up();
  await expect(plus(page)).toHaveCount(1);
  await page.keyboard.press("Shift+ArrowRight");
  await expect(plus(page)).toHaveCount(1);
  await page.evaluate(() => getSelection()?.collapseToEnd());
  await page.keyboard.press("ArrowRight");
  await expect(plus(page)).toHaveCount(0);

  // selectionchange is async: a keyup that lands before it (the CI order) still settles the collapse.
  await page.mouse.move(from.x + 4, from.y + 6);
  await page.mouse.down();
  await page.mouse.move(to.x + 20, to.y + to.height - 6, { steps: 5 });
  await page.mouse.up();
  await expect(plus(page)).toHaveCount(1);
  await page.evaluate(() => {
    getSelection()?.collapseToEnd();
    document.body.dispatchEvent(new KeyboardEvent("keyup", { key: "ArrowRight", bubbles: true }));
  });
  await expect(plus(page)).toHaveCount(0);
});

test("touch: a tap elsewhere collapses the selection and hides +", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(!isMobile, "touch is the mobile project");
  await page.setViewportSize({ width: 375, height: 800 });
  await open(page, fake);
  // Playwright cannot long-press to select: select lines 3-8 and end the touch the way a long-press does.
  await page.evaluate(() => {
    const b = [...document.querySelectorAll(".px-annotate__row .px-annotate__block")];
    const s = getSelection();
    s?.setBaseAndExtent(b[1], 0, b[2], b[2].childNodes.length);
    b[2].dispatchEvent(new TouchEvent("touchend", { bubbles: true }));
  });
  await expect(plus(page)).toHaveAccessibleName("Add note on lines 3–8");
  await rows(page).nth(3).locator(".px-annotate__block").tap();
  await expect(plus(page)).toHaveCount(0);
});

test("gutter: + moves with the range, Tab from the range reaches it, it opens the editor", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "keyboard-only annotate is desktop only");
  await open(page, fake);
  await line(page, 3).focus();
  await page.keyboard.press("Enter");
  await expect(plus(page)).toHaveAccessibleName("Add note on line 3");
  const y3 = (await plus(page).boundingBox())?.y ?? 0;
  await page.keyboard.press("Shift+ArrowDown");
  await expect(plus(page)).toHaveAccessibleName("Add note on lines 3–4");
  await expect.poll(async () => (await plus(page).boundingBox())?.y ?? 0).toBeGreaterThan(y3);
  for (let i = 0; i < 20; i++) {
    if (await plus(page).evaluate((el) => el === document.activeElement)) break;
    await page.keyboard.press("Tab");
  }
  await expect(plus(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("textbox", { name: "Note" })).toBeFocused();
});

test("375 px: + is a 44 px target", async ({ fake, page }) => {
  await page.setViewportSize({ width: 375, height: 800 });
  await open(page, fake);
  await line(page, 3).click();
  await expect(plus(page)).toBeVisible();
  expect(await plus(page).boundingBox()).toMatchObject({ width: 44, height: 44 });
});

test("a click on a handle button in a block starts no selection and shows no +", async ({
  fake,
  page,
}) => {
  const html = docBody("Design").replace("First paragraph", `Ran in <code>${HANDLE}</code> first`);
  fake.setRendered(SPEC, AT.design, { html, lines: 12 });
  await open(page, fake);
  const link = rows(page).getByRole("button", { name: `Focus terminal ${HANDLE}`, exact: true });
  await expect(link).toHaveCount(1);
  await link.click();
  await expect
    .poll(() => fake.mutations().filter((m) => m.path === "/api/terminal/focus").length)
    .toBe(1);
  await expect(plus(page)).toHaveCount(0);
  expect(await page.evaluate(() => getSelection()?.toString() ?? "")).toBe("");
  await link.dblclick();
  await expect(plus(page)).toHaveCount(0);
  expect(await page.evaluate(() => getSelection()?.toString() ?? "")).toBe("");
});
