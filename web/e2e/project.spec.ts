import type { ConsoleMessage, Page } from "@playwright/test";
import type { ProjectWriteResult, SystemStatus } from "../src/api";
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

// DL1: only the 400 of `GET /api/project` for a name outside the key shape is expected, once per read.
const KEY_SHAPE = /^[A-Za-z0-9._:/-]{1,64}$/;
const dl1 = (m: ConsoleMessage) => {
  const u = new URL(m.location().url || "/", "http://x");
  return (
    u.pathname === "/api/project" &&
    !KEY_SHAPE.test(u.searchParams.get("project") ?? "") &&
    m.text().includes("status of 400")
  );
};
const test = shared.extend<{ allowed: RegExp | null }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  allowed: async ({}, use) => use(null),
  page: async ({ context, allowed }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    page.on("console", (m) => {
      const i = dl1(m) ? errors.indexOf(m.text()) : -1;
      if (i >= 0) errors.splice(i, 1);
    });
    await use(page);
    expect(
      errors.filter((e) => !allowed?.test(e)),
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

test("Switch project with the charter editor open asks before discarding the draft (F4)", async ({
  fake,
  page,
}) => {
  await open(page, fake, SAMPLE, withSample);
  const ch = card(page, "Charter");
  await ch.getByRole("button", { name: "Edit charter" }).click();
  const draft = ch.getByRole("textbox", { name: "Charter" });
  await draft.fill("Draft kept");
  const depth = await page.evaluate(() => history.length);
  const pick = async () => {
    await picker(page).click();
    await page.getByRole("menuitemradio", { name: /Alpha Project/ }).click();
    return page.getByRole("dialog", { name: "Discard your charter draft?" });
  };
  let d = await pick();
  await d.getByRole("button", { name: "Cancel" }).click();
  await expect(d).toHaveCount(0);
  await expect(page).toHaveURL(new RegExp(`\\?p=${PROJECT_KEY}$`));
  await expect(draft).toHaveValue("Draft kept");
  d = await pick();
  await d.getByRole("button", { name: "Discard" }).click();
  await expect(page).toHaveURL(/\/project\?p=alpha$/);
  await expect(title(page)).toHaveText("Alpha Project");
  await expect(d).toHaveCount(0);
  await expect(page.getByRole("textbox", { name: "Charter" })).toHaveCount(0);
  expect(await page.evaluate(() => history.length)).toBe(depth);
});

test("the Project nav link with the charter editor open asks before discarding the draft (P1)", async ({
  fake,
  page,
}) => {
  await open(page, fake, SAMPLE, withSample);
  const ch = card(page, "Charter");
  await ch.getByRole("button", { name: "Edit charter" }).click();
  const draft = ch.getByRole("textbox", { name: "Charter" });
  await draft.fill("Draft kept");
  const nav = page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Project" });
  const d = page.getByRole("dialog", { name: "Discard your charter draft?" });
  await nav.click();
  await d.getByRole("button", { name: "Cancel" }).click();
  await expect(d).toHaveCount(0);
  await expect(page).toHaveURL(new RegExp(`\\?p=${PROJECT_KEY}$`));
  await expect(draft).toHaveValue("Draft kept");
  await nav.click();
  await d.getByRole("button", { name: "Discard" }).click();
  await expect(d).toHaveCount(0);
  await expect(page).toHaveURL(/\/project$/);
  await expect(title(page)).toHaveText("Alpha Project");
  await expect(page.getByRole("textbox", { name: "Charter" })).toHaveCount(0);
});

test("offline, Discard in the switch confirm still works: the draft is local (P2)", async ({
  fake,
  page,
}) => {
  await open(page, fake, SAMPLE, withSample);
  const ch = card(page, "Charter");
  await ch.getByRole("button", { name: "Edit charter" }).click();
  await ch.getByRole("textbox", { name: "Charter" }).fill("Draft");
  const d = page.getByRole("dialog", { name: "Discard your charter draft?" });
  const pick = async () => {
    await picker(page).click();
    await page.getByRole("menuitemradio", { name: /Alpha Project/ }).click();
  };
  // Loads the confirm chunk while online; offline the daemon serves no assets.
  await pick();
  await d.getByRole("button", { name: "Cancel" }).click();
  fake.down(true);
  await expect(page.locator(".px-conn--connected")).toHaveCount(0, { timeout: 15_000 });
  await pick();
  await expect(d).not.toContainText("Reconnect to send.");
  // Keyboard: on mobile the "Reconnecting" toast covers the sheet footer (reported, out of scope here).
  await d.getByRole("button", { name: "Discard" }).press("Enter");
  await expect(page).toHaveURL(/\/project\?p=alpha$/);
  await expect(title(page)).toHaveText("Alpha Project");
  await expect(page.getByRole("textbox", { name: "Charter" })).toHaveCount(0);
  fake.down(false);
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

test("offline: readable, every write control disabled", async ({ fake, page, isMobile }) => {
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
  await expect(page.locator(".px-conn--connected")).toBeVisible({ timeout: 15_000 });
  fake.setProject(projectRow.name, projectView({ rulings: [rulingView(1)] }));
  fake.setSystem(withSample);
  for (const t of isMobile ? ["charter", "rulings", "context"] : ["charter"]) {
    await page.goto(`${SAMPLE}&t=${t}`);
    await expect(page.locator(".px-proj__row, .px-proj__charter").first()).toBeVisible();
    fake.down(true);
    await expect(page.locator(".px-conn--connected")).toHaveCount(0, { timeout: 15_000 });
    await expectDisabled(page, "Reconnect to send.", isMobile ? 1 : 5);
    fake.down(false);
    await expect(page.locator(".px-conn--connected")).toBeVisible({ timeout: 15_000 });
  }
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
  await expect(tabs(page).getByRole("link")).toHaveText([
    "Charter",
    "Rulings2",
    "Context1",
    "History",
  ]);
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

test("conflict notice lists version, who, when and text, also offline and with no member repo (F3)", async ({
  fake,
  page,
}) => {
  const a = charterView(2, {
    by: FOREMAN,
    text: "<b>raw two</b>",
    html: "<p>Lost <em>two</em></p>",
  });
  const b = charterView(3, { html: "<p>Lost three</p>" });
  fake.setProject(
    projectRow.name,
    projectView({ charter: charterView(3), conflicts: [a, b], repos: 0 }),
  );
  await openSample(page, fake);
  const notice = card(page, "Charter").locator(".px-banner");
  const shown = async () => {
    await expect(notice).toContainText("Another version of the charter was saved elsewhere");
    await expect(notice.locator("li .px-proj__meta")).toHaveText([
      `Version 2 · saved by foreman · fm-1 · ${day(a.at)}`,
      `Version 3 · saved by you · ${day(b.at)}`,
    ]);
    await expect(notice.locator("li .px-md")).toHaveText(["Lost two", "Lost three"]);
    await expect(notice.locator("li .px-md em")).toHaveText("two");
    await expect(notice).not.toContainText("raw two");
    await expect(notice.locator("b")).toHaveCount(0);
  };
  await shown();
  fake.down(true);
  await expect(page.locator(".px-conn--connected")).toHaveCount(0, { timeout: 15_000 });
  await shown();
  fake.down(false);
  await expect(page.locator(".px-conn--connected")).toBeVisible({ timeout: 15_000 });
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

test("context path is a copy button, link opens new tab noopener noreferrer, non-http link is text", async ({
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
  await expect(
    rows.nth(0).getByRole("button", { name: "Copy path docs/adr/0001.md", exact: true }),
  ).toHaveText("docs/adr/0001.md");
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

const WRITE_CONTROL = /^(Edit charter|Write the charter|Add ruling|Retire|Add context|Remove)$/;
async function expectDisabled(page: Page, reason: string, atLeast: number) {
  const controls = page.locator("main button").filter({ hasText: WRITE_CONTROL });
  expect(await controls.count()).toBeGreaterThanOrEqual(atLeast);
  for (const b of await controls.all()) {
    await expect(b).toBeDisabled();
    await expect(b).toHaveAttribute("title", reason);
  }
}

const commands = (fake: Fake) => fake.mutations().filter((m) => m.path === "/api/project/commands");
const ruleReply = (status: number, rule: unknown) => ({
  status,
  body: { kind: "rule", detail: { rule }, message: "rule" },
});
const errReply = (status: number, detail: Record<string, unknown>) => ({
  status,
  body: { kind: Object.keys(detail)[0], detail, message: "daemon words" },
});
const badField = (field: string) => errReply(400, { "bad-request": { field } });
const dialog = (page: Page, name: string) => page.getByRole("dialog", { name });
const row = (page: Page, cardName: string, text: string) =>
  card(page, cardName).locator("li").filter({ hasText: text });

test.describe("project writes", () => {
  test.use({ allowed: /status of (40[034]|503) / });

  test("add ruling sends add-ruling without source; quote and item errors under field", async ({
    fake,
    page,
  }) => {
    await openSample(page, fake, "rulings");
    await page.getByRole("button", { name: "Add ruling" }).click();
    const d = dialog(page, "Add a standing ruling");
    const quote = "  Keep *this*\n  as typed ";
    await d.getByLabel("Ruling").fill(quote);
    await d.getByLabel("Item (optional)").fill("it_0123456789");
    fake.onProjectCommand(() => badField("quote"));
    await d.getByRole("button", { name: "Save" }).click();
    await expect(d.getByLabel("Ruling")).toHaveAttribute("aria-invalid", "true");
    await expect(d.getByLabel("Item (optional)")).not.toHaveAttribute("aria-invalid", "true");
    fake.onProjectCommand(() => badField("item"));
    await d.getByRole("button", { name: "Save" }).click();
    await expect(d.getByLabel("Item (optional)")).toHaveAttribute("aria-invalid", "true");
    await expect(d.getByLabel("Ruling")).not.toHaveAttribute("aria-invalid", "true");
    await expect(d.getByLabel("Ruling")).toHaveValue(quote);
    fake.onProjectCommand(() => undefined);
    await d.getByRole("button", { name: "Save" }).click();
    await expect(d).toHaveCount(0);
    const sent = commands(fake);
    expect(sent).toHaveLength(3);
    expect(new Set(sent.map((m) => m.key)).size).toBe(1);
    expect(sent[2].body).toEqual({ kind: "add-ruling", quote, item: "it_0123456789" });
    await expect(card(page, "Standing rulings").locator("blockquote")).toHaveCount(2);
  });

  test("retire ruling confirms, leaves list from answer", async ({ fake, page }) => {
    fake.setProject(projectRow.name, projectView({ rulings: [rulingView(1), rulingView(2)] }));
    await openSample(page, fake, "rulings");
    await row(page, "Standing rulings", "Ruling 1").getByRole("button", { name: "Retire" }).click();
    const d = dialog(page, "Retire this ruling?");
    await expect(d).toContainText("“Ruling 1”");
    await expect(d).toContainText("It stays in history.");
    expect(commands(fake)).toEqual([]);
    await d.getByRole("button", { name: "Retire" }).click();
    await expect(d).toHaveCount(0);
    await expect(card(page, "Standing rulings").locator("blockquote")).toHaveText(["Ruling 2"]);
    expect(commands(fake).map((m) => m.body)).toEqual([
      { kind: "retire-ruling", id: rulingView(1).id },
    ]);
  });

  test("Retire and Remove buttons are named after their row (P4)", async ({
    fake,
    page,
    isMobile,
  }) => {
    fake.setProject(
      projectRow.name,
      projectView({
        rulings: [rulingView(1), rulingView(2)],
        context: [contextView(1), contextView(2)],
      }),
    );
    const names = async (tab: string, label: string) => {
      if (isMobile || tab === "rulings") await openSample(page, fake, tab);
      const bs = page.locator("main button").filter({ hasText: new RegExp(`^${label}$`) });
      await expect(bs).toHaveCount(2);
      return Promise.all((await bs.all()).map((b) => b.getAttribute("aria-label")));
    };
    expect(await names("rulings", "Retire")).toEqual([
      "Retire ruling “Ruling 1”",
      "Retire ruling “Ruling 2”",
    ]);
    expect(await names("context", "Remove")).toEqual([
      "Remove context docs/context-1.md",
      "Remove context docs/context-2.md",
    ]);
  });

  test("human-only 403 on retire-ruling shown, state unchanged", async ({ fake, page }) => {
    fake.setProject(projectRow.name, projectView({ rulings: [rulingView(1), rulingView(2)] }));
    await openSample(page, fake, "rulings");
    fake.onProjectCommand(() => ruleReply(403, { "human-only": { action: "retire-ruling" } }));
    await row(page, "Standing rulings", "Ruling 1").getByRole("button", { name: "Retire" }).click();
    const d = dialog(page, "Retire this ruling?");
    await d.getByRole("button", { name: "Retire" }).click();
    await expect(d.getByRole("alert")).toHaveText("Only you may retire a ruling.");
    await expect(d).toBeVisible();
    await expect(card(page, "Standing rulings").locator("blockquote")).toHaveText([
      "Ruling 1",
      "Ruling 2",
    ]);
  });

  test("actor-not-allowed on add-ruling and add-context shown", async ({
    fake,
    page,
    isMobile,
  }) => {
    await openSample(page, fake, "rulings");
    fake.onProjectCommand((_n, b) =>
      ruleReply(403, {
        "actor-not-allowed": {
          role: "AG",
          action: (b as { kind: string }).kind === "add-ruling" ? "add-ruling" : "edit-context",
        },
      }),
    );
    await page.getByRole("button", { name: "Add ruling" }).click();
    const r = dialog(page, "Add a standing ruling");
    await r.getByLabel("Ruling").fill("Keep it");
    await r.getByRole("button", { name: "Save" }).click();
    await expect(r.getByRole("alert")).toContainText("may not add a ruling.");
    await r.getByRole("button", { name: "Cancel" }).click();
    if (isMobile) await page.goto(`${SAMPLE}&t=context`);
    await page.getByRole("button", { name: "Add context" }).click();
    const c = dialog(page, "Add context");
    await c.getByRole("textbox", { name: "Path" }).fill("docs/a.md");
    await c.getByRole("textbox", { name: "Why" }).fill("Because");
    await c.getByRole("button", { name: "Save" }).click();
    await expect(c.getByRole("alert")).toContainText("may not change context.");
    await expect(c.getByRole("textbox", { name: "Path" })).toHaveValue("docs/a.md");
  });

  test.describe(() => {
    test.use({ allowed: /status of 403 / });

    test("actor-not-allowed on remove-context shown, state unchanged", async ({ fake, page }) => {
      await openSample(page, fake, "context");
      fake.onProjectCommand(() =>
        ruleReply(403, { "actor-not-allowed": { role: "AG", action: "edit-context" } }),
      );
      await row(page, "Context", "Context 1").getByRole("button", { name: "Remove" }).click();
      const d = dialog(page, "Remove this context?");
      await d.getByRole("button", { name: "Remove" }).click();
      await expect(d.getByRole("alert")).toContainText("may not change context.");
      await expect(d).toBeVisible();
      await expect(card(page, "Context").locator(".px-proj__why")).toHaveText(["Context 1"]);
      expect(commands(fake).map((m) => m.body)).toEqual([
        { kind: "remove-context", id: contextView(1).id },
      ]);
    });
  });

  test("add context path or link with why; remove confirms", async ({ fake, page }) => {
    await openSample(page, fake, "context");
    const add = async (kind: "Path" | "Link", target: string, why: string) => {
      await page.getByRole("button", { name: "Add context" }).click();
      const d = dialog(page, "Add context");
      if (kind === "Link") await d.getByRole("radio", { name: "Link" }).check();
      await d.getByRole("textbox", { name: kind }).fill(target);
      await expect(d.getByRole("button", { name: "Save" })).toBeDisabled();
      await d.getByRole("textbox", { name: "Why" }).fill(why);
      await d.getByRole("button", { name: "Save" }).click();
      await expect(d).toHaveCount(0);
    };
    await add("Path", "docs/a.md", "Why a");
    await add("Link", "https://example.com/b", "Why b");
    expect(commands(fake).map((m) => m.body)).toEqual([
      { kind: "add-context", path: "docs/a.md", why: "Why a" },
      { kind: "add-context", link: "https://example.com/b", why: "Why b" },
    ]);
    await expect(card(page, "Context").locator(".px-proj__why")).toHaveText([
      "Context 1",
      "Why a",
      "Why b",
    ]);
    await row(page, "Context", "Context 1").getByRole("button", { name: "Remove" }).click();
    const d = dialog(page, "Remove this context?");
    await expect(d).toContainText("docs/context-1.md");
    await expect(d).toContainText("It stays in history.");
    await d.getByRole("button", { name: "Remove" }).click();
    await expect(d).toHaveCount(0);
    await expect(card(page, "Context").locator(".px-proj__why")).toHaveText(["Why a", "Why b"]);
    expect(commands(fake).at(-1)?.body).toEqual({ kind: "remove-context", id: contextView(1).id });
  });

  test("write shows summary and rereads; held < repos shows notice", async ({ fake, page }) => {
    await openSample(page, fake, "rulings");
    const addRuling = async (quote: string) => {
      await page.getByRole("button", { name: "Add ruling" }).click();
      const d = dialog(page, "Add a standing ruling");
      await d.getByLabel("Ruling").fill(quote);
      await d.getByRole("button", { name: "Save" }).click();
      await expect(d).toHaveCount(0);
    };
    const before = reads(fake);
    await addRuling("One");
    await expect(
      page.locator(".px-toast", { hasText: "Saved in both repos of the project." }),
    ).toBeVisible();
    await expect.poll(() => reads(fake)).toBeGreaterThan(before);
    await expect(card(page, "Standing rulings").locator("blockquote")).toHaveText([
      "Ruling 1",
      "One",
    ]);
    await expect(page.locator(".px-banner--info")).toHaveCount(0);
    const partial = "Saved in 1 of 2 repos; the rest get it at the next sync.";
    fake.onProjectCommand(() => ({
      status: 200,
      body: {
        id: "pe_0000000001",
        held: 1,
        repos: 2,
        summary: partial,
      } satisfies ProjectWriteResult,
    }));
    await addRuling("Two");
    await expect(page.locator(".px-banner--info")).toHaveText(partial);
    await expect(page.locator(".px-toast", { hasText: partial })).toBeVisible();
    await expect(page.locator(".px-banner--error")).toHaveCount(0);
  });

  test("refusals in plain words: human-only, not-found, unavailable, bad-request", async ({
    fake,
    page,
  }) => {
    await openSample(page, fake, "context");
    await page.getByRole("button", { name: "Add context" }).click();
    const d = dialog(page, "Add context");
    await d.getByRole("textbox", { name: "Path" }).fill("docs/a.md");
    await d.getByRole("textbox", { name: "Why" }).fill("Because");
    const save = () => d.getByRole("button", { name: "Save" }).click();
    fake.onProjectCommand(() => ruleReply(403, { "human-only": { action: "edit-context" } }));
    await save();
    await expect(d.getByRole("alert")).toHaveText("Only you may change context.");
    fake.onProjectCommand(() => errReply(503, { unavailable: { reason: "project repo" } }));
    await save();
    await expect(d.getByRole("alert")).toHaveText(
      "No repo of this project can take changes right now.",
    );
    fake.onProjectCommand(() => badField("why"));
    await save();
    await expect(d.getByRole("textbox", { name: "Why" })).toHaveAttribute("aria-invalid", "true");
    await expect(d.getByRole("alert")).toHaveCount(0);
    await expect(d.getByRole("textbox", { name: "Path" })).toHaveValue("docs/a.md");
    await expect(d.getByRole("textbox", { name: "Why" })).toHaveValue("Because");
    await d.getByRole("button", { name: "Cancel" }).click();
    fake.onProjectCommand(() => errReply(404, { "not-found": { id: "context" } }));
    fake.setProject(projectRow.name, projectView({ context: [] }));
    const before = reads(fake);
    await row(page, "Context", "Context 1").getByRole("button", { name: "Remove" }).click();
    const r = dialog(page, "Remove this context?");
    await r.getByRole("button", { name: "Remove" }).click();
    await expect(r.getByRole("alert")).toHaveText("Already gone.");
    await expect.poll(() => reads(fake)).toBeGreaterThan(before);
    await expect(card(page, "Context")).toContainText("No context yet.");
    expect(await page.locator("main").textContent()).not.toMatch(/pe_|bad-request|not-found/);
  });

  test("no member repo disables writes", async ({ fake, page, isMobile }) => {
    fake.setProject(projectRow.name, projectView({ repos: 0 }));
    for (const t of isMobile ? ["charter", "rulings", "context"] : ["charter"]) {
      await openSample(page, fake, t);
      await expect(page.locator(".px-proj__row, .px-proj__charter").first()).toBeVisible();
      await expectDisabled(
        page,
        "No repo of this project is open on this machine.",
        isMobile ? 1 : 5,
      );
    }
    expect(commands(fake)).toEqual([]);
  });
});
