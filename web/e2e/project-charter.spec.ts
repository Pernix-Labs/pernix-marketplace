import type { Page } from "@playwright/test";
import type { CharterView, SystemStatus } from "../src/api";
import {
  boardOf,
  charterView,
  PROJECT_KEY,
  projectRow,
  projectView,
  SYS_NOW,
  systemProjects,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend<{ allowed: RegExp | null }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  allowed: async ({}, use) => use(null),
  page: async ({ context, allowed }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => !allowed?.test(e)),
      "console errors",
    ).toEqual([]);
  },
});

const NAME = projectRow.name;
const sys = {
  ...systemProjects,
  repos: [{ ...systemProjects.repos[2], repo: "repo-s1", name: "repo-s1", project: NAME }],
  projects: [...systemProjects.projects, projectRow],
} satisfies SystemStatus;
const READ = `GET /api/project?project=${NAME}`;
const POST = `POST /api/project/commands?project=${NAME}`;
const FOREMAN = { agent: { handle: "fm-1", agent: "claude", model: "opus", foreman: true } };

async function open(page: Page, fake: Fake) {
  fake.setBoard(boardOf(4));
  fake.setSystem(sys);
  await page.clock.setFixedTime(SYS_NOW);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/project?p=${PROJECT_KEY}`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await expect(card(page).locator(".px-proj__meta").first()).toBeVisible();
}
const card = (page: Page) => page.getByRole("region", { name: "Charter", exact: true });
const body = (page: Page) => card(page).locator(":scope > .px-proj__charter");
const box = (page: Page) => card(page).getByRole("textbox", { name: "Charter" });
const save = (page: Page) => card(page).getByRole("button", { name: "Save", exact: true });
const saves = (fake: Fake) =>
  fake
    .mutations()
    .filter((m) => m.path === "/api/project/commands")
    .map((m) => ({ key: m.key, body: m.body }));
const loser = (n: number, o: Partial<CharterView> = {}) =>
  charterView(1, {
    rev: `pe_l${n.toString(16).padStart(9, "0")}`,
    text: `Lost ${n}`,
    html: `<p>Lost ${n}</p>`,
    ...o,
  });

test("edit charter: Write/Preview, Save sends base and one key per opening, view changes from reread", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await card(page).getByRole("button", { name: "Edit charter" }).click();
  await expect(box(page)).toHaveValue("Charter version 1");
  await expect(box(page)).toBeFocused();
  await card(page).getByRole("button", { name: "Preview" }).click();
  await card(page).getByRole("button", { name: "Write" }).click();
  await box(page).fill("New charter");
  fake.onProjectCommand(() => "destroy");
  await save(page).click();
  await expect(card(page).getByRole("alert")).toHaveText("Couldn't save. Try again.");
  await expect(box(page)).toHaveValue("New charter");
  fake.onProjectCommand(() => undefined);
  await save(page).click();
  await expect(body(page)).toHaveText("New charter");
  await expect(card(page)).toContainText("Version 2 · saved by you");
  // Chrome itself resends a POST whose socket closed empty, so the lost attempt may log more than once.
  const sent = saves(fake);
  expect(sent.length).toBeGreaterThanOrEqual(2);
  for (const x of sent) expect(x).toEqual(sent[0]);
  expect(sent[0].body).toEqual({
    kind: "save-charter",
    base: charterView(1).rev,
    text: "New charter",
  });
  expect(fake.requests.lastIndexOf(READ)).toBeGreaterThan(fake.requests.lastIndexOf(POST));
  await card(page).getByRole("button", { name: "Edit charter" }).click();
  await box(page).fill("Third");
  await save(page).click();
  await expect(body(page)).toHaveText("Third");
  const last = saves(fake).at(-1);
  expect(last?.key).not.toBe(sent[0].key);
});

test("charter empty: write the first charter (H, writable)", async ({ fake, page }) => {
  fake.setProject(NAME, projectView({ charter: undefined }));
  await open(page, fake);
  await expect(card(page)).toContainText("No charter yet");
  await card(page).getByRole("button", { name: "Write the charter" }).click();
  await expect(save(page)).toBeDisabled();
  await box(page).fill("First words");
  await save(page).click();
  await expect(body(page)).toHaveText("First words");
  await expect(card(page)).toContainText("Version 1 · saved by you");
  expect(saves(fake).map((s) => s.body)).toEqual([
    { kind: "save-charter", base: null, text: "First words" },
  ]);
});

test.describe("stale-charter 409", () => {
  test.use({ allowed: /status of 409 / });
  test("stale save keeps draft, shows current beside it", async ({ fake, page }) => {
    await open(page, fake);
    await card(page).getByRole("button", { name: "Edit charter" }).click();
    await box(page).fill("My draft");
    // The other save lands between the pre-save read and the POST: the daemon refuses it stale.
    fake.onProjectCommand((name) => {
      fake.setProject(name, projectView({ charter: charterView(2, { html: "<p>Theirs</p>" }) }));
      fake.onProjectCommand(() => undefined);
      return undefined;
    });
    await save(page).click();
    await expect(card(page).getByRole("alert")).toContainText(
      "The charter changed since you opened it.",
    );
    await expect(box(page)).toHaveValue("My draft");
    await expect(save(page)).toBeDisabled();
    await card(page).getByRole("button", { name: "Show current version" }).click();
    const cur = card(page).getByRole("region", { name: "Current version" });
    await expect(cur.locator(".px-proj__charter")).toHaveText("Theirs");
    await expect(cur).toContainText("Version 2");
    await expect(box(page)).toHaveValue("My draft");
    await card(page).getByRole("button", { name: "Use my draft on the current version" }).click();
    await save(page).click();
    await expect(body(page)).toHaveText("My draft");
    await expect(card(page)).toContainText("Version 3 · saved by you");
    const sent = saves(fake);
    expect(sent.map((s) => (s.body as { base: string }).base)).toEqual([
      charterView(1).rev,
      charterView(2).rev,
    ]);
    expect(sent[1].key).not.toBe(sent[0].key);
  });
});

test("conflicts shown in full before Save; Save resolves every shown conflict", async ({
  fake,
  page,
}) => {
  const a = loser(1, { by: FOREMAN });
  const b = loser(2);
  fake.setProject(NAME, projectView({ charter: charterView(3), conflicts: [a, b] }));
  await open(page, fake);
  await card(page).getByRole("button", { name: "Edit charter" }).click();
  const shown = card(page).getByRole("region", { name: "Versions saved elsewhere" });
  await expect(shown.locator("article")).toHaveCount(2);
  await expect(shown.locator("article").nth(0)).toContainText(
    "Version 1 · saved by foreman · fm-1",
  );
  await expect(shown.locator(".px-proj__charter")).toHaveText(["Lost 1", "Lost 2"]);
  await box(page).fill("Merged");
  await save(page).click();
  await expect(body(page)).toHaveText("Merged");
  await expect(card(page).locator(".px-banner")).toHaveCount(0);
  expect(saves(fake).map((s) => s.body)).toEqual([
    { kind: "save-charter", base: charterView(3).rev, text: "Merged", resolves: [a.rev, b.rev] },
  ]);
});

test("winning version arrives while editing: Save refused stale, draft kept", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await card(page).getByRole("button", { name: "Edit charter" }).click();
  await box(page).fill("My draft");
  fake.addConflict(NAME, charterView(5, { html: "<p>Winner</p>" }));
  await expect(card(page).getByRole("alert")).toContainText(
    "The charter changed since you opened it.",
  );
  await expect(save(page)).toBeDisabled();
  await expect(box(page)).toHaveValue("My draft");
  await card(page).getByRole("button", { name: "Show current version" }).click();
  await expect(
    card(page).getByRole("region", { name: "Current version" }).locator(".px-proj__charter"),
  ).toHaveText("Winner");
  expect(saves(fake)).toEqual([]);
});

test("losing version arrives while editing: Save blocked, new text shown, next Save resolves full set", async ({
  fake,
  page,
}) => {
  const a = loser(1);
  fake.setProject(NAME, projectView({ charter: charterView(3), conflicts: [a] }));
  await open(page, fake);
  await card(page).getByRole("button", { name: "Edit charter" }).click();
  await box(page).fill("My draft");
  const b = loser(2, { text: "Late", html: "<p>Late loser</p>" });
  fake.addConflict(NAME, b);
  await expect(card(page).getByRole("alert")).toHaveText(
    "Another version was saved while you were editing. Read it below, then save again.",
  );
  await expect(
    card(page)
      .getByRole("region", { name: "Versions saved elsewhere" })
      .locator(".px-proj__charter"),
  ).toHaveText(["Lost 1", "Late loser"]);
  await expect(card(page)).not.toContainText(/refused|daemon/i);
  expect(saves(fake)).toEqual([]);
  await expect(box(page)).toHaveValue("My draft");
  await save(page).click();
  await expect(body(page)).toHaveText("My draft");
  expect(saves(fake).map((s) => s.body)).toEqual([
    { kind: "save-charter", base: charterView(3).rev, text: "My draft", resolves: [a.rev, b.rev] },
  ]);
});

test.describe("human-only", () => {
  test.use({ allowed: /status of 403 / });
  test("human-only 403 on save-charter shown, state unchanged", async ({ fake, page }) => {
    await open(page, fake);
    fake.onProjectCommand(() => ({
      status: 403,
      body: {
        kind: "rule",
        detail: { rule: { "human-only": { action: "edit-charter" } } },
        message: "rule",
      },
    }));
    await card(page).getByRole("button", { name: "Edit charter" }).click();
    await box(page).fill("Not mine");
    await save(page).click();
    await expect(card(page).getByRole("alert")).toHaveText("Only you may edit the charter.");
    await expect(box(page)).toHaveValue("Not mine");
    await card(page).getByRole("button", { name: "Cancel" }).click();
    await expect(body(page)).toHaveText("Charter version 1");
    await expect(card(page)).toContainText("Version 1 · saved by you");
  });
});

test("mobile: the charter draft survives a tab switch (F1)", async ({ fake, page }, info) => {
  test.skip(info.project.name !== "mobile", "tabs are the mobile layout");
  await open(page, fake);
  await card(page).getByRole("button", { name: "Edit charter" }).click();
  await box(page).fill("Draft kept");
  const tabs = page.getByRole("navigation", { name: "Project data" });
  await tabs.getByRole("link", { name: /^Rulings/ }).click();
  await expect(page.getByRole("region", { name: "Standing rulings" })).toBeVisible();
  await expect(card(page)).toBeHidden();
  await tabs.getByRole("link", { name: /^Charter/ }).click();
  await expect(box(page)).toHaveValue("Draft kept");
});

test("the charter draft survives opening and cancelling or finishing Add ruling, Add context, Retire and Remove (F1)", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake);
  await card(page).getByRole("button", { name: "Edit charter" }).click();
  await box(page).fill("Draft kept");
  const tabs = page.getByRole("navigation", { name: "Project data" });
  const to = async (t: string) => {
    if (isMobile) await tabs.getByRole("link", { name: new RegExp(`^${t}`) }).click();
  };
  const kept = async () => {
    await to("Charter");
    await expect(box(page)).toHaveValue("Draft kept");
  };
  const gesture = async (
    t: string,
    region: string,
    button: string,
    title: string,
    done: boolean,
  ) => {
    await to(t);
    await page
      .getByRole("region", { name: region, exact: true })
      .getByRole("button", { name: new RegExp(`^${button}`) })
      .first()
      .click();
    const d = page.getByRole("dialog", { name: title });
    if (!done) await d.getByRole("button", { name: "Cancel" }).click();
    else if (title === "Add a standing ruling") {
      await d.getByLabel("Ruling").fill("New ruling");
      await d.getByRole("button", { name: "Save" }).click();
    } else if (title === "Add context") {
      await d.getByRole("textbox", { name: "Path" }).fill("docs/n.md");
      await d.getByRole("textbox", { name: "Why" }).fill("Why n");
      await d.getByRole("button", { name: "Save" }).click();
    } else await d.getByRole("button", { name: button, exact: true }).click();
    await expect(d).toHaveCount(0);
    await kept();
  };
  for (const done of [false, true]) {
    await gesture("Rulings", "Standing rulings", "Add ruling", "Add a standing ruling", done);
    await gesture("Rulings", "Standing rulings", "Retire", "Retire this ruling?", done);
    await gesture("Context", "Context", "Add context", "Add context", done);
    await gesture("Context", "Context", "Remove", "Remove this context?", done);
  }
  expect(saves(fake).map((s) => (s.body as { kind: string }).kind)).toEqual([
    "add-ruling",
    "retire-ruling",
    "add-context",
    "remove-context",
  ]);
  await save(page).click();
  await expect(body(page)).toHaveText("Draft kept");
});

test("a failed reread while editing keeps the editor and its draft; Save succeeds after recovery (F2)", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await card(page).getByRole("button", { name: "Edit charter" }).click();
  await box(page).fill("My draft");
  // (b) a frame-driven reread fails while H edits.
  fake.dropNext("GET /api/project");
  fake.emitProject(NAME);
  await expect(page.getByText("Can't load project data")).toBeVisible();
  await expect(box(page)).toHaveValue("My draft");
  // (a) the pre-save GET fails.
  fake.dropNext("GET /api/project");
  await save(page).click();
  await expect(card(page).getByRole("alert")).toHaveText("Couldn't save. Try again.");
  await expect(box(page)).toHaveValue("My draft");
  expect(saves(fake)).toEqual([]);
  await save(page).click();
  await expect(body(page)).toHaveText("My draft");
  await expect(page.getByText("Can't load project data")).toHaveCount(0);
  expect(saves(fake).map((s) => s.body)).toEqual([
    { kind: "save-charter", base: charterView(1).rev, text: "My draft" },
  ]);
});
