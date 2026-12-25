import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import type { CharterView, ProjectEventView, SystemStatus } from "../src/api";
import {
  boardOf,
  charterView,
  contextView,
  expertEvents,
  PROJECT_KEY,
  projectEvents,
  projectRow,
  projectView,
  rulingView,
  SYS_NOW,
  systemProjects,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend({
  page: async ({ context }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(errors, "console errors").toEqual([]);
  },
});

const NAME = projectRow.name;
const sys = {
  ...systemProjects,
  repos: [{ ...systemProjects.repos[2], repo: "repo-s1", name: "repo-s1", project: NAME }],
  projects: [...systemProjects.projects, projectRow],
} satisfies SystemStatus;
const PAGE = `GET /api/project/history?project=${NAME}`;
const FOREMAN = { agent: { handle: "fm-1", agent: "claude", model: "opus", foreman: true } };

async function open(page: Page, fake: Fake) {
  fake.setBoard(boardOf(4));
  fake.setSystem(sys);
  await page.clock.setFixedTime(SYS_NOW);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/projects/${PROJECT_KEY}`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await expect(card(page, "Charter").locator(".px-proj__meta").first()).toBeVisible();
}
const card = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const tabs = (page: Page) => page.getByRole("navigation", { name: "Project data" });
const mobile = (page: Page) => tabs(page).isVisible();
async function history(page: Page) {
  if (await mobile(page)) await tabs(page).getByRole("link", { name: "History" }).click();
  else await page.getByRole("button", { name: "History", exact: true }).click();
  const h = card(page, "History");
  await expect(h).toBeVisible();
  return h;
}
const titles = (h: ReturnType<typeof card>) => h.locator(".px-proj__event");
const pages = (fake: Fake) => fake.requests.filter((r) => r.startsWith(PAGE));
const when = (page: Page, ms: number) =>
  page.evaluate(
    (t) =>
      `${new Date(t).toLocaleDateString("en-GB", { day: "numeric", month: "short" })} ${String(new Date(t).getHours()).padStart(2, "0")}:${String(new Date(t).getMinutes()).padStart(2, "0")}`,
    ms,
  );

test("history lists kinds, who, when, texts, imported", async ({ fake, page }) => {
  const at = SYS_NOW - 3_600_000;
  const prev = charterView(1);
  const cur = charterView(2, { html: "<p>Second words</p>" });
  const events: ProjectEventView[] = [
    { id: "pe_h6", kind: "charter-saved", by: FOREMAN, at: at + 6, charter: cur, previous: prev },
    {
      id: "pe_h5",
      kind: "ruling-retired",
      by: "human",
      at: at + 5,
      ruling: rulingView(2, { quote: "Old ruling", retiredBy: "human", retiredAt: at + 5 }),
    },
    { id: "pe_h4", kind: "ruling-added", by: "human", at: at + 4, ruling: rulingView(1) },
    {
      id: "pe_h3",
      kind: "context-removed",
      by: "human",
      at: at + 3,
      context: contextView(2, {
        kind: "link",
        path: undefined,
        link: "https://example.com/spec",
        why: "Old link",
      }),
    },
    { id: "pe_h2", kind: "context-added", by: "human", at: at + 2, context: contextView(1) },
    { id: "pe_h1", kind: "migrated", by: "system", at: at + 1 },
  ];
  fake.setProject(NAME, projectView(), events);
  await open(page, fake);
  expect(pages(fake)).toEqual([]);
  const h = await history(page);
  await expect(titles(h)).toHaveText([
    "Charter saved · version 2",
    "Ruling retired",
    "Ruling added",
    "Context removed",
    "Context added",
    "Imported from plan.md",
  ]);
  const t = await when(page, at);
  await expect(h.locator(".px-proj__row > .px-proj__meta")).toHaveText([
    `foreman · fm-1 · ${t}`,
    `you · ${t}`,
    `you · ${t}`,
    `you · ${t}`,
    `you · ${t}`,
    `system · ${t}`,
  ]);
  const rows = h.locator(".px-proj__row");
  const saved = rows.nth(0).locator(".px-proj__details");
  await expect(saved.locator(".px-proj__charter").first()).toBeHidden();
  await saved.locator("summary").click();
  await expect(saved.locator(".px-proj__charter")).toHaveText([
    "Second words",
    "Charter version 1",
  ]);
  await expect(rows.nth(1).locator("blockquote")).toHaveText("Old ruling");
  await expect(rows.nth(2).locator("blockquote")).toHaveText("Ruling 1");
  await expect(rows.nth(3)).toContainText("https://example.com/spec");
  await expect(rows.nth(3).locator(".px-proj__why")).toHaveText("Old link");
  await expect(rows.nth(4).locator("code")).toHaveText("docs/context-1.md");
  await expect(rows.nth(4).locator(".px-proj__why")).toHaveText("Context 1");
  expect(pages(fake)).toEqual([PAGE]);
});

test("more reads before=<last id>, empty page hides more; retired ruling in history", async ({
  fake,
  page,
}) => {
  const events = projectEvents(60);
  fake.setProject(NAME, projectView(), events);
  await open(page, fake);
  if (await mobile(page))
    await tabs(page)
      .getByRole("link", { name: /^Rulings/ })
      .click();
  await card(page, "Standing rulings").getByRole("button", { name: "Retire" }).click();
  const d = page.getByRole("dialog", { name: "Retire this ruling?" });
  await d.getByRole("button", { name: "Retire" }).click();
  await expect(d).toBeHidden();
  await expect(card(page, "Standing rulings")).toContainText("No standing rulings yet.");
  const h = await history(page);
  await expect(titles(h)).toHaveCount(50);
  await expect(titles(h).first()).toHaveText("Ruling retired");
  await expect(h.locator(".px-proj__row").first().locator("blockquote")).toHaveText("Ruling 1");
  const more = h.getByRole("button", { name: "Show more" });
  await more.click();
  await expect(titles(h)).toHaveCount(61);
  await expect(more).toBeVisible();
  await more.click();
  await expect(more).toBeHidden();
  await expect(titles(h)).toHaveCount(61);
  expect(pages(fake)).toEqual([
    PAGE,
    `${PAGE}&before=${events[48].id}`,
    `${PAGE}&before=${events[59].id}`,
  ]);
});

test("losing texts stay in history after resolve", async ({ fake, page }) => {
  fake.setProject(NAME, projectView({ charter: charterView(2) }), projectEvents(1));
  await open(page, fake);
  const lost: CharterView = charterView(1, {
    rev: "pe_l000000001",
    text: "Lost words",
    html: "<p>Lost words</p>",
  });
  fake.addConflict(NAME, lost); // case B: lower version stays in conflicts
  const c = card(page, "Charter");
  await expect(c).toContainText("Another version of the charter was saved elsewhere");
  await c.getByRole("button", { name: "Edit charter" }).click();
  await c.getByRole("textbox", { name: "Charter" }).fill("Resolved words");
  await c.getByRole("button", { name: "Save", exact: true }).click();
  await expect(c.locator(":scope > .px-proj__charter")).toHaveText("Resolved words");
  await expect(c).not.toContainText("Another version of the charter was saved elsewhere");
  const h = await history(page);
  await expect(titles(h)).toHaveText([
    "Charter saved · version 3",
    "Charter saved · version 1",
    "Charter saved · version 1",
  ]);
  const loser = h.locator(".px-proj__row").nth(1).locator(".px-proj__details");
  await loser.locator("summary").click();
  await expect(loser.locator(".px-proj__charter")).toHaveText("Lost words");
  const saved = h.locator(".px-proj__row").first().locator(".px-proj__details");
  await saved.locator("summary").click();
  await expect(saved.locator(".px-proj__charter")).toHaveText([
    "Resolved words",
    "Charter version 2",
  ]);
});

test("frame rereads first page only; with more loaded shows reload", async ({ fake, page }) => {
  fake.setProject(NAME, projectView(), projectEvents(3));
  await open(page, fake);
  const h = await history(page);
  await expect(titles(h)).toHaveCount(3);
  fake.setProject(NAME, projectView(), projectEvents(4));
  fake.emitProject(NAME);
  await expect(titles(h)).toHaveCount(4);
  expect(pages(fake)).toEqual([PAGE, PAGE]);
  const more = h.getByRole("button", { name: "Show more" });
  await more.click();
  await expect(more).toBeHidden();
  fake.setProject(NAME, projectView(), projectEvents(5));
  fake.emitProject(NAME);
  await expect(h.getByRole("status")).toHaveText("New changes. Reload history");
  await expect(titles(h)).toHaveCount(4);
  expect(pages(fake)).toEqual([PAGE, PAGE, `${PAGE}&before=${projectEvents(4)[3].id}`]);
  await h.getByRole("button", { name: "Reload history" }).click();
  await expect(titles(h)).toHaveCount(5);
  await expect(h.getByRole("status")).toHaveCount(0);
  expect(pages(fake)).toEqual([PAGE, PAGE, `${PAGE}&before=${projectEvents(4)[3].id}`, PAGE]);
});

test("expert lines show the reason and the instructions, and pass axe", async ({ fake, page }) => {
  fake.setProject(NAME, projectView(), expertEvents());
  await open(page, fake);
  const h = await history(page);
  await expect(titles(h)).toHaveText([
    "Removed expert PostgreSQL DBA",
    "Changed expert PostgreSQL DBA",
    "Added expert PostgreSQL DBA",
  ]);
  const rows = h.locator(".px-proj__row");
  await expect(rows.nth(2).locator(".px-proj__why")).toHaveText("design needs a DBA");
  await expect(rows.nth(0).locator(".px-proj__details")).toHaveCount(0);
  const persona = rows.nth(2).locator(".px-proj__details");
  await persona.locator("summary").click();
  await expect(persona.locator(".px-proj__quote")).toHaveText(
    "You are a PostgreSQL DBA. Answer with the query plan and the index to add.",
  );
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(violations.map((v) => v.id)).toEqual([]);
});
