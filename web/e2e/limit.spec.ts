import type { Page } from "@playwright/test";
import { ruleError, SYS_NOW, systemHealthy } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend<{ allowed: RegExp[] }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  allowed: async ({}, use) => use([]),
  page: async ({ context, allowed }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => !allowed.some((x) => x.test(e))),
      "console errors, page errors or CSP violations",
    ).toEqual([]);
  },
});

const ERROR = "Enter a whole number from 1 to 99.";

async function open(page: Page, fake: Fake) {
  fake.setSystem(systemHealthy);
  await page.clock.setFixedTime(SYS_NOW);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/settings");
  await expect(count(page)).toHaveText("3 of 5 items");
  await expect(page.locator(".px-conn--connected").first()).toBeAttached();
}

const card = (page: Page) => page.getByRole("region", { name: "In-progress item limit" });
const count = (page: Page) => card(page).locator("dd");
const field = (page: Page) => card(page).getByRole("textbox", { name: "Limit" });
const set = (page: Page) => card(page).getByRole("button", { name: "Set limit" });
const dialog = (page: Page) => page.getByRole("dialog");
const puts = (fake: Fake) => fake.mutations().filter((m) => m.path === "/api/limit");

test("field: numeric input, helper, range errors keep Set limit off (R7.2, CL15, CL17)", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await expect(field(page)).toHaveValue("5");
  await expect(field(page)).toHaveAttribute("inputmode", "numeric");
  await expect(card(page)).toContainText(
    "1 to 99. The foreman starts items only while fewer are in progress.",
  );
  await expect(set(page)).toBeDisabled(); // unchanged
  for (const v of ["0", "100", "1.5", "", "-3", "a"]) {
    await field(page).fill(v);
    await expect(card(page)).toContainText(ERROR);
    await expect(set(page)).toBeDisabled();
  }
  for (const v of ["1", "99", "07"]) {
    await field(page).fill(v);
    await expect(card(page)).not.toContainText(ERROR);
    await expect(set(page)).toBeEnabled();
  }
  expect(puts(fake)).toEqual([]);
});

test("D10: no PUT before confirm, old value until the 200, then the returned view", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await field(page).fill("7");
  await set(page).click();
  await expect(dialog(page)).toContainText("Set the in-progress item limit to 7?");
  await expect(dialog(page)).toContainText(
    "The foreman starts new items only while fewer than 7 are in progress. Items already in progress keep running.",
  );
  expect(puts(fake)).toEqual([]);
  await dialog(page).getByRole("button", { name: "Cancel" }).click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(set(page)).toBeFocused();
  expect(puts(fake)).toEqual([]);

  await set(page).click();
  const release = fake.hold("/api/limit");
  await dialog(page).getByRole("button", { name: "Set limit" }).click();
  await expect(dialog(page).getByRole("button", { name: "Setting…" })).toBeDisabled();
  await expect(count(page)).toHaveText("3 of 5 items");
  release();
  await expect(dialog(page)).toHaveCount(0);
  await expect(count(page)).toHaveText("3 of 7 items");
  await expect(page.locator(".px-toasts")).toContainText("In-progress item limit set to 7.");
  expect(puts(fake)).toEqual([
    { method: "PUT", path: "/api/limit", key: expect.any(String), body: { inProgressLimit: 7 } },
  ]);
});

test("review 2 F3: a dropped reply retries once with the same key", async ({ fake, page }) => {
  await open(page, fake);
  await field(page).fill("7");
  await set(page).click();
  fake.dropNext("PUT /api/limit");
  await dialog(page).getByRole("button", { name: "Set limit" }).click();
  await expect(count(page)).toHaveText("3 of 7 items");
  const [a, b] = puts(fake);
  expect(puts(fake)).toHaveLength(2);
  expect(b.key).toBe(a.key);
});

test.describe("refusals", () => {
  test.use({ allowed: [/status of 40[03] /] });

  test("refusal actor-not-allowed override reads as the limit seam text (CL18)", async ({
    fake,
    page,
  }) => {
    fake.onLimit((m) =>
      m === "PUT"
        ? {
            status: 403,
            body: ruleError({ "actor-not-allowed": { role: "AG", action: "override" } }),
          }
        : { status: 200, body: systemHealthy.inProgress },
    );
    await open(page, fake);
    await field(page).fill("9");
    // CI timed out here once without a call log; a disabled button now fails by name.
    await expect(set(page)).toBeEnabled();
    await set(page).click();
    await dialog(page).getByRole("button", { name: "Set limit" }).click();
    await expect(dialog(page).getByRole("alert")).toHaveText(
      "Only you or the foreman can change the limit",
    );
    await expect(count(page)).toHaveText("3 of 5 items");
  });

  test("refusal bad-request shows the range error under the field (R7.3)", async ({
    fake,
    page,
  }) => {
    fake.onLimit(() => ({
      status: 400,
      body: {
        kind: "bad-request",
        detail: { "bad-request": { field: "inProgressLimit" } },
        message: "bad request",
      },
    }));
    await open(page, fake);
    await field(page).fill("9");
    await set(page).click();
    await dialog(page).getByRole("button", { name: "Set limit" }).click();
    await expect(dialog(page)).toHaveCount(0);
    await expect(card(page)).toContainText(ERROR);
    await expect(count(page)).toHaveText("3 of 5 items");
  });
});

test("read-only disables Set limit with the reconnect reason (R13.1)", async ({ fake, page }) => {
  await open(page, fake);
  await field(page).fill("8");
  await expect(set(page)).toBeEnabled();
  fake.down(true);
  await expect(set(page)).toBeDisabled();
  await expect(card(page)).toContainText("Reconnect to send.");
  await expect(page.locator("main").getByText("Reconnect to send.")).toHaveCount(1);
});
