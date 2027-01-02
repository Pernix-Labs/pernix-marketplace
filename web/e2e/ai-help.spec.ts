import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import { agentMatrix } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"];
const LINE = "Fills in the form for a new expert and changes experts.";
const open = async (page: Page, fake: Fake) => {
  fake.onAgents(() => ({ status: 200, body: agentMatrix("agents-only") }));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/settings");
};
const aiRow = (page: Page) => page.locator("[data-ai-help]");
const change = (page: Page) => aiRow(page).getByRole("button", { name: "Change Form help agent" });
const dialog = (page: Page) => page.getByRole("dialog", { name: "Agent for Form help" });
const field = (page: Page, name: string) =>
  dialog(page).locator(`[data-field="${name}"] button.px-select`);
async function pick(page: Page, name: string, option: string) {
  await field(page, name).click();
  await page.getByRole("menuitemradio", { name: option }).first().click();
}
const save = (page: Page) => dialog(page).getByRole("button", { name: "Save" }).click();
const sent = (fake: Fake) => fake.mutations().filter((m) => m.path === "/api/settings/form-help");

test("the row shows the built-in default, its line, and no mark", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake);
  const box = await change(page).boundingBox();
  expect(box?.height ?? 0).toBeGreaterThanOrEqual(isMobile ? 44 : 24);
  await expect(aiRow(page)).toContainText("Haiku");
  await expect(aiRow(page)).toContainText("low");
  await expect(aiRow(page)).toContainText("Built-in default");
  await expect(aiRow(page)).toContainText(LINE);
  await expect(aiRow(page).getByText("Can't run")).toHaveCount(0);
});

test("the Form help row has a 1 px line above it", async ({ fake, page }) => {
  await open(page, fake);
  await expect(aiRow(page)).toContainText("Haiku");
  const width = await aiRow(page).evaluate((el) => getComputedStyle(el).borderTopWidth);
  expect(width).toBe("1px");
});

test("change to codex, then back to the default", async ({ fake, page }) => {
  await open(page, fake);
  await change(page).click();
  await pick(page, "agent", "codex");
  // Codex takes own model names (custom-models D16): no locked fields, its own default is held.
  await expect(dialog(page).locator('[data-field="model"]')).toContainText("Agent's own default");
  await save(page);
  await expect(dialog(page)).toHaveCount(0);
  await expect(aiRow(page)).toContainText("Codex");
  await expect(aiRow(page)).toContainText("Set for all of Pernix");
  await expect(aiRow(page)).toContainText("Default: Haiku, low");
  expect(sent(fake).at(-1)?.body).toEqual({ entry: { agent: "codex", model: null, effort: null } });

  await change(page).click();
  await dialog(page).getByRole("button", { name: "Use default: Haiku, low" }).click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(aiRow(page)).toContainText("Built-in default");
  expect(sent(fake).at(-1)?.body).toEqual({ entry: null });
});

test("a set agent that is signed out shows its mark", async ({ fake, page }) => {
  fake.setAiHelp({ agent: "codex", model: null, effort: null });
  fake.aiHelpStates({ codex: "signed-out" });
  await open(page, fake);
  await expect(aiRow(page)).toContainText("Can't run: Codex is signed out on this computer");
});

test("a change from another client shows without a reload", async ({ fake, page }) => {
  await open(page, fake);
  await expect(aiRow(page)).toContainText("Haiku");
  fake.setAiHelp({ agent: "codex", model: null, effort: null });
  await expect(aiRow(page)).toContainText("Codex");
  await expect(aiRow(page)).toContainText("Set for all of Pernix");
});

test("a sign-in read that ends after a switch back shows no mark", async ({ fake, page }) => {
  fake.setAiHelp({ agent: "codex", model: null, effort: null });
  fake.aiHelpStates({ codex: "signed-out" });
  // The first state read is answered late, after the switch back to the default.
  let held = 0;
  let released = false;
  let late = false;
  await page.route("**/api/settings/form-help/state", async (route) => {
    if (held++ > 0) return route.fallback();
    const r = await route.fetch();
    await expect.poll(() => released).toBe(true);
    await route.fulfill({ response: r });
    late = true;
  });
  await open(page, fake);
  await expect(aiRow(page)).toContainText("Codex");
  await change(page).click();
  await dialog(page).getByRole("button", { name: "Use default: Haiku, low" }).click();
  await expect(aiRow(page)).toContainText("Built-in default");
  released = true;
  await expect.poll(() => late).toBe(true);
  await page.evaluate(() => new Promise((f) => requestAnimationFrame(() => f(null))));
  await expect(aiRow(page).getByText("Can't run")).toHaveCount(0);
});

test.describe("expected failed responses", () => {
  test.use({ noise: /status of (409|500)/ });

  test("a failed read shows its line with Retry, and the roles stay usable", async ({
    fake,
    page,
  }) => {
    fake.onAiHelpRead(() => ({ status: 500, body: { kind: "store", detail: {}, message: "x" } }));
    await open(page, fake);
    await expect(page.getByText("Can't load Form help.")).toBeVisible();
    await expect(page.locator("[data-role]").first()).toContainText("Coordinator");
    await expect(page.getByRole("button", { name: "Change Coordinator agent" })).toBeEnabled();
    fake.onAiHelpRead(() => undefined);
    await page.getByRole("button", { name: "Retry Form help" }).click();
    await expect(page.getByText("Can't load Form help.")).toHaveCount(0);
    await expect(aiRow(page)).toContainText("Haiku");
  });
});

test("offline disables Change with its reason", async ({ fake, page }) => {
  await open(page, fake);
  await expect(aiRow(page)).toContainText("Haiku");
  fake.down(true);
  await expect(change(page)).toBeDisabled();
  await expect(change(page)).toHaveAttribute("title", "Reconnect to send.");
  fake.down(false);
});

test.describe("refused save", () => {
  test.use({ noise: /status of 409/ });

  test("a refused save shows its reason and keeps the choice", async ({ fake, page }) => {
    fake.onAiHelpSave(() => ({
      status: 409,
      body: {
        kind: "rule",
        detail: { rule: { "ai-help": { code: { agent: { agent: "opencode" } } } } },
        message: "Form help can't run on opencode. Choose claude or codex.",
      },
    }));
    await open(page, fake);
    await change(page).click();
    await pick(page, "agent", "codex");
    await save(page);
    await expect(dialog(page)).toContainText(
      "Form help can't run on opencode. Choose claude or codex.",
    );
    await expect(field(page, "agent")).toHaveText("Codex");
    fake.onAiHelpSave(() => undefined);
    await save(page);
    await expect(dialog(page)).toHaveCount(0);
    await expect(aiRow(page)).toContainText("Codex");
  });
});

test("the Form help row and its dialog have no accessibility violations", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await expect(aiRow(page)).toContainText("Haiku");
  const row = await new AxeBuilder({ page }).include("[data-ai-help]").withTags(WCAG).analyze();
  expect(row.violations.map((v) => v.id)).toEqual([]);
  await change(page).click();
  await expect(dialog(page)).toBeVisible();
  const box = await new AxeBuilder({ page }).include('[role="dialog"]').withTags(WCAG).analyze();
  expect(box.violations.map((v) => v.id)).toEqual([]);
});
