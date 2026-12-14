import type { Page } from "@playwright/test";
import type { ItemView } from "../src/api";
import {
  ASSIGN,
  AT,
  boardOf,
  capped,
  caseReviewed,
  charterView,
  contextView,
  dagCapped,
  itemFor,
  itemOf,
  type MoveScenario,
  merging,
  movesFor,
  NEEDS_NOW,
  needsBoard,
  ONE_OFF,
  PROJECT_KEY,
  post,
  prGranted,
  projectRow,
  projectView,
  reviewed,
  ruleError,
  rulingView,
  SPEC,
  SYS_NOW,
  spec,
  systemAll,
  systemFields,
  systemSample,
  tamperedItem,
  thread,
  withProjects,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { nestedControls } from "./nested";
import { expect, test } from "./test";

type T = { page: Page; fake: Fake; isMobile: boolean };

test.use({ noise: /status of 409 / });

async function open({ page, fake }: T, path: string, ready: string | RegExp) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(page.locator("main h1").first()).toHaveText(ready);
}

async function clean(page: Page, where: string) {
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  expect(await page.evaluate(nestedControls), where).toEqual([]);
}

const ID = "it_0e57ed0001";
const agent = { agent: { handle: "codex-1", agent: "codex", model: "gpt-5", foreman: false } };
const untitled: ItemView = {
  ...itemFor("planned", { id: ID, title: "Untitled thread" }),
  threads: [
    thread({
      id: "th_0e57ed0001",
      title: null,
      posts: [post({ author: agent, bodyHtml: "", cites: ["it_0000000002"] })],
    }),
  ],
  deps: [{ target: "it_0000000002", until: "start", addedAt: 1 }],
  attachments: [
    { ...spec.attachments[0], origin: { post: { thread: "th_0e57ed0001", post: "po_1" } } },
  ],
};

const TABS = ["", "/docs", "/threads", "/reports", "/assignments", "/history"];
const at = (v: ItemView) => `/items/${v.id}`;

test("pages without an item", async ({ page, fake, isMobile }) => {
  const t = { page, fake, isMobile };
  fake.setBoard(boardOf(24));
  fake.setSystem(withProjects());
  await open(t, "/board", "Board");
  await expect(page.locator(".px-card").first()).toBeVisible();
  await clean(page, "board");
  for (const [path, h1] of [
    ["/projects", "Projects"],
    ["/settings", "Settings"],
    ["/items/new", "New item"],
    ["/items/it_ffffffffff", /./],
    ["/nowhere", /./],
  ] as const) {
    await open(t, path, h1);
    await clean(page, path);
  }
  fake.setSystem(systemFields);
  await open(t, "/system", /^pernixd/);
  await clean(page, "system");
});

for (const v of [spec, reviewed, caseReviewed, untitled, ASSIGN.working, merging, dagCapped])
  test(`every tab: ${v.title}, ${v.status}`, async ({ page, fake, isMobile }) => {
    fake.setItem(v);
    for (const tab of TABS) {
      await open({ page, fake, isMobile }, at(v) + tab, v.title);
      await clean(page, tab || "overview");
    }
  });

test("rows that cover themselves with a link: Code Review card, Reports, threads", async ({
  page,
  fake,
  isMobile,
}) => {
  const t = { page, fake, isMobile };
  fake.setItem(reviewed);
  await open(t, at(reviewed), reviewed.title);
  await expect(page.locator(".px-stage__row").first()).toContainText("codex-1");
  await clean(page, "Code Review card");
  fake.setItem({ ...spec, qa: { ...spec.qa, phase: "cases" } });
  await open(t, `/items/${SPEC}/reports`, spec.title);
  await expect(page.locator(".px-rlist__row", { hasText: "Reviewed by" })).toContainText("codex-1");
  await expect(page.locator(".px-rlist__row", { hasText: "Head" })).toContainText("bbbbbbb");
  await clean(page, "Reports list");
  for (const r of [AT.run1, AT.review1, AT.caseReview]) {
    await open(t, `/items/${SPEC}/reports?report=${r}`, spec.title);
    await expect(page.getByRole("region", { name: "Report", exact: true })).toBeVisible();
    await clean(page, `report ${r}`);
  }
  fake.setItem(untitled);
  await open(t, `${at(untitled)}/threads`, untitled.title);
  await expect(page.locator(".px-tlist__row").first()).toBeVisible();
  await clean(page, "thread list");
  await open(t, `${at(untitled)}/threads?thread=th_0e57ed0001`, untitled.title);
  await expect(page.locator(".px-post")).toBeVisible();
  await clean(page, "thread");
});

test("annotation view and the edit form with its dependency picker", async ({
  page,
  fake,
  isMobile,
}) => {
  const t = { page, fake, isMobile };
  for (const path of [
    `/items/${SPEC}/attachments/${AT.design}`,
    `/items/${ONE_OFF}/attachments/${AT.file}`,
  ]) {
    await open(t, path, /./);
    await clean(page, path);
  }
  fake.setBoard(boardOf(12));
  fake.setItem(untitled);
  await open(t, `${at(untitled)}/edit`, /^Edit/);
  await clean(page, "edit form");
  await page.getByRole("button", { name: "Add dependency" }).click();
  await expect(page.getByRole("option").first()).toBeVisible();
  await clean(page, "dependency picker");
});

test("Needs you and its bulk approve dialog", async ({ page, fake, isMobile }) => {
  fake.setBoard(needsBoard);
  await page.clock.setFixedTime(NEEDS_NOW);
  await open({ page, fake, isMobile }, "/needs-you", "Needs you");
  await expect(page.locator(".px-needs__id").first()).toBeVisible();
  await clean(page, "needs you");
  await page.getByRole("button", { name: /^Approve \d+ merges$/ }).click();
  await expect(page.getByRole("dialog")).toContainText(/it_/);
  await clean(page, "bulk approve");
});

const DIALOGS: [ItemView, string, string][] = [
  [merging, "Approve merge", "Approve merge?"],
  [prGranted, "Take back merge approval", "Take back merge approval?"],
  [capped(), "Override", "Override the round cap?"],
  [dagCapped, "Override", "Override the DAG cap?"],
  [tamperedItem(), "Restore sealed version", "Restore sealed version?"],
  [tamperedItem(), "Show changes", "Changes since sealing"],
  [ASSIGN.gone, "Drop assignment", `Move ${ASSIGN.gone.id} back to Planned?`],
];
for (const [v, button, title] of DIALOGS)
  test(`dialog: ${title}`, async ({ page, fake, isMobile }) => {
    fake.setItem(v);
    if (v === ASSIGN.gone) await page.clock.setFixedTime(SYS_NOW);
    await open({ page, fake, isMobile }, at(v), v.title);
    await page.locator("main").getByRole("button", { name: button, exact: true }).first().click();
    await expect(page.getByRole("dialog", { name: title })).toBeVisible();
    await firstFocus(page, title);
    await clean(page, title);
  });

async function firstFocus(page: Page, where: string) {
  const at = page.locator('[role="dialog"] :focus');
  await expect(at, where).toHaveCount(1);
  await expect(at, where).not.toHaveClass(/px-copy/);
}

const MOVES: [MoveScenario, string, (id: string) => string][] = [
  ["allowed", "Abandoned", (id) => `Abandon ${id}?`],
  ["allowed", "Specifying", (id) => `Move ${id} back to Specifying?`],
  ["override", "Code Review", () => "Override the round cap"],
  ["allowed", "Code Review", () => "Can't move to Code Review"],
];
for (const [scenario, to, title] of MOVES)
  test(`Move to ${to} (${scenario})`, async ({ page, fake, isMobile }) => {
    const b = boardOf(24);
    const e = b.entries.find((x) => x.status === "in-progress");
    if (!e) throw new Error("no entry");
    fake.setBoard(b);
    fake.setItem(itemOf(e, { moves: movesFor("in-progress", scenario) }));
    fake.onCommand(() => ({
      status: 409,
      body: ruleError({
        preconditions: {
          row: "T6",
          checked: ["title-valid", "description-set"],
          failed: ["description-set"],
          primary: "description-missing",
        },
      }),
    }));
    await open({ page, fake, isMobile }, `/items/${e.id}`, e.title);
    await page.getByRole("button", { name: isMobile ? "More" : "Move to" }).click();
    const row = page.getByRole("menuitemradio", { name: new RegExp(`^${to}`) });
    await expect(row).toBeVisible();
    await clean(page, "Move to");
    await row.click();
    const dialog = page.getByRole("dialog", { name: title(e.id) });
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText(title(e.id));
    await firstFocus(page, title(e.id));
    await clean(page, title(e.id));
  });

test("Approve doc dialog", async ({ page, fake, isMobile }) => {
  await open({ page, fake, isMobile }, `/items/${SPEC}/docs?doc=design`, spec.title);
  await page.getByRole("button", { name: "Approve", exact: true }).click();
  await expect(page.getByRole("dialog", { name: "Approve Design?" })).toBeVisible();
  await firstFocus(page, "Approve Design?");
  await clean(page, "Approve Design?");
});

test("project tabs and dialogs", async ({ page, fake, isMobile }) => {
  const t = { page, fake, isMobile };
  fake.setBoard(boardOf(4));
  fake.setSystem(systemSample);
  fake.setProject(
    projectRow.name,
    projectView({
      charter: charterView(1, { by: agent }),
      rulings: [rulingView(1, { by: agent, item: "it_0000000002" })],
      context: [contextView(1)],
    }),
  );
  await page.clock.setFixedTime(SYS_NOW);
  for (const [tab, button, title] of [
    ["", "", ""],
    ["rulings", "Add ruling", "Add a standing ruling"],
    ["rulings", "Retire", "Retire this ruling?"],
    ["context", "Add context", "Add context"],
    ["context", "Remove", "Remove this context?"],
  ]) {
    await open(t, `/projects/${PROJECT_KEY}${tab && `?t=${tab}`}`, projectRow.name);
    await expect(page.locator(".px-proj__meta").first()).toBeVisible();
    await clean(page, `project ${tab}`);
    if (!button) continue;
    await page.locator("main button", { hasText: new RegExp(`^${button}$`) }).click();
    await expect(page.getByRole("dialog", { name: title })).toBeVisible();
    await firstFocus(page, title);
    await clean(page, title);
  }
});

test("System log in dialog and Settings limit dialog", async ({ page, fake, isMobile }) => {
  const t = { page, fake, isMobile };
  fake.setSystem({ ...systemAll, sync: { ...systemAll.sync, ownLogins: ["octo"] } });
  await page.clock.setFixedTime(SYS_NOW);
  await open(t, "/system", /^pernixd/);
  await page
    .getByRole("button", { name: /^Log in to/ })
    .first()
    .click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await clean(page, "log in");
  await open(t, "/settings", "Settings");
  const limit = page.getByRole("region", { name: "In-progress item limit" });
  await limit.getByRole("textbox", { name: "Limit" }).fill("7");
  await limit.getByRole("button", { name: "Set limit" }).click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await clean(page, "limit");
});
