import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import { projectRow, projectView, settingsExperts, systemHealthy } from "./fake/fixtures";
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

const group = (page: Page) => page.getByRole("region", { name: "Experts", exact: true });
const row = (page: Page, name: string) =>
  group(page).locator(".px-exp__row").filter({ hasText: name });

function seed(fake: Fake, experts = settingsExperts()) {
  fake.setSystem({ ...systemHealthy, projects: [projectRow] });
  fake.setProject(projectRow.name, projectView({ experts }));
}

async function open(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/settings");
}

test("lists experts with who added them and why", async ({ fake, page }) => {
  seed(fake);
  await open(page, fake);
  await expect(row(page, "PostgreSQL DBA")).toContainText(
    "Added by the foreman: design needs a DBA",
  );
  await expect(row(page, "Release Notes")).toContainText("Added by you");
});

test("empty project says so", async ({ fake, page }) => {
  seed(fake, []);
  await open(page, fake);
  await expect(group(page)).toContainText(
    "No experts yet. Add one so agents can ask it for advice.",
  );
});

test("remove asks first, then drops the row", async ({ fake, page }) => {
  seed(fake);
  await open(page, fake);
  await row(page, "PostgreSQL DBA").getByRole("button", { name: "Remove", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Remove PostgreSQL DBA?" });
  await expect(dialog).toContainText("Past chats stay on their items.");
  await dialog.getByRole("button", { name: "Remove", exact: true }).click();
  await expect(row(page, "PostgreSQL DBA")).toHaveCount(0);
  const removed = fake
    .mutations()
    .filter((m) => m.path === "/api/project/commands")
    .map((m) => m.body);
  expect(removed).toEqual([{ kind: "rm-expert", expert: settingsExperts()[0].id }]);
});

test("mark goes once the tab is visible again and the agent is back", async ({ fake, page }) => {
  seed(fake);
  let claude = "signed-out";
  fake.onExpertAvailability(() => ({ status: 200, body: { claude } }));
  await open(page, fake);
  await expect(row(page, "PostgreSQL DBA")).toContainText(
    "Can't run: Claude is signed out on this computer",
  );
  claude = "ok";
  await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
  await expect(group(page).getByText("Can't run")).toHaveCount(0);
  await expect(row(page, "PostgreSQL DBA")).toBeVisible();
});

test("the Experts group has no accessibility violations", async ({ fake, page }) => {
  seed(fake);
  await open(page, fake);
  await expect(row(page, "PostgreSQL DBA")).toBeVisible();
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(violations.map((v) => v.id)).toEqual([]);
});

test("Edit and Remove sit under the text on phone, beside it on desktop", async ({
  fake,
  page,
}, testInfo) => {
  seed(fake);
  await open(page, fake);
  const r = row(page, "PostgreSQL DBA");
  const text = await r.locator(".px-exp__text").boundingBox();
  const act = await r.locator(".px-exp__act").boundingBox();
  expect(text && act).toBeTruthy();
  if (!text || !act) return;
  if (testInfo.project.name === "mobile")
    expect(act.y).toBeGreaterThanOrEqual(text.y + text.height);
  else expect(act.x).toBeGreaterThan(text.x + text.width - 1);
});

const dialogNamed = (page: Page, name: string) => page.getByRole("dialog", { name, exact: true });
const sent = (fake: Fake) =>
  fake
    .mutations()
    .filter((m) => m.path === "/api/project/commands")
    .map((m) => m.body);
const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"];

test("creates an expert by hand, with no prompt box", async ({ fake, page }) => {
  seed(fake, []);
  await open(page, fake);
  await group(page).getByRole("button", { name: "New expert", exact: true }).click();
  const dialog = dialogNamed(page, "New expert");
  await expect(dialog.getByLabel("Ask it about")).toBeFocused();
  await dialog.getByLabel("Name", { exact: true }).fill("Release Notes");
  await dialog.getByLabel("Ask it about").fill("Ask it about release notes");
  await dialog
    .getByLabel("Instructions", { exact: true })
    .fill("You write release notes in plain words.");
  await dialog.getByRole("button", { name: "Create expert", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(sent(fake)).toEqual([
    {
      kind: "add-expert",
      name: "Release Notes",
      description: "Ask it about release notes",
      instructions: "You write release notes in plain words.",
      agent: { agent: "claude", model: null, effort: null },
    },
  ]);
  await expect(row(page, "Release Notes")).toBeVisible();
});

test("edit opens in Name with no prompt box, and saves a rename and model", async ({
  fake,
  page,
}) => {
  seed(fake);
  await open(page, fake);
  await row(page, "PostgreSQL DBA").getByRole("button", { name: "Edit", exact: true }).click();
  const dialog = dialogNamed(page, "Edit expert");
  const name = dialog.getByLabel("Name", { exact: true });
  await expect(name).toBeFocused();
  await expect(name).toHaveValue("PostgreSQL DBA");
  await expect(dialog.getByText("Describe the expert you need")).toHaveCount(0);
  await name.fill("PostgreSQL Expert");
  await dialog.getByLabel("Model", { exact: true }).click();
  await page.getByRole("menuitemradio", { name: "Sonnet", exact: true }).click();
  await dialog.getByRole("button", { name: "Save", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  const [saved] = sent(fake);
  expect(saved).toEqual({
    kind: "edit-expert",
    expert: settingsExperts()[0].id,
    name: "PostgreSQL Expert",
    description: "Ask it about indexes and query plans",
    instructions: "You are a PostgreSQL DBA. Answer with the query plan and the index to add.",
    agent: { agent: "claude", model: "sonnet", effort: null },
  });
  await expect(row(page, "PostgreSQL Expert")).toContainText("Claude · sonnet");
});

test.describe("refused by the server", () => {
  test.use({ allowed: [/status of 400 /] });

  test("a taken name is refused at the field and the input stays", async ({ fake, page }) => {
    seed(fake);
    await open(page, fake);
    await row(page, "Release Notes").getByRole("button", { name: "Edit", exact: true }).click();
    const dialog = dialogNamed(page, "Edit expert");
    const name = dialog.getByLabel("Name", { exact: true });
    await name.fill("PostgreSQL DBA");
    await dialog.getByRole("button", { name: "Save", exact: true }).click();
    await expect(dialog).toContainText("Another expert already has this name.");
    await expect(name).toHaveValue("PostgreSQL DBA");
    await expect(dialog).toBeVisible();
  });
});

test("closing with unsaved input asks first, and Discard drops it", async ({ fake, page }) => {
  seed(fake, []);
  await open(page, fake);
  await group(page).getByRole("button", { name: "New expert", exact: true }).click();
  const dialog = dialogNamed(page, "New expert");
  await dialog.getByLabel("Ask it about").fill("Ask it about plans");
  await dialog.getByRole("button", { name: "Cancel", exact: true }).click();
  const discard = page.getByRole("dialog", { name: "Discard changes?", exact: true });
  await expect(discard).toContainText("Your changes to this expert are not saved.");
  await discard.getByRole("button", { name: "Keep editing", exact: true }).click();
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "Cancel", exact: true }).click();
  await page
    .getByRole("dialog", { name: "Discard changes?", exact: true })
    .getByRole("button", { name: "Discard", exact: true })
    .click();
  await expect(dialog).toHaveCount(0);
  expect(sent(fake)).toEqual([]);
});

test("the New expert form has no accessibility violations", async ({ fake, page }) => {
  seed(fake, []);
  await open(page, fake);
  await group(page).getByRole("button", { name: "New expert", exact: true }).click();
  await expect(dialogNamed(page, "New expert")).toBeVisible();
  const { violations } = await new AxeBuilder({ page }).withTags(WCAG).analyze();
  expect(violations.map((v) => v.id)).toEqual([]);
});
