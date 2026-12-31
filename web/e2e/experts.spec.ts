import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import {
  expertDraft,
  expertMatrix,
  expertRemoved,
  expertSaveRefused,
  expertsAll,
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
    "Removed from alpha on this computer. Its repo isn't open on this computer. If the expert is in git there, it comes back.",
  );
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
  await expect(rows.locator("strong")).toHaveText(["PostgreSQL DBA", "Mongo DBA"]);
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

test("a row says which project is behind, and why", async ({ fake, page }) => {
  seedAll(fake);
  const all = expertsAll();
  all.experts[2].copies[0].reason = { code: "repo-closed", repo: "repo-b1", text: "server words" };
  fake.setExpertsAll(all);
  await open(page, fake);
  await expect(row(page, "Mongo DBA")).toContainText(
    "beta gets the last change later: its repo isn't open on this computer.",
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
    "Can't load the experts of gamma. Experts above may be there too.",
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
      "beta can't be changed: its repo isn't open on this computer. You can untick single projects in Edit.",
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
const sent = (fake: Fake) =>
  fake
    .mutations()
    .filter((m) => m.path === "/api/project/commands")
    .map((m) => m.body);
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
  expect(sent(fake)).toEqual([
    {
      kind: "add-expert",
      git: true,
      name: "Release Notes",
      description: "Ask it about release notes",
      instructions: "You write release notes in plain words.",
      agent: { agent: "claude", model: "opus", effort: "medium" },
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
    agent: { agent: "claude", model: "sonnet", effort: null },
  });
  await expect(row(page, "PostgreSQL Expert")).toContainText("Sonnet");
});

test("an edit that changes only the description sends only the description", async ({
  fake,
  page,
}) => {
  seed(fake);
  await open(page, fake);
  await row(page, "PostgreSQL DBA").getByRole("button", { name: "Edit", exact: true }).click();
  const dialog = dialogNamed(page, "Edit expert");
  await dialog.getByLabel("Ask it about").fill("Ask it about index design");
  await dialog.getByRole("button", { name: "Save", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(sent(fake)).toEqual([
    {
      kind: "edit-expert",
      expert: settingsExperts()[0].id,
      description: "Ask it about index design",
    },
  ]);
});

test("a list read again while the form is open does not make its fields changed", async ({
  fake,
  page,
}) => {
  seed(fake);
  await open(page, fake);
  await row(page, "PostgreSQL DBA").getByRole("button", { name: "Edit", exact: true }).click();
  const dialog = dialogNamed(page, "Edit expert");
  await dialog.getByLabel("Ask it about").fill("Ask it about index design");
  const [expert] = settingsExperts();
  fake.setProject(projectRow.name, projectView({ experts: [{ ...expert, model: "sonnet" }] }));
  fake.resync();
  await expect(row(page, "PostgreSQL DBA")).toContainText("Sonnet");
  await dialog.getByRole("button", { name: "Save", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(sent(fake)).toEqual([
    { kind: "edit-expert", expert: expert.id, description: "Ask it about index design" },
  ]);
});

test("Save with nothing changed sends nothing and closes the form", async ({ fake, page }) => {
  seed(fake);
  await open(page, fake);
  await row(page, "PostgreSQL DBA").getByRole("button", { name: "Edit", exact: true }).click();
  const dialog = dialogNamed(page, "Edit expert");
  await dialog.getByLabel("Name", { exact: true }).fill("PostgreSQL DBA!");
  await dialog.getByLabel("Name", { exact: true }).fill("PostgreSQL DBA");
  await dialog.getByRole("button", { name: "Save", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(sent(fake)).toEqual([]);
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

async function newExpert(page: Page, fake: Fake) {
  seed(fake, []);
  await open(page, fake);
  await group(page).getByRole("button", { name: "New expert", exact: true }).click();
  const dialog = dialogNamed(page, "New expert");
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
    .map((m) => m.body as { prompt: string; form: string });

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
  expect(sent(fake)).toEqual([]);
});

test("a field typed while filling in stays, focus moves to Stop and back", async ({
  fake,
  page,
}) => {
  const dialog = await newExpert(page, fake);
  const run = fake.holdDraft();
  await fillIn(dialog).click();
  await run.started;
  await expect(dialog.getByRole("status").filter({ hasText: "Filling in…" })).toBeVisible();
  await expect(stopBtn(dialog)).toBeFocused();
  await dialog.getByLabel("Name", { exact: true }).fill("My own name");
  await stopBtn(dialog).focus();
  run.end({ draft: expertDraft });
  await expect(dialog.getByLabel("Ask it about")).toHaveValue(expertDraft.description);
  await expect(dialog.getByLabel("Name", { exact: true })).toHaveValue("My own name");
  await expect(fillIn(dialog)).toBeFocused();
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
  expect(sent(fake)).toEqual([]);
});

test("a second Fill in with nothing to change says so", async ({ fake, page }) => {
  const dialog = await newExpert(page, fake);
  await fillIn(dialog).click();
  await expect(dialog.getByLabel("Name", { exact: true })).toHaveValue(expertDraft.name);
  await fillIn(dialog).click();
  await expect(dialog.getByRole("status")).toHaveText("Nothing changed. What you entered stays.");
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
      text: "AI help no longer works with Codex. Choose another agent in Settings.",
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
      text: "Claude couldn't fill in the form. Try again or check AI help in Settings.",
      run: (fake) => {
        const r = fake.holdDraft();
        void r.started.then(() => r.end({ error: "failed", agent: "claude" }));
      },
    },
    {
      cause: "too old",
      text: "Codex is too old for AI help. Update Codex and try again.",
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
    "Claude couldn't fill in the form. Try again or check AI help in Settings.",
  );
});

test("the form has no accessibility violations while filling in", async ({ fake, page }) => {
  const dialog = await newExpert(page, fake);
  const run = fake.holdDraft();
  await fillIn(dialog).click();
  await run.started;
  await expect(stopBtn(dialog)).toBeFocused();
  const { violations } = await new AxeBuilder({ page }).withTags(WCAG).analyze();
  expect(violations.map((v) => v.id)).toEqual([]);
  run.end({ draft: expertDraft });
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
  await row(page, "Mongo DBA").getByRole("button", { name: "Edit", exact: true }).click();
  const form = dialogNamed(page, "Edit expert");
  await expect(form).toContainText("For all projects on this computer.");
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
  expect([...sent(fake), ...saves(fake)]).toEqual([]);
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
  expect(sent(fake)).toEqual([
    {
      kind: "add-expert",
      git: true,
      name: "Schema Advisor",
      description: "Ask it about schemas",
      instructions: "You review schemas.",
      agent: { agent: "claude", model: null, effort: null },
    },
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
