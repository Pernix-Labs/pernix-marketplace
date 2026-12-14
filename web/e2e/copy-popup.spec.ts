import type { Page } from "@playwright/test";
import { SPEC } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const BASE = `/items/${SPEC}/docs`;

async function signIn(page: Page, fake: Fake, path: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

// The clock stays paused: the 3 s hold and the announcement's next tick run only when the test advances time.
test("a copy inside the Approve dialog: copies the id, announces it, keeps focus, Escape closes the dialog during the hold", async ({
  fake,
  page,
}) => {
  await page.clock.install();
  await signIn(page, fake, `${BASE}?doc=design`);
  const approve = page.getByRole("button", { name: "Approve", exact: true });
  await expect(approve).toBeVisible();
  await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1_000);
  await approve.click();
  const confirm = page.getByRole("dialog", { name: "Approve Design?" });
  await expect(confirm).toBeVisible();
  const copy = confirm.getByRole("button", { name: /^Copy / });
  const full = ((await copy.getAttribute("aria-label")) ?? "").replace(/^Copy /, "");
  expect(full).toMatch(/^sha256:/);
  await copy.click();
  await page.clock.runFor(50);
  await expect(page.locator("[data-copy-live]")).toHaveText("Copied");
  await expect(copy).toBeFocused();
  await expect(copy).toHaveAttribute("aria-disabled", "true");
  await expect(confirm).toBeVisible();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(full);
  await page.keyboard.press("Escape");
  await expect(confirm).toHaveCount(0);
  await expect(page.getByRole("region", { name: "Docs" })).toBeVisible();
});
