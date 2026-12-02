import { execFileSync } from "node:child_process";
import { test as base, expect, type Page } from "@playwright/test";
import { collectErrors } from "../e2e/test";

function env(name: string): string {
  const v = process.env[name];
  if (!v) throw new Error(`${name} unset: run through playwright.daemon.config.ts`);
  return v;
}

export const ui = () => env("PERNIX_UI");
export const item = () => env("PERNIX_ITEM");

/** A fresh one-time open URL minted by the real `pernix open` over the CLI socket. */
export function openUrl(data = env("PERNIX_DATA")): string {
  const out = execFileSync(env("PERNIX_CLI"), ["--data-dir", data, "open", "--no-browser"], {
    timeout: 15_000,
    encoding: "utf8",
  });
  return out.trim();
}

/** Opens a minted URL and waits for the board with the event stream up. */
export async function signIn(page: Page): Promise<void> {
  await page.goto(openUrl());
  await expect(page).toHaveURL(`${ui()}/board`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

export const test = base.extend({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  baseURL: async ({}, use) => use(ui()),
  page: async ({ page }, use) => {
    const errors = await collectErrors(page);
    await use(page);
    expect(errors, "console errors, page errors or CSP violations").toEqual([]);
  },
});

export { expect };
