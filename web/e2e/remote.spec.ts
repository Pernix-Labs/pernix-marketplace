import { fileURLToPath } from "node:url";
import type { Page } from "@playwright/test";
import { NEEDS, needsBoard } from "./fake/fixtures";
import { startFake } from "./fake/server";
import { expect, test as shared } from "./test";

// The fake is the proxy, so Host, Origin and cookies are the added address's on a loopback socket.
const ADDR = "100.101.102.103";
const dist = fileURLToPath(new URL("../dist", import.meta.url));

const test = shared.extend({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  fake: async ({}, use) => {
    const fake = await startFake({ dist, added: [ADDR] });
    await use(fake);
    await fake.close();
  },
  baseURL: async ({ fake }, use) => use(fake.addedUrl(ADDR)),
  proxy: async ({ fake }, use) => use({ server: fake.proxy }),
});

// Chromium on Windows needs a launch proxy before any context may set its own.
test.use({
  viewport: { width: 390, height: 844 },
  launchOptions: { proxy: { server: "per-context" } },
});
test.skip(({ isMobile }) => !isMobile, "phone only");

async function fits(page: Page) {
  const [scroll, inner] = await page.evaluate(() => [
    document.documentElement.scrollWidth,
    window.innerWidth,
  ]);
  expect(scroll, `scrollWidth of ${new URL(page.url()).pathname}`).toBeLessThanOrEqual(inner);
}

test("open link lands a remote session; main screens fit and work (R8.1, R8.2)", async ({
  fake,
  page,
}) => {
  const base = fake.addedUrl(ADDR);
  await page.goto(`/open#t=${fake.issueToken()}`);
  await expect(page).toHaveURL(`${base}/board`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await expect(page.locator(".px-card").first()).toBeVisible();
  await fits(page);
  const cookies = await page.context().cookies(base);
  expect(cookies.map((c) => c.name)).toEqual(["pernix_session_4417"]);

  await page.locator(".px-card").first().click();
  await expect(page).toHaveURL(/\/items\/[^/]+$/);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await fits(page);

  fake.setBoard(needsBoard);
  await page.goto("/needs-you");
  await expect(page.getByRole("heading", { level: 1, name: "Needs you" })).toBeVisible();
  await fits(page);
  await page.getByRole("button", { name: "Approve 3 merges" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Approve 3 merges" }).click();
  await expect
    .poll(() =>
      fake
        .commands()
        .filter((c) => c.body?.kind === "grant-merge")
        .map((c) => c.item),
    )
    .toEqual(NEEDS.merges);

  await page.goto("/settings");
  const card = page.getByRole("region", { name: "Network access", exact: true });
  await expect(card).toContainText("Change network access from the computer running Pernix.");
  await expect(card.getByRole("button")).toHaveCount(0);
  await fits(page);
});
