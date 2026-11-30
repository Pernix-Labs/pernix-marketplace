import { expect, type Page } from "@playwright/test";
import type { Fake } from "./fake/server";

const reads = (page: Page) =>
  page.evaluate(() => (window as unknown as { pxReads: number }).pxReads);

/** DS12: move the page clock in <= 10 s steps, each after the page has read a keepalive, so the 35 s watchdog never fires. */
export async function advance(page: Page, fake: Fake, ms: number) {
  for (let left = ms, step = 0; left > 0; left -= step) {
    const before = await reads(page);
    await fake.keepalive();
    await expect
      .poll(async () => fake.streams() === 0 || (await reads(page)) > before, { intervals: [10] })
      .toBe(true);
    step = Math.min(10_000, left);
    await page.clock.runFor(step);
  }
}
