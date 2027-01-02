import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import type { ExpertSave, ProjectSaved, ReasonView } from "../src/api";
import {
  expertDraft,
  expertMatrix,
  expertRemoved,
  expertSaved,
  expertSaveRefused,
  expertsAll,
  NEW_EXPERT,
  projectRow,
  projectView,
  settingsExperts,
  settingsGlobalExperts,
  systemHealthy,
} from "./fake/fixtures";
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

function seedAll(fake: Fake) {
  fake.setSystem({ ...systemHealthy, projects: [projectRow] });
  fake.setExpertsAll(expertsAll());
}

const chip = (page: Page, name: string) => group(page).getByRole("button", { name, exact: true });
const askRemove = async (page: Page, name: string) => {
  await row(page, name).getByRole("button", { name: "Remove", exact: true }).click();
  return page.getByRole("dialog");
};
const edit = (expert: string, fields: object, projects: object[] = []) => ({
  kind: "save",
  expert,
  ...fields,
  reason: null,
  projects,
});
const saves = (fake: Fake) =>
  fake
    .mutations()
    .filter((m) => m.path === "/api/experts/save")
    .map((m) => m.body);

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
  await expect(page.locator(".px-toast--success")).toContainText("Removed PostgreSQL DBA.");
  expect(saves(fake)).toEqual([
    { kind: "remove", expert: settingsExperts()[0].id, project: null, reason: null },
  ]);
});

test("a removal that could not read a repo is an info toast with the reason", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  const notes = expertsAll().experts[1];
  const done = expertRemoved(notes);
  fake.onExpertSave(() => ({
    status: 200,
    body: {
      ...done,
      projects: done.projects.map((p) => ({
        ...p,
        reason: { code: "repo-closed", repo: "repo-a2", text: "server words" },
      })),
    },
  }));
  await open(page, fake);
  const dialog = await askRemove(page, "Release Notes");
  await dialog.getByRole("button", { name: "Remove", exact: true }).click();
  await expect(page.locator(".px-toast--info")).toContainText(
    "Removed from alpha on this computer. Pernix can't open its repo, the System page says why. If the expert is in git there, it comes back.",
  );
  await expect(row(page, "Release Notes")).toHaveCount(0);
  await expect(chip(page, "alpha 2")).toBeVisible();
  await expect(page.locator(".px-toast--success")).toHaveCount(0);
});

test("the chips narrow the list and count each expert once", async ({ fake, page }) => {
  seedAll(fake);
  await open(page, fake);
  const rows = group(page).locator(".px-exp__row");
  await expect(rows).toHaveCount(5);
  await expect(chip(page, "All 5")).toHaveAttribute("aria-pressed", "true");
  await expect(group(page).getByText("Showing")).toHaveCount(0);
  await chip(page, "beta 2").click();
  await expect(chip(page, "beta 2")).toHaveAttribute("aria-pressed", "true");
  await expect(group(page)).toContainText("Showing 2 of 5 experts.");
  await expect(rows.locator("strong")).toHaveText(["Mongo DBA", "PostgreSQL DBA"]);
  await expect(row(page, "PostgreSQL DBA").getByRole("listitem")).toHaveText([
    "alpha in git",
    "beta only on this computer, older text in the repo",
  ]);
  await chip(page, "All projects on this computer 1").click();
  await expect(rows.locator("strong")).toHaveText(["Ops Runbook"]);
  await expect(rows.getByRole("listitem")).toHaveText(["All projects on this computer not in git"]);
  await chip(page, "beta 2").click();
  const all = expertsAll();
  fake.setExpertsAll({ ...all, projects: all.projects.filter((p) => p.project !== "beta") });
  fake.resync();
  await expect(rows).toHaveCount(5);
  await expect(chip(page, "All 5")).toHaveAttribute("aria-pressed", "true");
});

test("the list is sorted by name without case, also narrowed and after a save", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  const all = expertsAll();
  all.experts[2].name = "mongo DBA";
  fake.setExpertsAll(all);
  await open(page, fake);
  const names = group(page).locator(".px-exp__row strong");
  const rest = ["mongo DBA", "Ops Runbook", "PostgreSQL DBA"];
  await expect(names).toHaveText(["Cache expert", ...rest, "Release Notes"]);
  await chip(page, "beta 2").click();
  await expect(names).toHaveText(["mongo DBA", "PostgreSQL DBA"]);
  await chip(page, "All 5").click();
  const dialog = await openEdit(page, "Release Notes");
  await field(dialog, "Name").fill("a release writer");
  await press(dialog, "Save");
  await expect(names).toHaveText(["a release writer", "Cache expert", ...rest]);
});

test("a row says which project is behind, and why", async ({ fake, page }) => {
  seedAll(fake);
  const all = expertsAll();
  all.experts[2].copies[0].reason = { code: "repo-closed", repo: "repo-b1", text: "server words" };
  fake.setExpertsAll(all);
  await open(page, fake);
  await expect(row(page, "Mongo DBA")).toContainText(
    "beta gets the last change later: Pernix can't open its repo, the System page says why.",
  );
  await expect(row(page, "Cache expert")).toContainText(
    "alpha still has the older version: another expert has this name there.",
  );
});

test("experts of one project can't be read: list and remove question say so, once", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  await open(page, fake);
  const line = group(page).getByText(
    "Can't load the experts of gamma: its project data can't be read. Experts above may be there too.",
  );
  await expect(line).toHaveCount(1);
  await expect(row(page, "PostgreSQL DBA")).toBeVisible();
  const dialog = await askRemove(page, "PostgreSQL DBA");
  await expect(dialog).toContainText(
    "It goes away from alpha and beta. The text saved so far stays in the repo of alpha and beta. Can't read the experts of gamma now. If the expert is there, it stays there. Past chats stay on their items.",
  );
  await dialog.getByRole("button", { name: "Cancel", exact: true }).click();
  fake.setExpertsAll({ ...expertsAll(), unreadable: [] });
  await group(page).getByRole("button", { name: "Retry experts of gamma", exact: true }).click();
  await expect(line).toHaveCount(0);
});

test("a project that is not set up shows no filter and no error, a plain folder only with an expert", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  const all = expertsAll();
  const reason: ReasonView = { code: "repo-not-set-up", repo: "repo-n", text: "server words" };
  const off = ["no-login", "folder-gone"].map((project) => ({ project, reason }));
  const folders = ["folder-used", "folder-empty"].map((project) => ({ project, reason }));
  all.projects.push(...off, ...folders);
  all.unreadable = off;
  all.experts[0].copies.push(
    { ...all.experts[0].copies[1], project: "no-login" },
    { ...all.experts[0].copies[1], project: "folder-used" },
  );
  fake.setExpertsAll(all);
  await open(page, fake);
  const chips = group(page).getByRole("group", { name: "Show experts of" }).getByRole("button");
  await expect(chips).toHaveText([
    "All 5",
    "alpha 3",
    "beta 2",
    "delta 0",
    "folder-used 1",
    "All projects on this computer 1",
  ]);
  await expect(group(page).getByText("Can't load the experts of")).toHaveCount(0);
  await expect(row(page, "PostgreSQL DBA").getByLabel("Applies to")).toContainText("no-login");
  const gone = await askRemove(page, "Release Notes");
  await expect(gone).toContainText("Can't read the experts of no-login and folder-gone now.");
  await gone.getByRole("button", { name: "Cancel", exact: true }).click();

  const names = page.getByRole("dialog").locator(".px-exp-at__row .px-exp-at__name");
  await group(page).getByRole("button", { name: "New expert", exact: true }).click();
  await expect(names).toHaveCount(3);
  await page.getByRole("dialog").getByRole("button", { name: "Cancel", exact: true }).click();
  await row(page, "PostgreSQL DBA").getByRole("button", { name: "Edit", exact: true }).click();
  await expect(names.filter({ hasText: "no-login" })).toHaveCount(1);
  await expect(names.filter({ hasText: "folder-gone" })).toHaveCount(0);
});

test("a project still opening shows its filter without a number and no error", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  const all = expertsAll();
  const reason: ReasonView = { code: "repo-opening", repo: "repo-d1", text: "server words" };
  all.projects[2].reason = reason;
  all.unreadable = [{ project: "delta", reason }];
  fake.setExpertsAll(all);
  await open(page, fake);
  await expect(group(page).getByRole("button", { name: "delta", exact: true })).toHaveText("delta");
  await expect(group(page).getByText("Can't load the experts of")).toHaveCount(0);
});

test("New expert asks for a login when no project has one", async ({ fake, page }) => {
  seedAll(fake);
  const all = expertsAll();
  const reason: ReasonView = { code: "repo-not-set-up", repo: "repo-n", text: "server words" };
  const off = [{ project: "no-login", reason }];
  fake.setExpertsAll({ ...all, experts: [], projects: off, unreadable: off });
  await open(page, fake);
  await expect(group(page).getByRole("button", { name: "New expert", exact: true })).toBeDisabled();
  await expect(group(page)).toContainText(
    "A new expert needs a project with a GitHub login first.",
  );
  await expect(group(page).getByRole("group", { name: "Show experts of" })).toHaveCount(0);
});

test("an expert in a project that can't be changed can't be removed", async ({ fake, page }) => {
  seedAll(fake);
  const all = expertsAll();
  all.projects[0].reason = { code: "repo-opening", repo: "repo-a1", text: "server words" };
  fake.setExpertsAll(all);
  await open(page, fake);
  await askRemove(page, "PostgreSQL DBA");
  const dialog = page.getByRole("dialog", { name: "Can't remove PostgreSQL DBA now" });
  await expect(dialog).toContainText(
    "alpha can't be changed: its repo is still opening. You can untick single projects in Edit.",
  );
  await expect(dialog.getByRole("button", { name: "Remove", exact: true })).toBeDisabled();
});

test.describe("the server fails", () => {
  test.use({ allowed: [/status of 50[03] /] });

  test("a refused remove keeps the expert and names project and reason", async ({ fake, page }) => {
    seedAll(fake);
    fake.onExpertSave(() =>
      expertSaveRefused("not-writable", [
        { project: "beta", reason: { code: "repo-closed", repo: "rb", text: "server words" } },
      ]),
    );
    await open(page, fake);
    const dialog = await askRemove(page, "PostgreSQL DBA");
    await dialog.getByRole("button", { name: "Remove", exact: true }).click();
    await expect(dialog.getByRole("alert")).toHaveText(
      "beta can't be changed: Pernix can't open its repo, the System page says why. You can untick single projects in Edit.",
    );
    await expect(row(page, "PostgreSQL DBA")).toBeVisible();
  });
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
  seedAll(fake);
  await open(page, fake);
  await chip(page, "alpha 3").click();
  await expect(group(page)).toContainText("Showing 3 of 5 experts.");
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
const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"];

test("creates an expert by hand, without the prompt box", async ({ fake, page }) => {
  seed(fake, []);
  await open(page, fake);
  await group(page).getByRole("button", { name: "New expert", exact: true }).click();
  const dialog = dialogNamed(page, "New expert");
  await expect(dialog.getByLabel("Describe the expert you need")).toBeFocused();
  await expect(dialog.getByRole("button", { name: "Fill in", exact: true })).toBeDisabled();
  await expect(dialog.getByLabel("Model", { exact: true })).toContainText("Opus");
  await dialog.getByLabel("Name", { exact: true }).fill("Release Notes");
  await dialog.getByLabel("Ask it about").fill("Ask it about release notes");
  await dialog
    .getByLabel("Instructions", { exact: true })
    .fill("You write release notes in plain words.");
  await dialog.getByRole("button", { name: "Create expert", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)).toEqual([
    {
      kind: "save",
      expert: null,
      name: "Release Notes",
      description: "Ask it about release notes",
      instructions: "You write release notes in plain words.",
      agent: { agent: "claude", model: "opus", effort: "medium" },
      reason: null,
      projects: [{ op: "add", project: projectRow.name, git: false }],
    },
  ]);
  await expect(row(page, "Release Notes")).toBeVisible();
});

test("edit opens in the prompt, and saves a rename and model without it", async ({
  fake,
  page,
}) => {
  seed(fake);
  await open(page, fake);
  await row(page, "PostgreSQL DBA").getByRole("button", { name: "Edit", exact: true }).click();
  const dialog = dialogNamed(page, "Edit expert");
  const name = dialog.getByLabel("Name", { exact: true });
  await expect(dialog.getByLabel("What should change?")).toBeFocused();
  await expect(name).toHaveValue("PostgreSQL DBA");
  await name.fill("PostgreSQL Expert");
  await dialog.getByLabel("Model", { exact: true }).click();
  await page.getByRole("menuitemradio", { name: "Sonnet", exact: true }).click();
  await dialog.getByRole("button", { name: "Save", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)).toEqual([
    edit(settingsExperts()[0].id, {
      name: "PostgreSQL Expert",
      agent: { agent: "claude", model: "sonnet", effort: null },
    }),
  ]);
  await expect(row(page, "PostgreSQL Expert")).toContainText("Sonnet");
});

test("an edit that changes only the description sends only the description", async ({
  fake,
  page,
}) => {
  seed(fake);
  await open(page, fake);
  const dialog = await openEdit(page, "PostgreSQL DBA");
  await dialog.getByLabel("Ask it about").fill("Ask it about index design");
  await dialog.getByRole("button", { name: "Save", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)).toEqual([
    edit(settingsExperts()[0].id, { description: "Ask it about index design" }),
  ]);
});

test("a list read again while the form is open does not make its fields changed", async ({
  fake,
  page,
}) => {
  seed(fake);
  await open(page, fake);
  const dialog = await openEdit(page, "PostgreSQL DBA");
  await dialog.getByLabel("Ask it about").fill("Ask it about index design");
  await expect(dialog.getByLabel("Model", { exact: true })).toContainText("Opus");
  const [expert] = settingsExperts();
  fake.setProject(projectRow.name, projectView({ experts: [{ ...expert, model: "sonnet" }] }));
  fake.resync();
  await expect(row(page, "PostgreSQL DBA")).toContainText("Sonnet");
  await expect(dialog.getByLabel("Model", { exact: true })).toContainText("Sonnet");
  await dialog.getByRole("button", { name: "Save", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)).toEqual([edit(expert.id, { description: "Ask it about index design" })]);
});

test("Save with nothing changed sends nothing and closes the form", async ({ fake, page }) => {
  seed(fake);
  await open(page, fake);
  const dialog = await openEdit(page, "PostgreSQL DBA");
  await dialog.getByLabel("Name", { exact: true }).fill("PostgreSQL DBA!");
  await dialog.getByLabel("Name", { exact: true }).fill("PostgreSQL DBA");
  await dialog.getByRole("button", { name: "Save", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)).toEqual([]);
});

test("Save with only a request for AI asks as Cancel does", async ({ fake, page }) => {
  seed(fake);
  await open(page, fake);
  const dialog = await openEdit(page, "PostgreSQL DBA");
  const prompt = dialog.getByLabel("What should change?");
  await prompt.fill("Cover MySQL");
  await press(dialog, "Save");
  const discard = dialogNamed(page, "Discard changes?");
  await expect(discard).toContainText("Your changes to this expert are not saved.");
  await press(discard, "Keep editing");
  await expect(discard).toHaveCount(0);
  await expect(prompt).toHaveValue("Cover MySQL");
  await expect(dialog.getByRole("button", { name: "Save", exact: true })).toBeEnabled();
  await press(dialog, "Save");
  await press(discard, "Discard");
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)).toEqual([]);
});

const openEdit = async (page: Page, name: string) => {
  await row(page, name).getByRole("button", { name: "Edit", exact: true }).click();
  const dialog = dialogNamed(page, "Edit expert");
  await expect(dialog.getByLabel("What should change?")).toBeFocused();
  return dialog;
};
type Dialog = ReturnType<typeof dialogNamed>;
const box = (d: Dialog, name: string) => d.getByRole("checkbox", { name, exact: true });
const git = (d: Dialog, project: string) => box(d, `Commit to git for ${project}`);
const press = (d: Dialog, name: string) => d.getByRole("button", { name, exact: true }).click();
const toggle = (d: Dialog, name: string) => box(d, name).locator("..").click();
const toggleGit = (d: Dialog, project: string) => toggle(d, `Commit to git for ${project}`);

test("ticks and git choices are saved as changed rows only, one checkbox leaves the other", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  await open(page, fake);
  const dialog = await openEdit(page, "PostgreSQL DBA");
  await expect(git(dialog, "alpha")).toBeChecked();
  await expect(git(dialog, "beta")).not.toBeChecked();
  await toggleGit(dialog, "beta");
  await expect(git(dialog, "beta")).toBeChecked();
  await expect(box(dialog, "beta")).toBeChecked();
  await toggle(dialog, "alpha");
  await expect(git(dialog, "alpha")).toHaveCount(0);
  await toggle(dialog, "alpha");
  await expect(git(dialog, "alpha")).toBeChecked();
  await expect(dialog.locator(".px-exp-at > :last-child")).toHaveClass("px-exp-at__rows");
  await press(dialog, "Save");
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Saved for alpha and beta.")).toBeVisible();
  const { id } = expertsAll().experts[0];
  expect(saves(fake)).toEqual([edit(id, {}, [{ op: "git", project: "beta", git: true }])]);
});

test("Select all ticks what can be ticked, and a global expert moves only by a tick", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  await open(page, fake);
  await chip(page, "beta 2").click();
  const dialog = await openEditGlobal(page);
  const all = dialog.getByRole("button", { name: "Select all", exact: true });
  await all.focus();
  await page.keyboard.press("Enter");
  await expect(dialog.getByText("Now: all projects on this computer, not in git")).toBeVisible();
  await expect(all).toBeDisabled();
  await page.keyboard.press("Shift+Tab");
  await expect(dialog.getByRole("button", { name: "About Commit to git" })).toBeFocused();
  await press(dialog, "Save");
  await expect(dialog).toHaveCount(0);
  expect(globalCommands(fake)).toEqual([]);
  expect(saves(fake)).toEqual([
    edit(expertsAll().experts[4].id, {}, [
      { op: "add", project: "alpha", git: false },
      { op: "add", project: "beta", git: false },
    ]),
  ]);
});
const openEditGlobal = async (page: Page) => {
  await chip(page, "All 5").click();
  return openEdit(page, "Ops Runbook");
};

test("a new expert starts in the narrowed project and says where it went", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  await open(page, fake);
  await chip(page, "beta 2").click();
  await press(group(page), "New expert");
  const dialog = dialogNamed(page, "New expert");
  await expect(box(dialog, "beta")).toBeChecked();
  await expect(git(dialog, "beta")).not.toBeChecked();
  await expect(dialog.getByLabel("Describe the expert you need")).toBeFocused();
  await toggle(dialog, "beta");
  await dialog.getByLabel("Name", { exact: true }).fill("Cost Watcher");
  await press(dialog, "Create expert");
  await expect(dialog.getByRole("alert")).toHaveText("Tick at least one project.");
  expect(saves(fake)).toEqual([]);
  await toggle(dialog, "alpha");
  await press(dialog, "Create expert");
  await expect(page.getByText("Saved for alpha. The list shows only beta.")).toBeVisible();
});

test("the project error goes with a tick and with Select all", async ({ fake, page }) => {
  seedAll(fake);
  await open(page, fake);
  await press(group(page), "New expert");
  const dialog = dialogNamed(page, "New expert");
  await expect(dialog.getByLabel("Describe the expert you need")).toBeFocused();
  await dialog.getByLabel("Name", { exact: true }).fill("Cost Watcher");
  const error = dialog.getByRole("alert");
  await press(dialog, "Create expert");
  await expect(error).toHaveText("Tick at least one project.");
  await toggle(dialog, "alpha");
  await expect(error).toHaveCount(0);
  await toggle(dialog, "alpha");
  await press(dialog, "Create expert");
  await expect(error).toHaveText("Tick at least one project.");
  await press(dialog, "Select all");
  await expect(error).toHaveCount(0);
  expect(saves(fake)).toEqual([]);
});

test("a project that leaves the board while the form is open is named, and can be unticked", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  await open(page, fake);
  const dialog = await openEdit(page, "Release Notes");
  await toggle(dialog, "beta");
  const all = expertsAll();
  fake.setExpertsAll({ ...all, projects: all.projects.filter((p) => p.project !== "beta") });
  fake.resync();
  await expect(dialog.getByRole("button", { name: "Why beta can't be changed" })).toBeVisible();
  await press(dialog, "Save");
  await expect(dialog.getByRole("alert")).toHaveText(
    "beta is no longer on the board. Untick it to save.",
  );
  await dialog.locator(".px-exp-at__row", { hasText: "beta" }).locator("label").first().click();
  await press(dialog, "Save");
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)).toEqual([]);
});

test("both info icons open by key and press, Esc gives focus back and keeps the form", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  await open(page, fake);
  const dialog = await openEdit(page, "PostgreSQL DBA");
  await expect(
    dialog.locator(".px-exp-at__row", { hasText: "delta" }).locator("input"),
  ).toBeDisabled();
  for (const [name, text] of [
    ["About Commit to git", "On: the expert is saved in the project's repo."],
    [
      "Why delta can't be changed",
      "Can't be changed now: Pernix can't open its repo, the System page says why.",
    ],
  ] as const) {
    const icon = dialog.getByRole("button", { name, exact: true });
    const pop = page.getByRole("dialog", { name, exact: true });
    const openings = [() => icon.press("Enter"), () => icon.press("Space"), () => icon.click()];
    for (const by of openings) {
      await by();
      await expect(pop).toContainText(text);
      await expect(pop).toBeFocused();
      const [i, p] = await Promise.all([icon.boundingBox(), pop.boundingBox()]);
      expect(p?.y, "opens below its icon").toBeGreaterThanOrEqual((i?.y ?? 0) + (i?.height ?? 0));
      await page.keyboard.press("Escape");
      await expect(pop).toHaveCount(0);
      await expect(icon).toBeFocused();
      await expect(dialog).toBeVisible();
    }
  }
  const { violations } = await new AxeBuilder({ page }).withTags(WCAG).analyze();
  expect(violations.map((v) => v.id)).toEqual([]);
});

test("the projects keep their look after a visit to the Projects page", async ({ fake, page }) => {
  seedAll(fake);
  await open(page, fake);
  const look = async () => {
    const dialog = await openEdit(page, "PostgreSQL DBA");
    const css = await dialog.locator(".px-exp-at, .px-exp-at *").evaluateAll((els) =>
      els.map((e) => {
        const c = getComputedStyle(e);
        return [e.className, c.display, c.padding, c.margin, c.border, c.font, c.color].join("|");
      }),
    );
    await press(dialog, "Cancel");
    await expect(dialog).toHaveCount(0);
    return css;
  };
  const before = await look();
  await page.evaluate(() => {
    history.pushState(null, "", "/projects");
    dispatchEvent(new PopStateEvent("popstate"));
  });
  await expect(page.getByRole("heading", { name: "Projects", exact: true })).toBeVisible();
  await page.goBack();
  expect(await look()).toEqual(before);
});

test("only the effort changed while a copy is behind: agent and model are the newest", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  await open(page, fake);
  const dialog = await openEdit(page, "Cache expert");
  const all = expertsAll();
  all.experts[3] = { ...all.experts[3], model: "sonnet" };
  fake.setExpertsAll(all);
  fake.resync();
  await expect(dialog.getByLabel("Model", { exact: true })).toContainText("Sonnet");
  await dialog.getByLabel("Effort", { exact: true }).click();
  await page.getByRole("menuitemradio", { name: "high", exact: true }).click();
  await press(dialog, "Save");
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)).toEqual([
    edit(all.experts[3].id, { agent: { agent: "claude", model: "sonnet", effort: "high" } }),
  ]);
});

test("a picked model the newest agent does not offer goes back to the newest one", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  await open(page, fake);
  const dialog = await openEdit(page, "PostgreSQL DBA");
  const model = dialog.getByLabel("Model", { exact: true });
  await model.click();
  await page.getByRole("menuitemradio", { name: "Sonnet", exact: true }).click();
  const all = expertsAll();
  all.experts[0] = { ...all.experts[0], agent: "codex", model: "gpt-5" };
  fake.setExpertsAll(all);
  fake.resync();
  await expect(dialog.getByLabel("Agent", { exact: true })).toContainText("Codex");
  await expect(model).toContainText(/gpt-5/i);
});

const why = (code: ReasonView["code"]): ReasonView => ({ code, repo: "rb", text: "server words" });

test.describe("refused by the server", () => {
  test.use({ allowed: [/status of (409|503) /] });

  test("a taken name and a project that can't be written keep the input", async ({
    fake,
    page,
  }) => {
    seedAll(fake);
    const all = expertsAll();
    all.experts[1] = { ...all.experts[1], copies: [{ ...all.experts[1].copies[0], git: true }] };
    fake.setExpertsAll(all);
    const waiting = expertSaveRefused("nothing-saved", [
      { project: "alpha", reason: why("write-failed") },
      { project: "beta", reason: why("place-first") },
    ]);
    const refusals = [
      expertSaveRefused("name-taken", [{ project: "alpha", reason: why("name-taken") }]),
      expertSaveRefused("not-writable", [{ project: "beta", reason: why("repo-opening") }]),
      waiting,
      waiting,
    ];
    fake.onExpertSave(() => refusals.shift());
    await open(page, fake);
    const dialog = await openEdit(page, "Release Notes");
    const name = dialog.getByLabel("Name", { exact: true });
    await name.fill("PostgreSQL DBA");
    await toggle(dialog, "beta");
    await press(dialog, "Save");
    await expect(dialog).toContainText("alpha already has an expert with this name.");
    await expect(name).toHaveAttribute("aria-invalid", "true");
    await name.fill("PostgreSQL");
    await expect(name).not.toHaveAttribute("aria-invalid");
    await name.fill("PostgreSQL DBA");
    await press(dialog, "Save");
    await expect(dialog.getByRole("alert")).toHaveText(
      "Not saved: beta can't be changed now, its repo is still opening.",
    );
    await expect(name).toHaveValue("PostgreSQL DBA");
    await expect(box(dialog, "beta")).toBeChecked();
    const failed = "Not saved. alpha: its repo could not be written. beta waits until";
    await toggleGit(dialog, "alpha");
    await press(dialog, "Save");
    await expect(dialog).toContainText(`${failed} git is off in alpha.`);
    await toggle(dialog, "alpha");
    await press(dialog, "Save");
    await expect(dialog).toContainText(`${failed} the expert is removed from alpha.`);
    await expect(box(dialog, "beta")).toBeChecked();
    await expect(dialog).not.toContainText("server words");
  });
});

test("a save that some projects get later closes the form without success", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  fake.onExpertSave((b) => partly(b, "later"));
  await open(page, fake);
  const dialog = await openEdit(page, "PostgreSQL DBA");
  await dialog.getByLabel("Name", { exact: true }).fill("SQL");
  await press(dialog, "Save");
  await expect(dialog).toHaveCount(0);
  await expect(
    page.getByText(
      "Saved, but not everywhere. beta gets the change later: its repo is still opening.",
    ),
  ).toBeVisible();
});

function partly(b: ExpertSave, code: "later" | "failed") {
  const r = expertSaved(b);
  const at = (project: string) =>
    r.projects.find((p) => p.project === project) ?? {
      ...copyDone,
      project,
      git: project === "alpha",
    };
  const beta = { ...at("beta"), code, reason: why("repo-opening") };
  const more = r.projects.filter((p) => p.project !== "alpha" && p.project !== "beta");
  return { status: 200, body: { ...r, complete: false, projects: [at("alpha"), beta, ...more] } };
}
const copyDone: ProjectSaved = {
  project: "",
  did: "edited",
  code: "done",
  reason: null,
  git: true,
  textInRepo: true,
  held: 1,
  repos: 1,
  computer: null,
};

test.describe("Save again", () => {
  test.use({ allowed: [/status of 503 |net::ERR_/] });
  const dba = expertsAll().experts[0].id;
  const add = (project: string) => ({ op: "add", project, git: false });
  const nothing = () =>
    expertSaveRefused("nothing-saved", [{ project: "alpha", reason: why("write-failed") }]);
  const failed = (b: ExpertSave) => partly(b, "failed");
  const PART = "Saved only in part. beta was not changed: its repo is still opening.";
  const NOT = "Not saved. alpha: its repo could not be written.";
  const LOST = /.+/;
  const named = (name: string) => ({ name });

  const rows: {
    title: string;
    create?: boolean;
    replies: (
      | "lost"
      | ((b: ExpertSave) => ReturnType<typeof failed> | ReturnType<typeof nothing>)
    )[];
    says: string | RegExp;
    next?: string;
    stays?: boolean;
    back?: boolean;
    want: { key: number; body: object }[];
  }[] = [
    {
      title: "create in part, unchanged: same request",
      create: true,
      replies: [failed],
      says: PART,
      want: [
        { key: 0, body: { expert: null, name: "A", projects: [add("alpha"), add("beta")] } },
        { key: 0, body: { expert: null, name: "A", projects: [add("alpha"), add("beta")] } },
      ],
    },
    {
      title: "create in part, changed: an edit that adds the failed project",
      create: true,
      replies: [failed],
      says: PART,
      next: "B",
      want: [
        { key: 0, body: { expert: null, name: "A" } },
        { key: 1, body: edit(NEW_EXPERT, named("B"), [add("beta")]) },
      ],
    },
    {
      title: "edit in part, unchanged: same request",
      replies: [failed],
      says: PART,
      want: [
        { key: 0, body: edit(dba, named("A")) },
        { key: 0, body: edit(dba, named("A")) },
      ],
    },
    {
      title: "edit in part, changed: compared with what is done",
      replies: [failed],
      says: PART,
      next: "B",
      want: [
        { key: 0, body: edit(dba, named("A")) },
        { key: 1, body: edit(dba, named("B")) },
      ],
    },
    {
      title: "nothing saved, unchanged: same request",
      replies: [nothing],
      says: NOT,
      want: [
        { key: 0, body: edit(dba, named("A")) },
        { key: 0, body: edit(dba, named("A")) },
      ],
    },
    {
      title: "nothing saved, changed: same kind of request",
      create: true,
      replies: [nothing],
      says: NOT,
      next: "B",
      want: [
        { key: 0, body: { expert: null, name: "A" } },
        { key: 1, body: { expert: null, name: "B", projects: [add("alpha"), add("beta")] } },
      ],
    },
    {
      title: "no answer, unchanged: same request",
      replies: ["lost"],
      says: LOST,
      want: [
        { key: 0, body: edit(dba, named("A")) },
        { key: 0, body: edit(dba, named("A")) },
      ],
    },
    {
      title: "no answer, changed: the old request first, then the change",
      replies: ["lost"],
      says: LOST,
      next: "B",
      want: [
        { key: 0, body: edit(dba, named("A")) },
        { key: 0, body: edit(dba, named("A")) },
        { key: 1, body: edit(dba, named("B")) },
      ],
    },
    {
      title: "no answer, field and tick put back, list shows the stored try: both are still sent",
      replies: ["lost"],
      says: LOST,
      next: "PostgreSQL DBA",
      back: true,
      want: [
        { key: 0, body: edit(dba, named("A"), [{ op: "remove", project: "beta" }]) },
        { key: 0, body: edit(dba, named("A"), [{ op: "remove", project: "beta" }]) },
        { key: 1, body: edit(dba, named("PostgreSQL DBA"), [add("beta")]) },
      ],
    },
    {
      title: "no answer again: nothing more is sent",
      replies: ["lost", "lost"],
      says: LOST,
      next: "B",
      stays: true,
      want: [
        { key: 0, body: edit(dba, named("A")) },
        { key: 0, body: edit(dba, named("A")) },
      ],
    },
  ];
  for (const r of rows)
    test(r.title, async ({ fake, page }) => {
      seedAll(fake);
      const replies = [...r.replies];
      fake.onExpertSave((b) => {
        const f = replies.shift();
        return f === "lost" ? undefined : f?.(b);
      });
      // A dropped socket makes the browser send again by itself; a broken answer does not.
      const send = async () => {
        if (replies[0] === "lost") {
          replies.shift();
          fake.dropNext("POST /api/experts/save");
        }
        await press(dialog, r.create ? "Create expert" : "Save");
      };
      await open(page, fake);
      if (r.create) await press(group(page), "New expert");
      const dialog = r.create
        ? dialogNamed(page, "New expert")
        : await openEdit(page, "PostgreSQL DBA");
      const name = dialog.getByLabel("Name", { exact: true });
      // The form sets its first focus once it is open: typing before that lands in the prompt.
      if (r.create) await expect(dialog.getByLabel("Describe the expert you need")).toBeFocused();
      await name.fill("A");
      if (r.create) await press(dialog, "Select all");
      if (r.back) await toggle(dialog, "beta");
      await send();
      await expect(dialog.getByRole("alert")).toHaveText(r.says);
      if (r.next) await name.fill(r.next);
      if (r.back) {
        await toggle(dialog, "beta");
        const all = expertsAll();
        const [e] = all.experts;
        all.experts[0] = { ...e, name: "A", description: "Stored", copies: [e.copies[0]] };
        fake.setExpertsAll(all);
        fake.resync();
        await expect(dialog.getByLabel("Ask it about")).toHaveValue("Stored");
        await expect(name).toHaveValue("PostgreSQL DBA");
        await expect(box(dialog, "beta")).toBeChecked();
      }
      await send();
      await expect.poll(() => saves(fake).length).toBe(r.want.length);
      if (r.stays) await expect(dialog.getByRole("alert")).toHaveText(r.says);
      else await expect(dialog).toHaveCount(0);
      const got = fake.mutations().filter((m) => m.path === "/api/experts/save");
      const keys = [...new Set(got.map((m) => m.key))];
      expect(got.map((m) => ({ key: keys.indexOf(m.key), body: m.body }))).toMatchObject(r.want);
    });
});

test("closing with unsaved input asks first, and Discard drops it", async ({ fake, page }) => {
  seed(fake, []);
  await open(page, fake);
  await group(page).getByRole("button", { name: "New expert", exact: true }).click();
  const dialog = dialogNamed(page, "New expert");
  await expect(dialog.getByLabel("Describe the expert you need")).toBeFocused();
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
  expect(saves(fake)).toEqual([]);
});

test("the New expert form has no accessibility violations", async ({ fake, page }) => {
  seed(fake, []);
  await open(page, fake);
  await group(page).getByRole("button", { name: "New expert", exact: true }).click();
  await expect(dialogNamed(page, "New expert")).toBeVisible();
  const { violations } = await new AxeBuilder({ page }).withTags(WCAG).analyze();
  expect(violations.map((v) => v.id)).toEqual([]);
});

async function newExpert(page: Page, fake: Fake) {
  seed(fake, []);
  await open(page, fake);
  await group(page).getByRole("button", { name: "New expert", exact: true }).click();
  const dialog = dialogNamed(page, "New expert");
  await expect(dialog.getByLabel("Describe the expert you need")).toBeFocused();
  await dialog.getByLabel("Describe the expert you need").fill("Someone for release notes");
  return dialog;
}
const fillIn = (dialog: ReturnType<typeof dialogNamed>) =>
  dialog.getByRole("button", { name: "Fill in", exact: true });
const stopBtn = (dialog: ReturnType<typeof dialogNamed>) =>
  dialog.getByRole("button", { name: "Stop", exact: true });
const drafts = (fake: Fake) =>
  fake
    .mutations()
    .filter((m) => m.path === "/api/experts/draft")
    .map((m) => m.body as { prompt: string; form: string; expert?: object });
const field = (d: Dialog, name: string) => d.getByLabel(name, { exact: true });
const changeIt = (d: Dialog) => press(d, "Change with AI");
const status = (d: Dialog) => d.locator(".px-ai-bar").getByRole("status");
const marks = (d: Dialog) => d.locator(".px-field__mark");
const DONE = "Claude changed 1 field. Nothing is saved yet.";
const editReply = (fields: Partial<typeof expertDraft>) => ({
  draft: { ...expertDraft, ...fields },
  changed: Object.keys(fields),
});
const usable = (d: Dialog) =>
  d.evaluate((el) =>
    [...el.querySelectorAll<HTMLElement>("button, input, textarea")]
      .filter((x) => !x.matches(":disabled"))
      .map((x) => x.getAttribute("aria-label") ?? x.textContent),
  );

test("Fill in writes the draft into the form and saves nothing", async ({ fake, page }) => {
  const dialog = await newExpert(page, fake);
  await fillIn(dialog).click();
  await expect(dialog.getByLabel("Name", { exact: true })).toHaveValue(expertDraft.name);
  await expect(dialog.getByLabel("Ask it about")).toHaveValue(expertDraft.description);
  await expect(dialog.getByLabel("Instructions", { exact: true })).toHaveValue(
    expertDraft.instructions,
  );
  const [body] = drafts(fake);
  expect(body.prompt).toBe("Someone for release notes");
  expect(body.form).toMatch(/^[0-9a-f-]{36}$/);
  expect(saves(fake)).toEqual([]);
});

test("Fill in writes over a person's own text, focus moves to Stop and back", async ({
  fake,
  page,
}) => {
  const dialog = await newExpert(page, fake);
  await field(dialog, "Name").fill("My own name");
  const run = fake.holdDraft();
  await fillIn(dialog).click();
  await run.started;
  await expect(status(dialog)).toHaveText(
    "Claude is filling in the form. The form is locked until it ends.",
  );
  await expect(stopBtn(dialog)).toBeFocused();
  run.end({ draft: expertDraft });
  await expect(field(dialog, "Name")).toHaveValue(expertDraft.name);
  await expect(field(dialog, "Name")).toHaveAccessibleDescription("AI wrote this");
  await expect(dialog.getByRole("button", { name: "Fill in again", exact: true })).toBeFocused();
});

test("while the AI works only Stop, Cancel and close can be used, and no field is marked", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  await open(page, fake);
  const dialog = await openEdit(page, "PostgreSQL DBA");
  await dialog.getByLabel("What should change?").fill("Cover MySQL");
  const run = fake.holdDraft();
  await changeIt(dialog);
  await run.started;
  await expect(stopBtn(dialog)).toBeFocused();
  expect((await usable(dialog)).sort()).toEqual(["Cancel", "Close", "Stop"]);
  await expect(marks(dialog)).toHaveCount(0);
  await stopBtn(dialog).click();
  await run.closed;
  await expect(status(dialog)).toHaveText("Stopped. Claude changed nothing.");
  await expect(field(dialog, "Name")).toBeEnabled();
  await expect(field(dialog, "Name")).toHaveValue("PostgreSQL DBA");
  await expect(dialog.getByRole("button", { name: "Save", exact: true })).toBeEnabled();
  await expect(dialog.getByRole("button", { name: "Change with AI", exact: true })).toBeFocused();
});

test("Edit sends the form's texts, marks and saves only what changed, and an edit takes the mark", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  await open(page, fake);
  const dialog = await openEdit(page, "PostgreSQL DBA");
  await dialog.getByLabel("What should change?").fill("Cover MySQL");
  const run = fake.holdDraft();
  await changeIt(dialog);
  await run.started;
  const [e] = expertsAll().experts;
  expect(drafts(fake)[0].expert).toEqual({
    name: e.name,
    description: e.description,
    instructions: e.instructions,
    agent: "claude",
    model: "opus",
    effort: null,
  });
  const input = await field(dialog, "Instructions").elementHandle();
  const same = () => field(dialog, "Instructions").evaluate((el, was) => el === was, input);
  run.end(editReply({ description: "Also MySQL", instructions: "Both." }));
  await expect(status(dialog)).toHaveText(
    "Claude changed 2 fields. Nothing is saved yet. Ask it about, Instructions",
  );
  await expect(marks(dialog)).toHaveCount(2);
  expect(await same()).toBe(true);
  await expect(field(dialog, "Name")).toHaveValue("PostgreSQL DBA");
  await field(dialog, "Instructions").press("End");
  await page.keyboard.type(" Yes.");
  await expect(field(dialog, "Instructions")).toHaveValue("Both. Yes.");
  await expect(field(dialog, "Instructions")).toBeFocused();
  await expect(marks(dialog)).toHaveCount(1);
  expect(await same()).toBe(true);
  await expect(field(dialog, "Ask it about")).toHaveAccessibleDescription(/^AI changed this/);
  await press(dialog, "Save");
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)).toEqual([
    edit(e.id, { description: "Also MySQL", instructions: "Both. Yes." }),
  ]);
});

test("Undo brings back the form from before the run: own text, ticks, and over later typing", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  await open(page, fake);
  const dialog = await openEdit(page, "PostgreSQL DBA");
  await dialog.getByLabel("What should change?").fill("Cover MySQL");
  await field(dialog, "Ask it about").fill("My own line");
  await toggleGit(dialog, "beta");
  const run = fake.holdDraft();
  await changeIt(dialog);
  await run.started;
  run.end(editReply({ description: "Also MySQL" }));
  await expect(status(dialog)).toContainText(DONE);
  await expect(field(dialog, "Ask it about")).toHaveValue("Also MySQL");
  await field(dialog, "Ask it about").fill("Typed after");
  await field(dialog, "Name").fill("Typed after");
  await toggle(dialog, "beta");
  const all = expertsAll();
  all.experts[0] = { ...all.experts[0], instructions: "Newest text" };
  fake.setExpertsAll(all);
  fake.resync();
  await expect(field(dialog, "Instructions")).toHaveValue("Newest text");
  await expect(status(dialog)).toContainText(DONE);
  // The resync opens the stream again; the form can be written once it is back.
  await expect(dialog.getByRole("button", { name: "Change again", exact: true })).toBeEnabled();
  await press(dialog, "Undo");
  await expect(status(dialog)).toHaveText(
    "Undone. The form is as it was before Claude changed it.",
  );
  await expect(dialog.getByRole("button", { name: "Change with AI", exact: true })).toBeFocused();
  await expect(field(dialog, "Ask it about")).toHaveValue("My own line");
  await expect(field(dialog, "Name")).toHaveValue("PostgreSQL DBA");
  await expect(field(dialog, "Instructions")).toHaveValue("Newest text");
  await expect(git(dialog, "beta")).toBeChecked();
  await expect(marks(dialog)).toHaveCount(0);
  await expect(dialog.getByLabel("What should change?")).toHaveValue("Cover MySQL");
  await press(dialog, "Save");
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)).toEqual([
    edit(all.experts[0].id, { description: "My own line" }, [
      { op: "git", project: "beta", git: true },
    ]),
  ]);
});

test("Undo after a save in part unticks and puts back git choices saved after the run", async ({
  fake,
  page,
}) => {
  seedAll(fake);
  const all = expertsAll();
  const [, expert] = all.experts;
  all.projects.push({ project: "gamma", reason: null });
  fake.setExpertsAll(all);
  const replies = [(b: ExpertSave) => partly(b, "failed")];
  fake.onExpertSave((b) => replies.shift()?.(b));
  await open(page, fake);
  const dialog = await openEdit(page, "Release Notes");
  await dialog.getByLabel("What should change?").fill("Cover MySQL");
  const run = fake.holdDraft();
  await changeIt(dialog);
  await run.started;
  run.end(editReply({ description: "Also MySQL" }));
  await expect(status(dialog)).toContainText(DONE);
  await toggleGit(dialog, "alpha");
  await toggle(dialog, "beta");
  await toggle(dialog, "gamma");
  await press(dialog, "Save");
  await expect(dialog.getByRole("alert")).toContainText("Saved only in part.");
  await press(dialog, "Undo");
  await expect(box(dialog, "gamma")).not.toBeChecked();
  await expect(box(dialog, "alpha")).toBeChecked();
  await expect(git(dialog, "alpha")).not.toBeChecked();
  await expect(box(dialog, "beta")).not.toBeChecked();
  await press(dialog, "Save");
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)[1]).toEqual(
    edit(expert.id, { description: expert.description }, [
      { op: "git", project: "alpha", git: false },
      { op: "remove", project: "gamma" },
    ]),
  );
});

for (const [size, was, text] of [
  ["longer", "Short.", "A line of text.\n".repeat(40)],
  ["shorter", "One line.\n".repeat(8), "Short."],
])
  test(`the form keeps its height before, during and after a run with a ${size} text`, async ({
    fake,
    page,
  }) => {
    // Room to grow: at the usual height the dialog is full and any text fits the same.
    await page.setViewportSize({ width: page.viewportSize()?.width ?? 1440, height: 1300 });
    seedAll(fake);
    const all = expertsAll();
    all.experts[0] = { ...all.experts[0], instructions: was };
    fake.setExpertsAll(all);
    await open(page, fake);
    const dialog = await openEdit(page, "PostgreSQL DBA");
    await dialog.getByLabel("What should change?").fill("Cover MySQL");
    const height = () =>
      dialog.evaluate(async (el) => {
        const ends = el
          .getAnimations({ subtree: true })
          .filter((a) => a.effect?.getComputedTiming().iterations !== Infinity);
        await Promise.allSettled(ends.map((a) => a.finished));
        return el.getBoundingClientRect().height;
      });
    const before = await height();
    const run = fake.holdDraft();
    await changeIt(dialog);
    await run.started;
    await expect(stopBtn(dialog)).toBeFocused();
    expect(await height()).toBe(before);
    run.end(editReply({ instructions: text }));
    await expect(status(dialog)).toContainText(DONE);
    expect(await height()).toBe(before);
    await press(dialog, "Undo");
    await expect(status(dialog)).toContainText("Undone.");
    expect(await height()).toBe(before);
  });

test.describe("reduce motion", () => {
  test.use({ contextOptions: { reducedMotion: "reduce" } });

  test("no cover on written fields, the border of the bar is there and still", async ({
    fake,
    page,
  }) => {
    seedAll(fake);
    await open(page, fake);
    const dialog = await openEdit(page, "PostgreSQL DBA");
    await dialog.getByLabel("What should change?").fill("Cover MySQL");
    const run = fake.holdDraft();
    await changeIt(dialog);
    await run.started;
    await expect(stopBtn(dialog)).toBeFocused();
    const moving = () => dialog.evaluate((el) => el.getAnimations({ subtree: true }).length);
    const pseudo = (sel: string, at: string) =>
      dialog.locator(sel).evaluate((el, at) => getComputedStyle(el, at).content, at);
    expect(await pseudo(".px-ai-bar", "::before")).toBe('""');
    expect(await moving()).toBe(0);
    run.end(editReply({ instructions: "Both." }));
    await expect(marks(dialog)).toHaveCount(1);
    expect(await pseudo('[data-ai="wrote"] .px-field__box', "::after")).toBe("none");
    expect(await moving()).toBe(0);
  });
});

test("Stop ends the request and Fill in works again", async ({ fake, page }) => {
  const dialog = await newExpert(page, fake);
  const run = fake.holdDraft();
  await fillIn(dialog).click();
  await run.started;
  await stopBtn(dialog).click();
  await run.closed;
  await expect(fillIn(dialog)).toBeFocused();
  await expect(dialog.getByLabel("Name", { exact: true })).toHaveValue("");
  await fillIn(dialog).click();
  await expect(dialog.getByLabel("Name", { exact: true })).toHaveValue(expertDraft.name);
  const [a, b] = drafts(fake);
  expect(b.form).toBe(a.form);
});

test("closing the form ends the request", async ({ fake, page }) => {
  const dialog = await newExpert(page, fake);
  const run = fake.holdDraft();
  await fillIn(dialog).click();
  await run.started;
  await dialog.getByRole("button", { name: "Cancel", exact: true }).click();
  await page
    .getByRole("dialog", { name: "Discard changes?", exact: true })
    .getByRole("button", { name: "Discard", exact: true })
    .click();
  await run.closed;
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)).toEqual([]);
});

test("a second Fill in with nothing to change says so", async ({ fake, page }) => {
  const dialog = await newExpert(page, fake);
  await fillIn(dialog).click();
  await expect(dialog.getByLabel("Name", { exact: true })).toHaveValue(expertDraft.name);
  await press(dialog, "Fill in again");
  await expect(status(dialog)).toHaveText("Nothing changed. What you entered stays.");
  await expect(dialog.getByRole("button", { name: "Undo", exact: true })).toHaveCount(0);
  await expect(dialog.getByLabel("Name", { exact: true })).toHaveValue(expertDraft.name);
});

test.describe("Fill in fails", () => {
  test.use({ allowed: [/status of (409|503) /] });

  const cases: { cause: string; text: string; run: (fake: Fake) => void }[] = [
    {
      cause: "claude missing",
      text: "Pernix can't find Claude. If it is installed, run pernix daemon install again.",
      run: (fake) =>
        fake.onExpertDraft(() => ({
          status: 503,
          body: {
            kind: "agent-missing",
            detail: { unavailable: { reason: "claude" } },
            message: "claude missing",
          },
        })),
    },
    {
      cause: "agent left the list",
      text: "Form help no longer works with Codex. Choose another agent in Settings.",
      run: (fake) =>
        fake.onExpertDraft(() => ({
          status: 409,
          body: {
            kind: "ai-help-agent",
            detail: { unavailable: { reason: "codex" } },
            message: "codex",
          },
        })),
    },
    {
      cause: "another run",
      text: "Another fill-in is running. Try again when it ends.",
      run: (fake) =>
        fake.onExpertDraft(() => ({
          status: 409,
          body: { kind: "draft-busy", detail: {}, message: "busy" },
        })),
    },
    {
      cause: "run cannot start",
      text: "Couldn't fill in the form. Try again or fill it in yourself.",
      run: (fake) =>
        fake.onExpertDraft(() => ({
          status: 503,
          body: {
            kind: "unavailable",
            detail: { unavailable: { reason: "draft" } },
            message: "unavailable",
          },
        })),
    },
    {
      cause: "signed out",
      text: "Claude is signed out on this computer. Sign in and try again.",
      run: (fake) => {
        const r = fake.holdDraft();
        void r.started.then(() => r.end({ error: "signed-out", agent: "claude" }));
      },
    },
    {
      cause: "failed",
      text: "Claude couldn't fill in the form. Try again or check Form help in Settings.",
      run: (fake) => {
        const r = fake.holdDraft();
        void r.started.then(() => r.end({ error: "failed", agent: "claude" }));
      },
    },
    {
      cause: "too old",
      text: "Codex is too old for Form help. Update Codex and try again.",
      run: (fake) => {
        const r = fake.holdDraft();
        void r.started.then(() => r.end({ error: "too-old", agent: "codex" }));
      },
    },
    {
      cause: "bad reply",
      text: "Claude's reply didn't fit the form. Try again or fill it in yourself.",
      run: (fake) => {
        const r = fake.holdDraft();
        void r.started.then(() => r.end({ error: "bad-reply", agent: "claude" }));
      },
    },
    {
      cause: "lost connection",
      text: "Lost the connection to Pernix. Try again.",
      run: (fake) => {
        const r = fake.holdDraft();
        void r.started.then(() => r.end());
      },
    },
  ];
  for (const c of cases)
    test(`${c.cause}: its text, prompt and fields stay, retry works`, async ({ fake, page }) => {
      const dialog = await newExpert(page, fake);
      await dialog.getByLabel("Name", { exact: true }).fill("Kept");
      c.run(fake);
      await fillIn(dialog).click();
      await expect(dialog.getByRole("alert")).toHaveText(c.text);
      await expect(dialog.getByLabel("Describe the expert you need")).toHaveValue(
        "Someone for release notes",
      );
      await expect(dialog.getByLabel("Name", { exact: true })).toHaveValue("Kept");
      await expect(dialog.getByLabel("Ask it about")).toHaveValue("");
      fake.onExpertDraft(() => undefined);
      await fillIn(dialog).click();
      await expect(dialog.getByLabel("Ask it about")).toHaveValue(expertDraft.description);
      await expect(dialog.getByRole("alert")).toHaveCount(0);
    });
});

test("help names the agent that is set", async ({ fake, page }) => {
  fake.setAiHelp({ agent: "codex", model: null, effort: null });
  const dialog = await newExpert(page, fake);
  await expect(
    dialog.getByText("Codex fills in the form. You can change anything before you save."),
  ).toBeVisible();
});

test.describe("setting cannot be read", () => {
  test.use({ allowed: [/status of 500/] });

  test("help says AI", async ({ fake, page }) => {
    fake.onAiHelpRead(() => ({ status: 500, body: { kind: "store", detail: {}, message: "x" } }));
    const dialog = await newExpert(page, fake);
    await expect(
      dialog.getByText("AI fills in the form. You can change anything before you save."),
    ).toBeVisible();
  });
});

test("an error names the agent of its line, even when the setting changed during the run", async ({
  fake,
  page,
}) => {
  const dialog = await newExpert(page, fake);
  const r = fake.holdDraft();
  await fillIn(dialog).click();
  await r.started;
  fake.setAiHelp({ agent: "codex", model: null, effort: null });
  r.end({ error: "failed", agent: "claude" });
  await expect(dialog.getByRole("alert")).toHaveText(
    "Claude couldn't fill in the form. Try again or check Form help in Settings.",
  );
});

test.describe("Change with AI fails", () => {
  test.use({ allowed: [/status of 400 /] });

  const line = (error: string) => (fake: Fake) => fake.setDraftLine({ error, agent: "claude" });
  const TOO_LONG =
    "Too long for Codex (over 25,000 characters). Edit by hand, or choose Claude in Form help.";
  const cases: [string, string, (fake: Fake) => void][] = [
    [
      "over 5 minutes",
      "Claude took longer than 5 minutes. Ask for a smaller change, or edit the fields yourself.",
      line("timed-out"),
    ],
    [
      "bad reply",
      "Claude's reply didn't fit the form. Try again or change it yourself.",
      line("bad-reply"),
    ],
    [
      "failed",
      "Claude couldn't change the form. Try again or check Form help in Settings.",
      line("failed"),
    ],
    [
      "too long",
      TOO_LONG,
      (fake) =>
        fake.onExpertDraft(() => ({
          status: 400,
          body: {
            kind: "bad-request",
            detail: { "bad-request": { field: "instructions", reason: TOO_LONG } },
            message: TOO_LONG,
          },
        })),
    ],
  ];
  for (const [cause, text, fail] of cases)
    test(`${cause}: its text, fields stay`, async ({ fake, page }) => {
      seedAll(fake);
      fail(fake);
      await open(page, fake);
      const dialog = await openEdit(page, "PostgreSQL DBA");
      await dialog.getByLabel("What should change?").fill("Cover MySQL");
      await changeIt(dialog);
      await expect(dialog.getByRole("alert")).toHaveText(text);
      await expect(field(dialog, "Name")).toHaveValue("PostgreSQL DBA");
      await expect(marks(dialog)).toHaveCount(0);
      await expect(
        dialog.getByRole("button", { name: "Change with AI", exact: true }),
      ).toBeFocused();
    });
});

test("the form has no accessibility violations at work and done", async ({ fake, page }) => {
  const dialog = await newExpert(page, fake);
  const run = fake.holdDraft();
  await fillIn(dialog).click();
  await run.started;
  await expect(stopBtn(dialog)).toBeFocused();
  const atWork = await new AxeBuilder({ page }).withTags(WCAG).analyze();
  expect(atWork.violations.map((v) => v.id)).toEqual([]);
  run.end({ draft: expertDraft });
  await expect(marks(dialog).first()).toBeVisible();
  await dialog.evaluate((el) =>
    Promise.all(el.getAnimations({ subtree: true }).map((a) => a.finished)),
  );
  const done = await new AxeBuilder({ page }).withTags(WCAG).analyze();
  expect(done.violations.map((v) => v.id)).toEqual([]);
});

const globalCommands = (fake: Fake) =>
  fake
    .mutations()
    .filter((m) => m.path === "/api/experts/commands")
    .map((m) => m.body);

test("a global expert is edited and removed as a global one", async ({ fake, page }) => {
  seed(fake);
  fake.setGlobalExperts(settingsGlobalExperts());
  await open(page, fake);
  const form = await openEdit(page, "Mongo DBA");
  await expect(form).toContainText("Now: all projects on this computer, not in git");
  await form.getByLabel("Ask it about").fill("Ask it about shards");
  await form.getByRole("button", { name: "Save", exact: true }).click();
  await expect(form).toHaveCount(0);
  const dialog = await askRemove(page, "Mongo DBA");
  await expect(dialog).toContainText(
    "It goes away for all projects on this computer. Past chats stay on their items.",
  );
  await dialog.getByRole("button", { name: "Remove", exact: true }).click();
  await expect(row(page, "Mongo DBA")).toHaveCount(0);
  const expert = settingsGlobalExperts()[1].id;
  expect(globalCommands(fake)).toEqual([
    { kind: "edit-expert", expert, description: "Ask it about shards" },
    { kind: "rm-expert", expert },
  ]);
  expect(saves(fake)).toEqual([]);
});

test("with no project, global experts are listed and New expert says what it needs", async ({
  fake,
  page,
}) => {
  fake.setSystem({ ...systemHealthy, projects: [] });
  fake.setGlobalExperts(settingsGlobalExperts());
  await open(page, fake);
  await expect(
    row(page, "Mongo DBA").getByRole("button", { name: "Edit", exact: true }),
  ).toBeEnabled();
  await expect(group(page).getByRole("button", { name: "New expert", exact: true })).toBeDisabled();
  await expect(group(page)).toContainText("A new expert needs a project on the board first.");
});

test("the open list reads global experts again after a resync", async ({ fake, page }) => {
  seed(fake);
  fake.setGlobalExperts(settingsGlobalExperts());
  await open(page, fake);
  await expect(row(page, "Mongo DBA")).toBeVisible();
  fake.setGlobalExperts(settingsGlobalExperts().filter((e) => e.name !== "Mongo DBA"));
  fake.resync();
  await expect(row(page, "Mongo DBA")).toHaveCount(0);
  await expect(row(page, "Release Notes")).toBeVisible();
});

const NONE_OFFERED = "None offered";

test("New expert offers the four agents experts run on", async ({ fake, page }) => {
  fake.onAgents(() => ({ status: 200, body: expertMatrix() }));
  seed(fake, []);
  await open(page, fake);
  await group(page).getByRole("button", { name: "New expert", exact: true }).click();
  const dialog = dialogNamed(page, "New expert");
  await expect(dialog.getByLabel("Describe the expert you need")).toBeFocused();
  await dialog.getByLabel("Agent", { exact: true }).click();
  await expect(page.getByRole("menuitemradio")).toHaveText([
    "Claude",
    "Codex",
    "OpenCode",
    "Antigravity",
  ]);
});

test("an agent with no models is saved without one, and its locked fields stay side by side and fit", async ({
  fake,
  page,
}, testInfo) => {
  // Codex, OpenCode and Antigravity take own names (custom-models D16): Claude with no models keeps the locked fields.
  const [claude, ...rest] = expertMatrix().agents;
  fake.onAgents(() => ({
    status: 200,
    body: { ...expertMatrix(), agents: [{ ...claude, models: [] }, ...rest] },
  }));
  seed(fake, []);
  await open(page, fake);
  await group(page).getByRole("button", { name: "New expert", exact: true }).click();
  const dialog = dialogNamed(page, "New expert");
  await expect(dialog.getByLabel("Describe the expert you need")).toBeFocused();
  await dialog.getByLabel("Name", { exact: true }).fill("Schema Advisor");
  await dialog.getByLabel("Ask it about").fill("Ask it about schemas");
  await dialog.getByLabel("Instructions", { exact: true }).fill("You review schemas.");
  // The form starts on the default expert entry: away and back clears its model and effort.
  for (const name of [/^Codex/, /^Claude/]) {
    await dialog.getByLabel("Agent", { exact: true }).click();
    await page.getByRole("menuitemradio").filter({ hasText: name }).click();
  }
  const field = (k: string) => dialog.locator(`[data-field="${k}"]`);
  // The locked texts are read-only input values, and one helper line sits below the fields.
  await expect(field("model").locator("input")).toHaveValue(NONE_OFFERED);
  await expect(field("effort").locator("input")).toHaveValue(NONE_OFFERED);
  await expect(dialog.locator(".px-pickers__helper")).toHaveText(
    "Orca lists no models for Claude.",
  );
  const [agent, model, effort, helper] = await Promise.all([
    ...["agent", "model", "effort"].map((k) => field(k).boundingBox()),
    dialog.locator(".px-pickers__helper").boundingBox(),
  ]);
  expect(agent && model && effort && helper).toBeTruthy();
  if (!agent || !model || !effort || !helper) return;
  // Phone: Agent on its own row, Model and Effort share the next one. Desktop: all three share one row.
  if (testInfo.project.name === "mobile")
    expect(model.y).toBeGreaterThanOrEqual(agent.y + agent.height);
  else expect(Math.abs(agent.y - model.y)).toBeLessThan(1);
  expect(Math.abs(effort.y - model.y)).toBeLessThan(1);
  expect(helper.y).toBeGreaterThanOrEqual(effort.y + effort.height);
  // The text fits the field's room between its padding, so no end is cut.
  for (const k of ["model", "effort"])
    expect(
      await field(k)
        .locator("input")
        .evaluate((el: HTMLInputElement) => {
          const cs = getComputedStyle(el);
          const ctx = document.createElement("canvas").getContext("2d");
          if (!ctx) return false;
          ctx.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
          const room = el.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
          return ctx.measureText(el.value).width <= room;
        }),
    ).toBe(true);
  await dialog.getByRole("button", { name: "Create expert", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(saves(fake)).toMatchObject([
    { name: "Schema Advisor", agent: { agent: "claude", model: null, effort: null } },
  ]);
});

test.describe("a failed first agent list read", () => {
  test.use({ allowed: [/status of 503 /] });
  test("Retry fills the form too: only expert agents, with the default model", async ({
    fake,
    page,
  }) => {
    let ok = false;
    const other = { name: "gemini", label: "Gemini", isDefault: false, expert: false, models: [] };
    fake.onAgents(() =>
      ok
        ? { status: 200, body: { ...expertMatrix(), agents: [...expertMatrix().agents, other] } }
        : { status: 503, body: { error: "unavailable" } },
    );
    seed(fake, []);
    await open(page, fake);
    await group(page).getByRole("button", { name: "New expert", exact: true }).click();
    const dialog = dialogNamed(page, "New expert");
    const retry = dialog.getByRole("button", { name: "Retry", exact: true });
    await expect(retry).toBeVisible();
    ok = true;
    await retry.click();
    await expect(dialog.getByLabel("Model", { exact: true })).toContainText("Opus");
    await dialog.getByLabel("Agent", { exact: true }).click();
    await expect(page.getByRole("menuitemradio")).toHaveText([
      "Claude",
      "Codex",
      "OpenCode",
      "Antigravity",
    ]);
  });
});
