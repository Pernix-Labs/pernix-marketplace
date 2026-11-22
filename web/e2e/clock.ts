import type { Page } from "@playwright/test";
import type { Fake } from "./fake/server";

/** DS12: move the page clock in <= 10 s steps with a keepalive before each, so the 35 s watchdog never fires. */
export async function advance(page: Page, fake: Fake, ms: number) {
  for (let left = ms, step = 0; left > 0; left -= step) {
    await fake.keepalive();
    step = Math.min(10_000, left);
    await page.clock.runFor(step);
  }
}
