import type { Page } from "@playwright/test";
import type { SystemStatus } from "../src/api";
import { advance } from "./clock";
import {
  boardOf,
  PROJECT_KEY,
  projectRow,
  SYS_NOW,
  systemHealthy,
  systemProjects,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const FILTERS = "pernix.board.filters";
// Rows carry the stored project name, never the Orca key (R2.3).
const NAMES = new Map(systemProjects.projects.map((p) => [p.key, p.name]));
const named = (k: string) => NAMES.get(k) ?? k;
const raw = boardOf(24);
const b = { ...raw, entries: raw.entries.map((e) => ({ ...e, project: named(e.project) })) };
const sys = {
  ...systemProjects,
  repos: systemProjects.repos.map((r) => ({ ...r, project: r.project && named(r.project) })),
} satisfies SystemStatus;
const n = (k: string) => b.entries.filter((e) => e.project === named(k)).length;
const ALPHA = n("alpha");

async function open(page: Page, fake: Fake, path = "/project", s: SystemStatus = sys) {
  fake.setBoard(b);
  fake.setSystem(s);
  await page.clock.setFixedTime(SYS_NOW);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

const card = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const title = (page: Page) => page.getByRole("heading", { level: 1 });
const meta = (page: Page) => page.locator(".px-proj__meta").first();
const picker = (page: Page) => page.getByRole("button", { name: "Project" });

test("11 Normal: first project by name, header, Repos with sync state, Items by status", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await expect(page.locator(".px-proj__eyebrow")).toHaveText("Project");
  await expect(title(page)).toHaveText("Alpha Project");
  await expect(meta(page)).toHaveText(`Orca project · 2 repos · ${ALPHA} items`);
  await expect(picker(page)).toHaveText("Alpha Project");
  await expect(card(page, "Repos").locator("li")).toHaveText([
    "repo-a1Synced 40 s ago",
    "repo-a2Push failing",
  ]);
  await expect(card(page, "Items by status").locator("li")).toHaveText([
    "Draft1",
    "Planned2",
    "Specifying2",
    "In Progress1",
    "QA1",
    "PR2",
    "Done1",
  ]);
  await expect(card(page, "Items by status").locator(".px-status")).toHaveCount(7);
  await picker(page).click();
  await expect(page.getByRole("menuitemradio", { name: /Beta Project/ })).toContainText(
    "Beta Project",
  );
  await expect(page.getByRole("menu").getByText(/^\d+ items?$/)).toHaveText([
    `${n("beta")} items`,
    `${ALPHA} items`,
    "0 items",
  ]);
});

test("Switch project: replaces the URL, keeps board filters", async ({ fake, page }) => {
  await open(page, fake, "/board");
  const saved = JSON.stringify({
    v: 1,
    projects: ["gamma"],
    repos: [],
    mine: true,
    types: [],
    flags: [],
    text: "",
  });
  await page.evaluate(([k, v]) => localStorage.setItem(k, v), [FILTERS, saved]);
  await page.goto("/project");
  await expect(title(page)).toHaveText("Alpha Project");
  const depth = await page.evaluate(() => history.length);
  await picker(page).click();
  await page.getByRole("menuitemradio", { name: /Beta Project/ }).click();
  await expect(page).toHaveURL(/\/project\?p=beta$/);
  await expect(title(page)).toHaveText("Beta Project");
  await expect(card(page, "Repos").locator("li")).toHaveText(["repo-b1Local commits only"]);
  expect(await page.evaluate(() => history.length)).toBe(depth);
  expect(await page.evaluate((k) => localStorage.getItem(k), FILTERS)).toBe(saved);
});

test("Open on the board filters the board to the project", async ({ fake, page, isMobile }) => {
  await open(page, fake, "/project?p=alpha");
  await page.getByRole("button", { name: "Open on the board" }).click();
  await expect(page).toHaveURL(/\/board$/);
  // Mobile shows one status column, so only desktop sees every alpha card.
  if (!isMobile) await expect(page.locator(".px-card")).toHaveCount(ALPHA);
  await expect(page.locator(".px-card").first()).toBeVisible();
  const alpha = b.entries.filter((e) => e.project === "Alpha Project").map((e) => e.id);
  for (const id of await page
    .locator(".px-card")
    .evaluateAll((cs) => cs.map((c) => c.getAttribute("data-id"))))
    expect(alpha).toContain(id);
  const f = await page.evaluate((k) => JSON.parse(localStorage.getItem(k) ?? "{}"), FILTERS);
  expect(f).toMatchObject({ projects: ["Alpha Project"], repos: [], mine: false, text: "" });
});

test("key != name: items, repos, counts and Open on the board use the name", async ({
  fake,
  page,
  isMobile,
}) => {
  // gamma's items move to the fixture's name; one decoy item carries the key and must not count.
  const entries = b.entries.map((e) =>
    e.project === "gamma" ? { ...e, project: projectRow.name } : e,
  );
  entries[0] = { ...entries[0], project: PROJECT_KEY };
  const mine = entries.filter((e) => e.project === projectRow.name);
  expect(mine.length).toBeGreaterThan(1);
  const s = {
    ...sys,
    repos: [
      ...sys.repos,
      { ...sys.repos[2], repo: "repo-s1", name: "repo-s1", project: projectRow.name },
    ],
    projects: [...sys.projects, projectRow],
  } satisfies SystemStatus;
  await open(page, fake, `/project?p=${PROJECT_KEY}`, s);
  fake.setBoard({ ...b, entries });
  await page.reload();
  await expect(title(page)).toHaveText(projectRow.name);
  await expect(meta(page)).toHaveText(`Orca project · 1 repo · ${mine.length} items`);
  await expect(card(page, "Repos").locator("li")).toHaveText(["repo-s1Local commits only"]);
  await picker(page).click();
  await expect(page.getByRole("menuitemradio", { name: /sample-web/ })).toContainText(
    `${mine.length} items`,
  );
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Open on the board" }).click();
  await expect(page).toHaveURL(/\/board$/);
  if (!isMobile) await expect(page.locator(".px-card")).toHaveCount(mine.length);
  await expect(page.locator(".px-card").first()).toBeVisible();
  const ids = mine.map((e) => e.id);
  for (const id of await page
    .locator(".px-card")
    .evaluateAll((cs) => cs.map((c) => c.getAttribute("data-id"))))
    expect(ids).toContain(id);
  const f = await page.evaluate((k) => JSON.parse(localStorage.getItem(k) ?? "{}"), FILTERS);
  expect(f).toMatchObject({ projects: [projectRow.name] });
});

test("rename limit shown in help text", async ({ fake, page }) => {
  await open(page, fake);
  await expect(picker(page)).toHaveAccessibleDescription(
    "Project data follows the Orca project name. After a rename, items and project data stay under the old name.",
  );
});

test("11 Loading: skeleton cards, no spinner", async ({ fake, page }) => {
  fake.setSystem(sys);
  const release = fake.hold("/api/system");
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/project");
  await expect(page.locator(".px-proj__card .px-skel").first()).toBeVisible();
  await expect(page.getByRole("progressbar")).toHaveCount(0);
  await expect(card(page, "Repos")).toHaveCount(0);
  release();
  await expect(card(page, "Repos")).toBeVisible();
});

test("no items: CL41 and zero counts", async ({ fake, page }) => {
  await open(page, fake, "/project?p=delta");
  await expect(title(page)).toHaveText("Delta Project");
  await expect(meta(page)).toHaveText("Orca project · 0 repos · 0 items");
  await expect(card(page, "Items by status")).toContainText("No items in this project yet.");
  await expect(card(page, "Repos").locator("li")).toHaveCount(0);
});

test("no projects: CL42", async ({ fake, page }) => {
  await open(page, fake, "/project", { ...systemHealthy, projects: [] });
  await expect(page.getByRole("heading", { level: 2, name: "No Orca projects yet" })).toBeVisible();
  await expect(
    page.getByText("Projects you add in Orca show here with their repos and items."),
  ).toBeVisible();
  await expect(picker(page)).toHaveCount(0);
});

test("offline: the page stays readable and has no write control", async ({ fake, page }) => {
  await open(page, fake);
  fake.down(true);
  await expect(page.locator(".px-conn--connected")).toHaveCount(0, { timeout: 15_000 });
  await expect(title(page)).toHaveText("Alpha Project");
  await expect(card(page, "Repos").locator("li")).toHaveCount(2);
  await expect(card(page, "Items by status").locator("li")).toHaveCount(7);
  await expect(page.locator("main").getByRole("button")).toHaveText([
    "Alpha Project",
    "Open on the board",
  ]);
  fake.down(false);
});

test("Synced <age> follows the clock with no poll (F5)", async ({ fake, page }) => {
  fake.setBoard(b);
  fake.setSystem(sys);
  await page.clock.install({ time: SYS_NOW });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/project");
  await expect(card(page, "Repos").locator("li").first()).toHaveText("repo-a1Synced 40 s ago");
  await advance(page, fake, 60_000);
  await expect(card(page, "Repos").locator("li").first()).toHaveText("repo-a1Synced 1 min ago");
});
