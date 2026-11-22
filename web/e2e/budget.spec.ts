import { advance } from "./clock";
import { collectErrors, expect, test } from "./test";

test.skip(({ isMobile }) => isMobile, "budgets are measured on desktop only");

test("first render: median pernix:ready of 5 cold loads <= 1500 ms", async ({ fake, browser }) => {
  const times: number[] = [];
  for (let i = 0; i < 5; i++) {
    const context = await browser.newContext({ baseURL: fake.url });
    await context.request.post("/api/session", { data: { token: fake.issueToken() } });
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await page.goto("/board");
    const t = await page.evaluate(
      () =>
        new Promise<number>((done) => {
          const read = () => performance.getEntriesByName("pernix:ready")[0]?.startTime;
          const poll = () => (read() === undefined ? setTimeout(poll, 10) : done(read() as number));
          poll();
        }),
    );
    expect(errors).toEqual([]);
    times.push(t);
    await context.close();
  }
  const median = [...times].sort((a, b) => a - b)[2];
  console.log(
    `first render pernix:ready median ${median.toFixed(1)} ms (${times.map((t) => t.toFixed(1)).join(", ")})`,
  );
  expect(median).toBeLessThanOrEqual(1500);
});

test("idle: no requests and one stream over 120 s", async ({ fake, page }) => {
  await page.clock.install();
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  // becomeReady asks /api/system once for the login.
  await expect.poll(() => fake.requests).toContain("GET /api/system");
  const before = [...fake.requests];
  await advance(page, fake, 120_000);
  expect(fake.requests).toEqual(before);
  expect(fake.streams()).toBe(1);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
});
