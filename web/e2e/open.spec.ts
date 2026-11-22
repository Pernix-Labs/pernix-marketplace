import { expect, test } from "./test";

const connected = ".px-conn--connected";

test("open succeeds with real timers, scrubs the token, lands on /board", async ({
  fake,
  page,
}) => {
  const token = fake.issueToken();
  await page.goto(`/open#t=${token}`);
  await expect(page).toHaveURL(`${fake.url}/board`);
  await expect(page.locator(connected)).toBeVisible();
  expect(await page.evaluate(() => location.hash)).toBe("");
  expect(fake.requests).toContain("POST /api/session");
});

test("used link shows Link no longer works", async ({ fake, page }) => {
  const token = fake.issueToken();
  await page.request.post("/api/session", { data: { token } });
  await page.goto(`/open#t=${token}`);
  await expect(page.getByText("This link no longer works")).toBeVisible();
  await expect(page).toHaveURL(`${fake.url}/open`);
});

test("no token: Link no longer works without any request", async ({ fake, page }) => {
  await page.goto("/open");
  await expect(page.getByText("This link no longer works")).toBeVisible();
  expect(fake.requests).toEqual([]);
});

test("unreachable on first open, then recovers with the same token", async ({ fake, page }) => {
  await page.clock.install();
  fake.down(true);
  const token = fake.issueToken();
  await page.goto(`/open#t=${token}`);
  await expect(page.getByRole("heading", { name: "Can't reach pernixd" })).toBeVisible();
  await expect(page.getByText(/Retrying in \d s/)).toBeVisible();
  expect(page.url()).not.toContain(token);
  fake.down(false);
  await page.clock.runFor(5_000);
  await expect(page).toHaveURL(`${fake.url}/board`);
  await expect(page.locator(connected)).toBeVisible();
  // The fake issued only this token; it is now spent, so the recovery used it.
  expect((await page.request.post("/api/session", { data: { token } })).status()).toBe(401);
});
