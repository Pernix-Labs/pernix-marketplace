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
  await expect(card(page)).toContainText("Now: 3.");
  await expect(field(page)).toHaveValue("5");
  await expect(page.locator(".px-conn--connected").first()).toBeAttached();
}

const card = (page: Page) =>
  page
    .getByRole("region", { name: "Items", exact: true })
    .getByRole("listitem")
    .filter({ has: field(page) });
const field = (page: Page) => page.getByRole("textbox", { name: "In-progress limit" });
const button = (page: Page, word: "Save" | "Cancel" | "Try again") =>
  page.getByRole("button", { name: `${word} in-progress limit`, exact: true });
const puts = (fake: Fake) => fake.mutations().filter((m) => m.path === "/api/limit");

test("field: numeric input, help text, range errors keep Save off (R7.2, CL15, CL17)", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await expect(field(page)).toHaveAttribute("inputmode", "numeric");
  await expect(card(page)).toContainText(
    "The foreman starts new items while agents specify or build fewer than this. Now: 3.",
  );
  await expect(button(page, "Save")).toHaveCount(0); // unchanged
  for (const v of ["0", "100", "1.5", "", "-3", "a"]) {
    await field(page).fill(v);
    await expect(card(page)).toContainText(ERROR);
    await expect(button(page, "Save")).toBeDisabled();
    await field(page).press("Enter");
  }
  for (const v of ["1", "99", "07"]) {
    await field(page).fill(v);
    await expect(card(page)).not.toContainText(ERROR);
    await expect(button(page, "Save")).toBeEnabled();
  }
  await field(page).press("Escape");
  await expect(field(page)).toHaveValue("5");
  await expect(button(page, "Save")).toHaveCount(0);
  expect(puts(fake)).toEqual([]);
});

test("D10: typing sends nothing, Enter saves once, then Saved with the focus in the field", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await field(page).fill("7");
  await expect(card(page)).toContainText("Not saved. Press Enter or Save. 1 to 99.");
  expect(puts(fake)).toEqual([]);

  const release = fake.hold("/api/limit");
  await field(page).press("Enter");
  await expect(card(page)).toContainText("Saving…");
  await field(page).press("Enter");
  release();
  await expect(card(page)).toContainText("✓ Saved");
  await expect(field(page)).toHaveValue("7");
  await expect(field(page)).toBeFocused();
  expect(puts(fake)).toEqual([
    { method: "PUT", path: "/api/limit", key: expect.any(String), body: { inProgressLimit: 7 } },
  ]);
});

test("review 2 F3: a dropped reply retries once with the same key", async ({ fake, page }) => {
  await open(page, fake);
  await field(page).fill("7");
  fake.dropNext("PUT /api/limit");
  await button(page, "Save").click();
  await expect(card(page)).toContainText("✓ Saved");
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
    await button(page, "Save").click();
    await expect(card(page).getByRole("alert")).toHaveText(
      "In-progress limit: Only you or the foreman can change the limit. The limit is still 5.",
    );
    await expect(field(page)).toHaveValue("9");
    await expect(button(page, "Try again")).toBeEnabled();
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
    await button(page, "Save").click();
    await expect(card(page).getByRole("alert")).toHaveText(`In-progress limit: ${ERROR}`);
    await expect(button(page, "Save")).toBeDisabled();
    await expect(field(page)).toHaveValue("9");
  });
});

test("read-only keeps the typed number and says once to reconnect (R13.1)", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await field(page).fill("8");
  await expect(button(page, "Save")).toBeEnabled();
  fake.down(true);
  await expect(button(page, "Save")).toBeDisabled();
  await expect(field(page)).toBeDisabled();
  await expect(field(page)).toHaveValue("8");
  // The settings head holds the one line; Experts shows its own line too without a project.
  await expect(page.locator(".px-set__head").getByText("Reconnect to save.")).toHaveCount(1);
});
