import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import { projectRow, projectView, settingsExperts, systemHealthy } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend({
  page: async ({ context }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(errors, "console errors, page errors or CSP violations").toEqual([]);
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
