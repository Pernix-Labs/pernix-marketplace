import type { Page } from "@playwright/test";
import { prGranted, prMerged, prUnset, ruleError } from "./fake/fixtures";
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

const dialog = (page: Page) => page.getByRole("dialog");
const takeBack = (page: Page) =>
  page.locator(".px-ihead__actions button", { hasText: /^Take back merge approval$/ });
const revokes = (fake: Fake) => fake.commands().filter((c) => c.body?.kind === "revoke-merge");

async function open(page: Page, fake: Fake, id: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${id}`);
  await expect(page.locator(".px-ihead")).toBeVisible();
}

async function ask(page: Page, fake: Fake) {
  await open(page, fake, prGranted.id);
  await takeBack(page).click();
  await expect(dialog(page)).toContainText("Take back merge approval?");
}

test("Take back shown when permission set, hidden when merged, terminal or unset", async ({
  fake,
  page,
}) => {
  await open(page, fake, prGranted.id);
  await expect(takeBack(page)).toHaveCount(1);
  await expect(takeBack(page)).toHaveClass(/px-btn--secondary/);
  for (const id of [prMerged.id, prUnset.id]) {
    await page.goto(`/items/${id}`);
    await expect(page.locator(".px-ihead")).toBeVisible();
    await expect(takeBack(page)).toHaveCount(0);
  }
  fake.setItem({ ...prGranted, status: "done" });
  await page.goto(`/items/${prGranted.id}`);
  await expect(page.locator(".px-ihead")).toBeVisible();
  await expect(takeBack(page)).toHaveCount(0);
});

test("confirm sends revoke-merge with one key; control goes; history reads Merge permission revoked", async ({
  fake,
  page,
}) => {
  await ask(page, fake);
  await expect(dialog(page)).toContainText(
    `${prGranted.id} “Revoke fixture”: the foreman won't merge until you approve again.`,
  );
  expect(revokes(fake)).toEqual([]);
  await dialog(page).getByRole("button", { name: "Take back merge approval" }).click();
  await expect(page.locator(".px-toasts")).toContainText("Merge approval taken back.");
  await expect(dialog(page)).toHaveCount(0);
  await expect(takeBack(page)).toHaveCount(0);
  const sent = revokes(fake);
  expect(sent.map((c) => c.body)).toEqual([{ kind: "revoke-merge" }]);
  expect(sent[0].key).toBeTruthy();
  await page.goto(`/items/${prGranted.id}/history`);
  await expect(page.getByText("Merge permission revoked")).toBeVisible();
});

test.describe(() => {
  test.use({ allowed: [/status of (409|403) /] });
  test("refusal shown through ruleText", async ({ fake, page }) => {
    fake.onCommand(() => ({
      status: 409,
      body: ruleError({ "already-merged": { action: "revoke-merge" } }),
    }));
    await ask(page, fake);
    await dialog(page).getByRole("button", { name: "Take back merge approval" }).click();
    await expect(dialog(page).locator(".px-confirm")).toContainText(
      "Already merged. Can't revoke merge permission.",
    );
  });

  test("human-only 403 on revoke-merge shown, state unchanged", async ({ fake, page }) => {
    fake.refuseMerge(prGranted.id, {
      status: 403,
      body: {
        kind: "rule",
        detail: { rule: { "human-only": { action: "revoke-merge" } } },
        message: "only the human may perform RevokeMerge",
      },
    });
    await ask(page, fake);
    await dialog(page).getByRole("button", { name: "Take back merge approval" }).click();
    await expect(dialog(page).locator(".px-confirm")).toContainText(
      "Only you may revoke merge permission.",
    );
    await dialog(page).getByRole("button", { name: "Cancel" }).click();
    await page.reload();
    await expect(takeBack(page)).toHaveCount(1);
  });

  test("fake refuses revoke-merge after merge", async ({ fake, page }) => {
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    const r = await page.request.post(`/api/items/${prMerged.id}/commands`, {
      data: { kind: "revoke-merge" },
      headers: { "idempotency-key": "k-merged" },
    });
    expect(r.status()).toBe(409);
    expect(await r.json()).toEqual(ruleError({ "already-merged": { action: "revoke-merge" } }));
    const after = await (await page.request.get(`/api/items/${prMerged.id}`)).json();
    expect(after.pr.permission).toBe(prMerged.pr?.permission);
  });
});
