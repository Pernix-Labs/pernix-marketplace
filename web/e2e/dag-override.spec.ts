import type { Page } from "@playwright/test";
import { dagCapped, dagSpec, dagTwo, ruleError } from "./fake/fixtures";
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

const banner = (page: Page) => page.locator(".px-item > .px-banner");
const dialog = (page: Page) => page.getByRole("dialog");
const override = (page: Page) =>
  page.locator(".px-ihead__actions button", { hasText: /^Override$/ });
const dags = (fake: Fake) => fake.commands().filter((c) => c.body?.kind === "dag");

async function open(page: Page, fake: Fake, id: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${id}`);
}

async function ask(page: Page, fake: Fake, id: string) {
  await open(page, fake, id);
  await override(page).click();
  await expect(dialog(page)).toContainText("Override the DAG cap?");
}

test("dag-cap banner offers Override to H while writable; body says you or the foreman", async ({
  fake,
  page,
}) => {
  await open(page, fake, dagCapped.id);
  await expect(banner(page)).toContainText("DAG task 2 hit its rework cap.");
  await expect(banner(page)).toContainText(
    "You or the foreman decide whether it gets another round.",
  );
  await expect(override(page)).toHaveCount(1);
  fake.setItem({ ...dagCapped, writable: false });
  await page.reload();
  await expect(banner(page)).toContainText("You or the foreman decide");
  await expect(override(page)).toHaveCount(0);
});

test("one coord preselected; several coords none; blank reason keeps confirm disabled", async ({
  fake,
  page,
}) => {
  await ask(page, fake, dagSpec.id);
  await expect(dialog(page).getByRole("radio")).toHaveCount(1);
  await expect(dialog(page).getByRole("radio", { name: "5 · Task 5" })).toBeChecked();
  const confirm = dialog(page).getByRole("button", { name: "Override" });
  await expect(confirm).toBeDisabled();
  await dialog(page).getByRole("textbox", { name: "Reason" }).fill("   ");
  await expect(confirm).toBeDisabled();
  await dialog(page).getByRole("button", { name: "Cancel" }).click();

  await page.goto(`/items/${dagTwo.id}`);
  await override(page).click();
  const radios = dialog(page).getByRole("radio");
  await expect(radios).toHaveCount(2);
  await expect(dialog(page).locator(".px-radio")).toHaveText(["1 · Task 1", "2 · Task 2"]);
  for (const r of await radios.all()) await expect(r).not.toBeChecked();
  const c = dialog(page).getByRole("button", { name: "Override" });
  await dialog(page).getByRole("textbox", { name: "Reason" }).fill("One more round");
  await expect(c).toBeDisabled();
  await dialog(page).getByRole("radio", { name: "2 · Task 2" }).check();
  await expect(c).toBeEnabled();
  expect(dags(fake)).toEqual([]);
});

test("confirm sends dag override with one key per opening; closes on 200", async ({
  fake,
  page,
}) => {
  const keys: string[] = [];
  await page.route("**/api/items/*/commands", (route) => {
    keys.push(route.request().headers()["idempotency-key"]);
    return keys.length === 1 ? route.abort("failed") : route.continue();
  });
  await ask(page, fake, dagCapped.id);
  await dialog(page).getByRole("textbox", { name: "Reason" }).fill("  Flaky check  ");
  await dialog(page).getByRole("button", { name: "Override" }).click();
  await expect(dialog(page)).toContainText("Couldn't override. Try again.");
  await dialog(page).getByRole("button", { name: "Override" }).click();
  await expect(page.locator(".px-toasts")).toContainText("DAG cap overridden.");
  await expect(dialog(page)).toHaveCount(0);
  await expect(override(page)).toHaveCount(0);
  expect(keys).toHaveLength(2);
  expect(keys[1]).toBe(keys[0]);
  expect(dags(fake).map((c) => [c.body, c.key])).toEqual([
    [{ kind: "dag", override: { coord: "2", reason: "Flaky check" } }, keys[0]],
  ]);
});

test.describe(() => {
  test.use({ allowed: [/status of 409 /] });
  test("refusal keeps dialog open with reason", async ({ fake, page }) => {
    fake.onCommand(() => ({
      status: 409,
      body: ruleError({ dag: { "not-escalated": { coord: "2" } } }),
    }));
    await ask(page, fake, dagCapped.id);
    const reason = dialog(page).getByRole("textbox", { name: "Reason" });
    await reason.fill("One more");
    await dialog(page).getByRole("button", { name: "Override" }).click();
    await expect(dialog(page).locator(".px-confirm")).toContainText(
      "This task no longer needs an override.",
    );
    await expect(reason).toHaveValue("One more");
    expect(dags(fake)).toHaveLength(1);
  });

  test("actor-not-allowed on dag override shown", async ({ fake, page }) => {
    fake.onCommand(() => ({
      status: 409,
      body: ruleError({ "actor-not-allowed": { role: "AG", action: "spec-dag-override" } }),
    }));
    await ask(page, fake, dagCapped.id);
    await dialog(page).getByRole("textbox", { name: "Reason" }).fill("One more");
    await dialog(page).getByRole("button", { name: "Override" }).click();
    await expect(dialog(page).locator(".px-confirm")).toContainText(
      "An agent may not override a DAG cap.",
    );
    await expect(dialog(page)).toHaveCount(1);
  });
});
