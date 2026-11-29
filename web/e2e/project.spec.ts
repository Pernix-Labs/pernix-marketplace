import type { Page } from "@playwright/test";
import type { SystemStatus } from "../src/api";
import { advance } from "./clock";
import {
  boardOf,
  charterView,
  contextView,
  PROJECT_KEY,
  projectRow,
  projectView,
  rulingView,
  SYS_NOW,
  systemHealthy,
  systemProjects,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

// The fixture names with a space fail the key shape: their GET /api/project 400 (DL1) is expected.
const test = shared.extend({
  page: async ({ context }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    const read: string[] = [];
    page.on("console", (m) => {
      if (new URL(m.location().url || "/", "http://x").pathname === "/api/project")
        read.push(m.text());
    });
    await use(page);
    expect(
      errors.filter((e) => !read.includes(e)),
      "console errors",
    ).toEqual([]);
  },
});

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
  // The project read settles first; a read cut by the outage would rightly offer Retry.
  await expect(page.getByText("This project's name can't hold project data.")).toBeVisible();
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

const SAMPLE = `/project?p=${PROJECT_KEY}`;
const withSample = {
  ...sys,
  repos: [
    ...sys.repos,
    { ...sys.repos[2], repo: "repo-s1", name: "repo-s1", project: projectRow.name },
  ],
  projects: [...sys.projects, projectRow],
} satisfies SystemStatus;
const READ = `GET /api/project?project=${projectRow.name}`;
const reads = (fake: Fake) => fake.requests.filter((r) => r === READ).length;
const day = (ms: number) =>
  `${new Date(ms).toLocaleDateString("en-GB", { day: "numeric", month: "short" })} ${new Date(
    ms,
  ).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" })}`;
const FOREMAN = { agent: { handle: "fm-1", agent: "claude", model: "opus", foreman: true } };

async function openSample(page: Page, fake: Fake, tab?: string) {
  await open(page, fake, tab ? `${SAMPLE}&t=${tab}` : SAMPLE, withSample);
}
const tabs = (page: Page) => page.getByRole("navigation", { name: "Project data" });

test("project page reads by stored name; desktop columns; mobile tabs with counts", async ({
  fake,
  page,
  isMobile,
}) => {
  fake.setProject(
    projectRow.name,
    projectView({ rulings: [rulingView(1), rulingView(2)], context: [contextView(1)] }),
  );
  await openSample(page, fake);
  await expect(card(page, "Charter")).toBeVisible();
  expect(fake.requests).toContain(READ);
  expect(fake.requests.filter((r) => r.startsWith("GET /api/project?"))).toEqual([READ]);
  if (!isMobile) {
    const [left, right] = [
      page.locator(".px-proj__col").nth(0),
      page.locator(".px-proj__col").nth(1),
    ];
    await expect(left.locator("section > h2")).toHaveText(["Charter", "Standing rulings"]);
    await expect(right.locator("section > h2")).toHaveText(["Context", "Repos", "Items by status"]);
    const [l, r] = await Promise.all([left.boundingBox(), right.boundingBox()]);
    expect(r?.x ?? 0).toBeGreaterThan((l?.x ?? 0) + (l?.width ?? 0) - 1);
    await expect(tabs(page)).toHaveCount(0);
    return;
  }
  await expect(tabs(page).getByRole("link")).toHaveText(["Charter", "Rulings2", "Context1"]);
  await expect(tabs(page).getByRole("link", { name: "Charter" })).toHaveAttribute(
    "aria-current",
    "page",
  );
  await expect(card(page, "Standing rulings")).toHaveCount(0);
  await tabs(page)
    .getByRole("link", { name: /Rulings/ })
    .click();
  await expect(page).toHaveURL(new RegExp(`\\?p=${PROJECT_KEY}&t=rulings$`));
  await expect(card(page, "Standing rulings")).toBeVisible();
  await expect(card(page, "Charter")).toHaveCount(0);
  await tabs(page)
    .getByRole("link", { name: /Context/ })
    .click();
  await expect(card(page, "Context")).toBeVisible();
  await expect(card(page, "Repos").locator("li")).toHaveText(["repo-s1Local commits only"]);
  await expect(card(page, "Items by status")).toBeVisible();
});

test("charter shown with version, who, when", async ({ fake, page }) => {
  const c = charterView(4, { text: "<b>raw text</b>", html: "<p>Daemon <em>html</em></p>" });
  fake.setProject(projectRow.name, projectView({ charter: c }));
  await openSample(page, fake);
  const ch = card(page, "Charter");
  await expect(ch.locator(".px-md em")).toHaveText("html");
  await expect(ch.locator(".px-md")).toHaveText("Daemon html");
  await expect(ch).not.toContainText("raw text");
  await expect(ch.locator(".px-md b")).toHaveCount(0);
  await expect(ch.getByText(`Version 4 · saved by you · ${day(c.at)}`)).toBeVisible();
});

test("charter empty state", async ({ fake, page }) => {
  fake.setProject(projectRow.name, projectView({ charter: undefined }));
  await openSample(page, fake);
  await expect(card(page, "Charter")).toContainText("No charter yet");
  await expect(card(page, "Charter").locator(".px-md")).toHaveCount(0);
});

test("conflict notice lists versions", async ({ fake, page }) => {
  const a = charterView(2, { by: FOREMAN });
  const b = charterView(3);
  fake.setProject(projectRow.name, projectView({ charter: charterView(3), conflicts: [a, b] }));
  await openSample(page, fake);
  const notice = card(page, "Charter").locator(".px-banner");
  await expect(notice).toContainText("Another version of the charter was saved elsewhere");
  await expect(notice.locator("li")).toHaveText([
    `Version 2 · saved by foreman · fm-1 · ${day(a.at)}`,
    `Version 3 · saved by you · ${day(b.at)}`,
  ]);
});

test("rulings: verbatim quote, who, given, source words, item link, served order", async ({
  fake,
  page,
}) => {
  const ITEM = "it_0123456789";
  const quote = "  Keep *this* <b>as typed</b>\n  second line ";
  const rulings = [
    rulingView(3, { quote, source: "thread", item: ITEM, given: SYS_NOW - 86_400_000 }),
    rulingView(1, { source: "verbal", by: FOREMAN }),
    rulingView(4, { source: "migrated" }),
    rulingView(2, { source: "thread" }),
    rulingView(5, { source: "ui" }),
  ];
  fake.setProject(projectRow.name, projectView({ rulings }));
  await openSample(page, fake, "rulings");
  const rows = card(page, "Standing rulings").locator("li");
  await expect(rows).toHaveCount(5);
  expect(
    await rows.locator("blockquote").evaluateAll((qs) => qs.map((q) => q.textContent)),
  ).toEqual([quote, "Ruling 1", "Ruling 4", "Ruling 2", "Ruling 5"]);
  await expect(rows.locator(".px-proj__meta")).toHaveText([
    `you · ${day(rulings[0].given)} · in a thread on ${ITEM} · ${ITEM}`,
    `foreman · fm-1 · ${day(rulings[1].given)} · told to the foreman`,
    `you · ${day(rulings[2].given)} · imported from plan.md`,
    `you · ${day(rulings[3].given)} · in a thread`,
    `you · ${day(rulings[4].given)} · added in the web app`,
  ]);
  await expect(rows.getByRole("link")).toHaveCount(1);
  await expect(rows.first().getByRole("link", { name: ITEM })).toHaveAttribute(
    "href",
    `/items/${ITEM}`,
  );
});

test("context path is text, link opens new tab noopener noreferrer, non-http link is text", async ({
  fake,
  page,
}) => {
  const context = [
    contextView(1, { path: "docs/adr/0001.md", why: "Why one" }),
    contextView(2, { path: undefined, link: "https://example.com/spec", why: "Why two" }),
    contextView(3, { path: undefined, link: "javascript:alert(1)", why: "Why three" }),
    contextView(4, { path: undefined, link: "https://u:p@example.com/", why: "Why four" }),
  ];
  fake.setProject(projectRow.name, projectView({ context }));
  await openSample(page, fake, "context");
  const rows = card(page, "Context").locator("li");
  await expect(rows.nth(0).locator("code")).toHaveText("docs/adr/0001.md");
  await expect(rows.nth(0).getByRole("link")).toHaveCount(0);
  const a = rows.nth(1).getByRole("link", { name: "https://example.com/spec" });
  await expect(a).toHaveAttribute("href", "https://example.com/spec");
  await expect(a).toHaveAttribute("target", "_blank");
  await expect(a).toHaveAttribute("rel", "noopener noreferrer");
  for (const i of [2, 3]) {
    await expect(rows.nth(i).getByRole("link")).toHaveCount(0);
    await expect(rows.nth(i)).toContainText(context[i].link ?? "");
  }
  await expect(rows.locator(".px-proj__why")).toHaveText([
    "Why one",
    "Why two",
    "Why three",
    "Why four",
  ]);
});

test("unreadable repos named", async ({ fake, page }) => {
  fake.setProject(projectRow.name, projectView({ unreadable: ["repo-s1", "repo-s2"] }));
  await openSample(page, fake);
  await expect(page.getByText("Couldn't read project data from: repo-s1, repo-s2.")).toBeVisible();
  await expect(card(page, "Charter")).toBeVisible();
});

test("name outside key shape: note, repos and items shown", async ({ fake, page }) => {
  await open(page, fake, "/project?p=alpha");
  await expect(page.getByText("This project's name can't hold project data.")).toBeVisible();
  expect(fake.requests).toContain("GET /api/project?project=Alpha+Project");
  await expect(page.getByRole("button", { name: "Retry" })).toHaveCount(0);
  await expect(card(page, "Charter")).toHaveCount(0);
  await expect(card(page, "Repos").locator("li")).toHaveCount(2);
  await expect(card(page, "Items by status").locator("li")).toHaveCount(7);
});

test("project frame for shown key rereads; other key no read", async ({ fake, page }) => {
  await openSample(page, fake);
  await expect(card(page, "Charter")).toContainText("Charter version 1");
  const before = reads(fake);
  fake.setProject(projectRow.name, projectView({ charter: charterView(2) }));
  fake.emitProject("other-project");
  fake.emitProject(projectRow.name);
  await expect(card(page, "Charter")).toContainText("Charter version 2");
  await expect.poll(() => reads(fake)).toBe(before + 1);
  expect(fake.requests.filter((r) => r.startsWith("GET /api/project?project=other"))).toEqual([]);
});

test("read fails: Can't load with Retry, repos and items shown", async ({ fake, page }) => {
  fake.dropNext("GET /api/project");
  await openSample(page, fake);
  await expect(page.getByText("Can't load project data")).toBeVisible();
  await expect(card(page, "Charter")).toHaveCount(0);
  await expect(card(page, "Repos").locator("li")).toHaveText(["repo-s1Local commits only"]);
  await expect(card(page, "Items by status")).toBeVisible();
  await page.getByRole("button", { name: "Retry" }).click();
  await expect(card(page, "Charter")).toContainText("Charter version 1");
  await expect(page.getByText("Can't load project data")).toHaveCount(0);
});
