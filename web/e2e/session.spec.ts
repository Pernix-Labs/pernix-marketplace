import { collectErrors, expect, test } from "./test";

const connected = ".px-conn--connected";
const DV1 =
  "This browser session has ended. Your items are safe. Run pernix open in a terminal to continue.";

test("session ended: Dialog/Sheet with DV1 text, Escape closes, page stays read-only", async ({
  fake,
  page,
}, info) => {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(connected)).toBeVisible();
  fake.endSessions();
  const dialog = page.getByRole("dialog", { name: "Your session ended" });
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveClass(info.project.name === "mobile" ? /px-sheet/ : /px-dialog/);
  await expect(dialog).toContainText(DV1);
  await expect(dialog.locator(".px-dialog__summary code")).toHaveText("pernix open");
  await expect(dialog.getByRole("button", { name: "Copy pernix open" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(page.locator("main h1")).toHaveText("Board");
  await expect(page.getByRole("button", { name: "New item" })).toBeDisabled();
});

test("new session from a second page recovers the first without reload", async ({
  fake,
  page,
  context,
}) => {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(connected)).toBeVisible();
  await page.evaluate(() => {
    (window as unknown as { px: number }).px = 1;
  });
  fake.endSessions();
  const dialog = page.getByRole("dialog", { name: "Your session ended" });
  await expect(dialog).toBeVisible();

  const second = await context.newPage();
  const errors = await collectErrors(second);
  await second.goto(`/open#t=${fake.issueToken()}`);
  await expect(second.locator(connected)).toBeVisible();

  await expect(page.locator(connected)).toBeVisible({ timeout: 10_000 });
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole("button", { name: "New item" })).toBeEnabled();
  expect(await page.evaluate(() => (window as unknown as { px?: number }).px)).toBe(1);
  expect(errors).toEqual([]);
});

test("session ended with no data: card, no dialog", async ({ page }) => {
  await page.goto("/board");
  const card = page.locator("main");
  await expect(card.getByRole("heading", { name: "Your session ended" })).toBeVisible();
  await expect(card).toContainText(DV1);
  await expect(card.getByRole("button", { name: "Copy pernix open" })).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});
