import { expect, type Page } from "@playwright/test";
import type { SystemStatus } from "../src/api";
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

/** Lands `s` by one poll of /api/system. The page arms its 5 s timer only when a read ends, so step the clock only while no read is open, and return only then: no read of this helper outlives it. */
export async function land(page: Page, fake: Fake, s: SystemStatus) {
  fake.setSystem(s);
  // Without collectErrors the counter is missing, and a missing counter must not read as no read open.
  expect(
    await page.evaluate(() => typeof (window as unknown as { pxSystemOpen: unknown }).pxSystemOpen),
  ).toBe("number");
  const replies = () => fake.replies("GET /api/system");
  const before = replies();
  await expect
    .poll(
      async () => {
        const open = await page.evaluate(
          () => (window as unknown as { pxSystemOpen: number }).pxSystemOpen,
        );
        if (open > 0) return false;
        if (replies() > before) return true;
        await advance(page, fake, 5_000);
        return false;
      },
      { intervals: [10] },
    )
    .toBe(true);
}

let barriers = 0;

/** Waits until the fake has received a barrier request: every request the page issued before it is already on the wire. */
export async function settled(page: Page, fake: Fake) {
  const url = `/healthz?settled=${++barriers}`;
  // A down fake drops the socket after logging the request, so a failed fetch still counts.
  await page.evaluate(
    (u) =>
      fetch(u).then(
        () => {},
        () => {},
      ),
    url,
  );
  await expect.poll(() => fake.requests.includes(`GET ${url}`), { intervals: [10] }).toBe(true);
}
