import type { Page } from "@playwright/test";
import { startHost } from "./setup";
import { expect, item, openUrl, signIn, test, ui } from "./test";

const api = (path: string) => (r: { url(): string }) => new URL(r.url()).pathname === path;

/** A full load of `go()`: the stream and the board read it starts both answer 200. */
async function load(page: Page, go: () => Promise<unknown>): Promise<void> {
  const events = page.waitForResponse(api("/api/events"));
  const board = page.waitForResponse(api("/api/board"));
  await go();
  expect((await events).status()).toBe(200);
  expect((await board).status()).toBe(200);
}

/** Moves through the root pages in-app, then loads and reloads deep links. */
async function walk(page: Page): Promise<void> {
  const nav = page.getByRole("navigation", { name: "Main" });
  for (const [name, title] of [
    ["Needs you", "Needs you"],
    ["Projects", "Projects"],
    ["System", "System"],
    ["Board", "Board"],
  ]) {
    await nav.getByRole("link", { name, exact: true }).click();
    await expect(page).toHaveTitle(`${title} · Pernix`);
  }
  // Settings lives in the account menu, on desktop and in the mobile header.
  await page.getByRole("button", { name: "Account menu" }).click();
  await page
    .getByRole("menu", { name: "Account menu" })
    .getByRole("menuitem", { name: "Settings" })
    .click();
  await expect(page).toHaveTitle("Settings · Pernix");
  const paths = [`/items/${item()}`, `/items/${item()}/threads`, "/system", "/settings", "/board"];
  for (const path of paths) {
    await load(page, () => page.goto(path));
    await load(page, () => page.reload());
  }
}

// Browsers share cookies across ports: another 127.0.0.1 daemon's open must not end this session.
test("session survives navigation, reloads and another daemon's open", async ({ page }) => {
  const denied: string[] = [];
  page.on("response", (r) => {
    if (r.status() === 401) denied.push(`${r.request().method()} ${r.url()}`);
  });
  await signIn(page);
  await walk(page);

  const other = await startHost(["7"]);
  try {
    const tab = await page.context().newPage();
    await tab.goto(openUrl(other.data));
    await expect(tab).toHaveURL(`${other.ui}/board`);
    await tab.close();
  } finally {
    await other.stop();
  }

  await load(page, () => page.reload());
  await expect(page).toHaveURL(`${ui()}/board`);
  await walk(page);
  await expect(page.getByText("Your session ended")).toHaveCount(0);
  expect(denied).toEqual([]);
});
