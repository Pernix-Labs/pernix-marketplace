import type { Locator, Page } from "@playwright/test";
import { ONE_OFF, ruleError, SPEC } from "./fake/fixtures";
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

async function signIn(page: Page, fake: Fake, path = `/items/${SPEC}`) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

const trigger = (page: Page) => page.locator(".px-approvals__anchor > button");
// The styled checkbox input is hidden; the human taps its label.
const pick = async (scope: Page | Locator, name: string) => {
  await scope.locator("label.px-check", { hasText: name }).click();
  await expect(scope.getByRole("checkbox", { name })).toBeChecked();
};
const autoMerge = (page: Page) => page.getByRole("switch", { name: "Auto Merge" });
const sent = (fake: Fake, kind: string) =>
  fake
    .commands()
    .filter((c) => c.body?.kind === kind)
    .map((c) => c.body);

test.describe("04 Editing Auto Approve · desktop Menu", () => {
  test.beforeEach(({ isMobile }) => test.skip(isMobile, "desktop Menu"));

  test("Escape closes the Menu and sends the changed set once, in doc order", async ({
    fake,
    page,
  }) => {
    await signIn(page, fake);
    await expect(trigger(page)).toHaveText("None");
    await expect(trigger(page)).toHaveAttribute("aria-haspopup", "menu");
    await trigger(page).click();
    const menu = page.getByRole("menu", { name: "Auto Approve" });
    await menu.getByRole("menuitemcheckbox", { name: "Design" }).click();
    await menu.getByRole("menuitemcheckbox", { name: "Requirements" }).click();
    await expect(menu.getByRole("menuitemcheckbox", { name: "Design" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    expect(fake.commands()).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
    await expect(trigger(page)).toHaveText("Requirements, Design");
    await expect(trigger(page)).toBeFocused();
    expect(sent(fake, "set-auto-approve")).toEqual([
      { kind: "set-auto-approve", set: ["requirements", "design"] },
    ]);
  });

  test("clicking the trigger with a changed set closes and sends once", async ({ fake, page }) => {
    await signIn(page, fake);
    await trigger(page).click();
    await page.getByRole("menuitemcheckbox", { name: "Tasks" }).click();
    await trigger(page).click();
    await expect(page.getByRole("menu")).toHaveCount(0);
    await expect(trigger(page)).toHaveText("Tasks");
    expect(sent(fake, "set-auto-approve")).toEqual([{ kind: "set-auto-approve", set: ["tasks"] }]);
  });

  test("closing with an unchanged set sends nothing", async ({ fake, page }) => {
    await signIn(page, fake);
    await trigger(page).click();
    await page.getByRole("menuitemcheckbox", { name: "Tasks" }).click();
    await page.getByRole("menuitemcheckbox", { name: "Tasks" }).click();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
    expect(fake.commands()).toEqual([]);
  });

  test("busy after close: focus on the trigger, value from the daemon on 200", async ({
    fake,
    page,
  }) => {
    await signIn(page, fake);
    const release = fake.hold(`/api/items/${SPEC}/commands`);
    await trigger(page).click();
    await page.getByRole("menuitemcheckbox", { name: "Design" }).click();
    await page.keyboard.press("Escape");
    await expect(trigger(page)).toHaveAttribute("aria-busy", "true");
    await expect(trigger(page)).toBeFocused();
    await expect(trigger(page)).toHaveText("None");
    release();
    await expect(trigger(page)).toHaveAttribute("aria-busy", "false");
    await expect(trigger(page)).toHaveText("Design");
    await expect(trigger(page)).toBeFocused();
  });
});

test.describe("04 Editing Auto Approve · mobile sheet", () => {
  test.beforeEach(({ isMobile }) => test.skip(!isMobile, "mobile sheet"));

  test("Cancel sends nothing; Save sends the set once", async ({ fake, page }) => {
    await signIn(page, fake);
    await expect(trigger(page)).toHaveAttribute("aria-haspopup", "dialog");
    await trigger(page).click();
    const sheet = page.getByRole("dialog", { name: "Auto Approve" });
    await pick(sheet, "Design");
    await sheet.getByRole("button", { name: "Cancel" }).click();
    await expect(sheet).toHaveCount(0);
    expect(fake.commands()).toEqual([]);

    await trigger(page).click();
    await expect(sheet.getByRole("checkbox", { name: "Design" })).not.toBeChecked();
    await pick(sheet, "Tasks");
    await pick(sheet, "Requirements");
    await sheet.getByRole("button", { name: "Save" }).click();
    await expect(sheet).toHaveCount(0);
    await expect(trigger(page)).toHaveText("Requirements, Tasks");
    expect(sent(fake, "set-auto-approve")).toEqual([
      { kind: "set-auto-approve", set: ["requirements", "tasks"] },
    ]);
  });

  test("Save while busy: focus back on the trigger", async ({ fake, page }) => {
    await signIn(page, fake);
    const release = fake.hold(`/api/items/${SPEC}/commands`);
    await trigger(page).click();
    await pick(page, "Design");
    await page.getByRole("button", { name: "Save" }).click();
    await expect(trigger(page)).toHaveAttribute("aria-busy", "true");
    await expect(trigger(page)).toBeFocused();
    release();
    await expect(trigger(page)).toHaveText("Design");
  });
});

test("Auto Merge toggle sends set-auto-merge and shows the daemon value", async ({
  fake,
  page,
}) => {
  await signIn(page, fake);
  await expect(autoMerge(page)).toHaveAttribute("aria-checked", "false");
  await autoMerge(page).click();
  await expect(autoMerge(page)).toHaveAttribute("aria-checked", "true");
  await autoMerge(page).click();
  await expect(autoMerge(page)).toHaveAttribute("aria-checked", "false");
  expect(sent(fake, "set-auto-merge")).toEqual([
    { kind: "set-auto-merge", on: true },
    { kind: "set-auto-merge", on: false },
  ]);
});

test.describe(() => {
  test.use({ allowed: [/status of 409 /] });
  test("refusal keeps the daemon value and shows an Error toast", async ({ fake, page }) => {
    fake.onCommand(() => ({ status: 409, body: ruleError("nothing-held") }));
    await signIn(page, fake);
    await autoMerge(page).click();
    await expect(page.locator(".px-toasts")).toContainText("No start request to cancel");
    await expect(autoMerge(page)).toHaveAttribute("aria-checked", "false");
    expect(sent(fake, "set-auto-merge")).toHaveLength(1);
  });
});

test("One-Off item: Approvals shows Auto Merge only", async ({ fake, page }) => {
  await signIn(page, fake, `/items/${ONE_OFF}`);
  await expect(autoMerge(page)).toBeVisible();
  await expect(trigger(page)).toHaveCount(0);
  await expect(page.getByText("Auto Approve")).toHaveCount(0);
});
