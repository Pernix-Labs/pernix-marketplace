import AxeBuilder from "@axe-core/playwright";
import type { Locator, Page } from "@playwright/test";
import type { Board, Flag, Outcome } from "../src/api";
import { advance } from "./clock";
import {
  CHATS,
  CHATS_NOW,
  chatEnded,
  chats,
  chatsBoard,
  chatsItemEnded,
  entry,
  event,
  message,
  NEEDS,
  NEEDS_NOW,
  needsBoard,
  needsWithWait,
  question,
  ruleError,
  system,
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

const [M1, M2, M3] = NEEDS.merges;

async function open(
  page: Page,
  fake: Fake,
  clock: "fixed" | "installed" = "fixed",
  board: Board = needsBoard,
) {
  fake.setBoard(board);
  if (clock === "fixed") await page.clock.setFixedTime(NEEDS_NOW);
  else await page.clock.install({ time: NEEDS_NOW });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/needs-you");
  await expect(page.getByRole("heading", { level: 1, name: "Needs you" })).toBeVisible();
  await expect(box(page, M1)).toBeChecked();
}

const box = (page: Page, id: string) => page.getByRole("checkbox", { name: `Select ${id}` });
const tap = (page: Page, name: string) =>
  page.locator("label.px-check", { has: page.getByRole("checkbox", { name }) }).click();
const approve = (page: Page) => page.getByRole("button", { name: /^Approve \d+ merges?$/ });
const group = (page: Page, title: string) =>
  page.getByRole("region", { name: new RegExp(`^${title}`) });
const sent = (fake: Fake, kind: string) => fake.commands().filter((c) => c.body?.kind === kind);
const dialog = (page: Page) => page.getByRole("dialog");
const toast = (page: Page) => page.locator(".px-toast");

async function confirm(page: Page, n: number) {
  await approve(page).click();
  await dialog(page)
    .getByRole("button", { name: `Approve ${n} merge${n === 1 ? "" : "s"}` })
    .click();
}

test("10 Normal: messages with a question, thread turns, then groups oldest first, merges all selected, ages, links, no command", async ({
  fake,
  page,
}) => {
  fake.setMessages({ messages: [message(question())] });
  await open(page, fake);
  const titles = page.locator(".px-needs__gtitle");
  await expect(titles).toHaveText([
    "Messages to the foreman 1",
    "Your turn in a thread 1",
    "Merge permission 3",
    "Doc approval 2",
    "Waiting for your go 1",
    "Agent blocked on you 1",
  ]);
  await expect(page.locator(".px-needs__head .px-badge")).toHaveText("9");
  await expect(group(page, "Agent blocked on you")).toContainText(
    "The agent waits for your input in its terminal.",
  );
  const merge = group(page, "Merge permission");
  await expect(merge.locator(".px-needs__id")).toHaveText([M1, M2, M3]);
  await expect(merge.locator(".px-flag__age")).toHaveText(["2d", "1d", "5h"]);
  for (const id of NEEDS.merges) await expect(box(page, id)).toBeChecked();
  await expect(approve(page)).toHaveText("Approve 3 merges");
  await expect(group(page, "Doc approval").locator("a.px-needs__item").first()).toHaveAttribute(
    "href",
    `/items/${NEEDS.doc}/docs?doc=design`,
  );
  await expect(group(page, "Your turn in a thread").locator("a.px-needs__item")).toHaveAttribute(
    "href",
    `/items/${NEEDS.thread}/threads?thread=th_0a1b2c3d4e`,
  );
  await expect(group(page, "Agent blocked on you").locator("a.px-needs__item")).toHaveAttribute(
    "href",
    `/items/${NEEDS.blocked}/assignments`,
  );
  await expect(group(page, "Doc approval").getByRole("checkbox")).toHaveCount(0);
  expect(fake.commands()).toEqual([]);
});

test("10 Partial selection: unselect one, the count and header follow", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake);
  await tap(page, `Select ${M2}`);
  await expect(box(page, M2)).not.toBeChecked();
  await expect(approve(page)).toHaveText("Approve 2 merges");
  if (!isMobile) {
    const all = page.getByRole("checkbox", { name: "Select all merges" });
    expect(await all.evaluate((el: HTMLInputElement) => el.indeterminate)).toBe(true);
    await tap(page, "Select all merges");
    await expect(approve(page)).toHaveText("Approve 3 merges");
    await tap(page, "Select all merges");
    await expect(approve(page)).toBeDisabled();
    await expect(approve(page)).toHaveText("Approve 0 merges");
  }
  expect(fake.commands()).toEqual([]);
});

test("10 Confirm: names the count and rows; Cancel sends nothing (D10)", async ({ fake, page }) => {
  await open(page, fake);
  await tap(page, `Select ${M2}`);
  await approve(page).click();
  const d = dialog(page);
  await expect(d).toContainText("Approve 2 merges?");
  await expect(d).toContainText("The foreman merges each PR: its checks are green.");
  await expect(d.locator(".px-needs__picked li")).toHaveText([
    `${M1} Fix CI cache key on Windows`,
    `${M3} Copy install.sh with the per-marketplace ledger`,
  ]);
  await expect(d).toContainText(
    "Your permission is recorded in each item's history. Undo stays open for 5 s.",
  );
  expect(fake.commands()).toEqual([]);
  await d.getByRole("button", { name: "Cancel" }).click();
  await expect(d).toHaveCount(0);
  expect(fake.commands()).toEqual([]);
});

test("10 Approved + Undo: one grant per item with its own key, Undo revokes them", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await tap(page, `Select ${M2}`);
  await confirm(page, 2);
  await expect(toast(page)).toContainText(
    "2 merges approved. The foreman merges: checks are green.",
  );
  const grants = sent(fake, "grant-merge");
  expect(grants.map((c) => c.item).sort()).toEqual([M1, M3].sort());
  expect(new Set(grants.map((c) => c.key)).size).toBe(2);
  await toast(page).getByRole("button", { name: "Undo" }).click();
  await expect(toast(page)).toContainText("Merge approvals taken back.");
  expect(
    sent(fake, "revoke-merge")
      .map((c) => c.item)
      .sort(),
  ).toEqual([M1, M3].sort());
});

test("10 Approved: Undo is gone after 5 s", async ({ fake, page }) => {
  await open(page, fake, "installed");
  await confirm(page, 3);
  const undo = toast(page).getByRole("button", { name: "Undo" });
  await expect(undo).toBeVisible();
  await advance(page, fake, 5_000);
  await expect(undo).toHaveCount(0);
  expect(sent(fake, "revoke-merge")).toEqual([]);
});

test.describe("partial failure", () => {
  test.use({ allowed: [/status of 409 /] });

  test("names each refused item, keeps it selected; Undo revokes applied only", async ({
    fake,
    page,
  }) => {
    fake.refuseMerge(M2, { status: 409, body: ruleError("nothing-held") });
    await open(page, fake);
    await confirm(page, 3);
    const alert = page.locator(".px-needs__fail");
    await expect(alert).toHaveAttribute("role", "alert");
    await expect(alert.locator("p").first()).toHaveText("1 of 3 merges not approved");
    await expect(alert.locator("p").nth(1)).toContainText(`${M2}: `);
    await expect(box(page, M2)).toBeChecked();
    await expect(box(page, M1)).not.toBeChecked();
    await expect(toast(page)).toContainText("2 merges approved.");
    await toast(page).getByRole("button", { name: "Undo" }).click();
    await expect(toast(page)).toContainText("Merge approvals taken back.");
    expect(
      sent(fake, "revoke-merge")
        .map((c) => c.item)
        .sort(),
    ).toEqual([M1, M3].sort());
  });
});

test.describe("Undo failure", () => {
  test.use({ allowed: [/status of 409 /] });

  test("alerts with Retry; Retry resends the failed revoke with its key (DS14, R14.2)", async ({
    fake,
    page,
  }) => {
    await open(page, fake);
    await confirm(page, 3);
    fake.refuseMerge(M2, { status: 409, body: ruleError("nothing-held") });
    await toast(page).getByRole("button", { name: "Undo" }).click();
    const alert = page.getByRole("alert").filter({ hasText: `Couldn't take back ${M2}.` });
    await expect(alert).toBeVisible();
    const failed = sent(fake, "revoke-merge").filter((c) => c.item === M2);
    expect(failed).toHaveLength(1);
    fake.refuseMerge(M2, null);
    await alert.getByRole("button", { name: "Retry" }).click();
    await expect(toast(page)).toContainText("Merge approvals taken back.");
    const again = sent(fake, "revoke-merge").filter((c) => c.item === M2);
    expect(again).toHaveLength(2);
    expect(again[1].key).toBe(failed[0].key);
    expect(sent(fake, "revoke-merge")).toHaveLength(4);
  });
});

test("10 desktop table header is the shared Table header (F8)", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "desktop table only");
  await open(page, fake);
  await expect(group(page, "Doc approval").getByRole("columnheader")).toHaveText([
    "Id",
    "Title",
    "Repo",
    "Type",
    "Category",
    "Status",
    "Assignee",
    "Flags",
    "Updated",
  ]);
  const merge = group(page, "Merge permission").getByRole("columnheader");
  await expect(merge).toHaveText([
    "Select all merges",
    "Id",
    "Title",
    "Repo",
    "Type",
    "Category",
    "Status",
    "Assignee",
    "Flags",
    "Updated",
  ]);
  await expect(group(page, "Merge permission").locator("td.px-needs__upd")).toHaveText([
    "2d ago",
    "1d ago",
    "5h ago",
  ]);
});

test("10 Empty: Nothing needs you with a link to the board", async ({ fake, page }) => {
  fake.setBoard({ ...needsBoard, entries: [entry(9)] });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/needs-you");
  await expect(page.getByRole("heading", { name: "Nothing needs you" })).toBeVisible();
  await expect(
    page.getByText("Approvals, thread turns and merges that wait on you land here."),
  ).toBeVisible();
  await expect(page.locator(".px-needs__head .px-badge")).toHaveCount(0);
  await page.getByRole("link", { name: "Open the board" }).click();
  await expect(page).toHaveURL(/\/board$/);
});

test.describe("messages read fails", () => {
  test.use({ allowed: [/^Failed to load resource: net::ERR_FAILED$/] });

  test("shows the empty state and an error with Retry; Retry reads again", async ({
    fake,
    page,
  }) => {
    fake.setBoard({ ...needsBoard, entries: [entry(9)] });
    let fail = true;
    await page.route("**/api/messages", (r) => (fail ? r.abort() : r.fallback()));
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto("/needs-you");
    const alert = page.getByRole("alert").filter({ hasText: "Couldn't load messages" });
    await expect(alert).toBeVisible();
    await expect(page.getByRole("heading", { name: "Nothing needs you" })).toBeVisible();
    fail = false;
    await alert.getByRole("button", { name: "Retry" }).click();
    await expect(alert).toHaveCount(0);
    await expect(page.getByRole("heading", { name: "Nothing needs you" })).toBeVisible();
  });
});

test("live rows on SSE: new merge arrives unselected, a cleared one leaves", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  const late = {
    ...needsBoard.entries[0],
    id: "it_6e2f9a0b13",
    title: "Late merge",
    flags: [
      {
        kind: "waiting-human" as const,
        reason: "merge-permission" as const,
        raisedAt: NEEDS_NOW - 1_000,
      },
    ],
  };
  fake.setBoard({ ...needsBoard, entries: [...needsBoard.entries.slice(1), late] });
  fake.emit(event(M1));
  await expect(box(page, "it_6e2f9a0b13")).not.toBeChecked();
  await expect(box(page, M1)).toHaveCount(0);
  await expect(approve(page)).toHaveText("Approve 2 merges");
  await expect(page.locator(".px-needs__head .px-badge")).toHaveText("8");
});

test("offline: Approve disabled with the reconnect reason", async ({ fake, page }) => {
  await open(page, fake);
  fake.down(true);
  await expect(approve(page)).toBeDisabled();
  await expect(group(page, "Merge permission")).toContainText("Reconnect to send.");
  expect(fake.commands()).toEqual([]);
  fake.down(false);
  await expect(approve(page)).toBeEnabled({ timeout: 15_000 });
});

const CONFIRM_CHUNK = /\/assets\/ConfirmDialog-[^/]+\.js$/;
function loads(page: Page): string[] {
  const seen: string[] = [];
  page.on("request", (r) => CONFIRM_CHUNK.test(new URL(r.url()).pathname) && seen.push(r.url()));
  return seen;
}

test("DS1: the confirm chunk loads on the Approve press, the dialog opens after it, no command before confirm", async ({
  fake,
  page,
}) => {
  const seen = loads(page);
  await open(page, fake);
  expect(seen, "no confirm chunk before a gesture").toEqual([]);
  await approve(page).click();
  await expect(dialog(page)).toContainText("Approve 3 merges?");
  expect(seen).toHaveLength(1);
  expect(fake.commands()).toEqual([]);
});

for (const [g, act] of [
  ["pointer-enter", (page: Page) => approve(page).hover()],
  ["focus", (page: Page) => approve(page).focus()],
] as const)
  test(`DS1: ${g} on Approve prefetches the confirm chunk once, the press reuses it`, async ({
    fake,
    page,
  }) => {
    const seen = loads(page);
    await open(page, fake);
    expect(seen).toEqual([]);
    await act(page);
    await expect.poll(() => seen.length).toBe(1);
    await expect(dialog(page)).toHaveCount(0);
    await approve(page).click();
    await expect(dialog(page)).toBeVisible();
    expect(seen).toHaveLength(1);
    expect(fake.commands()).toEqual([]);
  });

test.describe("confirm chunk fails to load", () => {
  // An aborted chunk logs one resource error per load attempt.
  test.use({ allowed: [/^Failed to load resource: net::ERR_FAILED$/] });

  test("shows Couldn't open. with Retry; Retry opens the dialog, nothing sent", async ({
    fake,
    page,
  }) => {
    const seen = loads(page);
    await page.route(CONFIRM_CHUNK, (r) => r.abort());
    await open(page, fake);
    await approve(page).click();
    const alert = group(page, "Merge permission")
      .getByRole("alert")
      .filter({ hasText: "Couldn't open." });
    await expect(alert).toBeVisible();
    await expect(dialog(page)).toHaveCount(0);
    const failed = seen.length;
    await page.unroute(CONFIRM_CHUNK);
    await alert.getByRole("button", { name: "Retry" }).click();
    await expect(dialog(page)).toContainText("Approve 3 merges?");
    await expect(alert).toHaveCount(0);
    expect(seen.length, "Retry fetches the chunk again").toBe(failed + 1);
    expect(fake.commands()).toEqual([]);
  });
});

test("F1: a replaced row's status reads Replaced, a dropped row's reads Abandoned", async ({
  fake,
  page,
}) => {
  const flag = {
    kind: "waiting-human",
    reason: { "doc-approval": "design" },
    raisedAt: NEEDS_NOW - 86_400_000,
  } satisfies Flag;
  const closed = (id: string, outcome: Outcome) => ({
    ...entry(0, [flag]),
    id,
    title: `Closed ${id}`,
    status: "abandoned" as const,
    statusSince: NEEDS_NOW - 86_400_000,
    outcome,
  });
  const replaced = "it_6b2e41d9c0";
  const dropped = "it_9d17a3f5e8";
  await open(page, fake, "fixed", {
    ...needsBoard,
    entries: [
      ...needsBoard.entries,
      closed(replaced, { superseded: NEEDS.doc }),
      closed(dropped, "dropped"),
    ],
  });
  const status = (id: string) =>
    group(page, "Doc approval")
      .locator("tr, li")
      .filter({ has: page.locator(".px-needs__id", { hasText: id }) })
      .locator(".px-status");
  await expect(status(replaced)).toHaveText("Replaced");
  await expect(status(dropped)).toHaveText("Abandoned");
});

const REPO_LONG = "repo-long";
const LONG_REPO = "platform-observability-exporter-internal-service-edition-2026-nospaces";
const LONG_TITLE =
  "Embed the web app with ETag, CSP, long-running cache revalidation and a very long title that wraps";
// Row 0 (merge) has the long repo and title; row 3 (doc) names a repo the system does not know.
const repoBoard: Board = {
  ...needsBoard,
  entries: needsBoard.entries.map((e, i) =>
    i === 0
      ? { ...e, title: LONG_TITLE, repo: REPO_LONG }
      : i === 3
        ? { ...e, repo: "repo-gone" }
        : e,
  ),
};
const addLongRepo = (fake: Fake) =>
  fake.setSystem({
    ...system,
    repos: [...system.repos, { ...system.repos[0], repo: REPO_LONG, name: LONG_REPO }],
  });
const repoCells = (page: Page, title: string) => group(page, title).locator("td .px-needs__repo");
// Ems, not pixels: text widths differ by OS font.
const em = (el: Locator) =>
  el.evaluate((node) => Number.parseFloat(getComputedStyle(node).fontSize));
const widthOf = async (el: Locator) => (await el.boundingBox())?.width ?? 0;
const modelBoard: Board = {
  ...repoBoard,
  entries: repoBoard.entries.map((e) => ({
    ...e,
    repo: REPO_LONG,
    assignee: { agent: { handle: "claude-1", agent: "claude", model: "claude-opus-5-5" } },
  })),
};
const overflow = (page: Page) =>
  page.evaluate(() => ({
    doc: document.documentElement.scrollWidth - document.documentElement.clientWidth,
    tables: [...document.querySelectorAll<HTMLElement>(".px-needs__scroll")].map(
      (el) => el.scrollWidth - el.clientWidth,
    ),
  }));

test("11 Repo column: system name, id fallback, full name in the tooltip, cut with an ellipsis", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "desktop table only");
  addLongRepo(fake);
  await open(page, fake, "fixed", repoBoard);
  await expect(repoCells(page, "Merge permission")).toHaveText([LONG_REPO, "pernix", "pernix"]);
  await expect(repoCells(page, "Doc approval")).toHaveText(["repo-gone", "pernix"]);
  const long = repoCells(page, "Merge permission").first();
  await expect(long).toHaveAttribute("title", LONG_REPO);
  expect(await long.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
  expect(await widthOf(long), "repo name at 1440 px").toBeGreaterThan(6 * (await em(long)));
});

test("11 Repo column: the tables fit at 1440 px; below, they scroll in their frame, never the page", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "desktop table only");
  addLongRepo(fake);
  for (const board of [repoBoard, modelBoard]) {
    await open(page, fake, "fixed", board);
    for (const width of [1440, 1000, 999, 700]) {
      await page.setViewportSize({ width, height: 900 });
      const now = await overflow(page);
      expect(now.doc, `document at ${width} px`).toBe(0);
      if (width === 1440) {
        for (const [i, px] of now.tables.entries()) {
          expect(px, `table ${i} at 1440 px`).toBe(0);
        }
      }
      if (width === 700) {
        const name = repoCells(page, "Merge permission").first();
        expect(await widthOf(name), "repo name at 700 px").toBeGreaterThan(4 * (await em(name)));
      }
    }
  }
});

test("D6a 5a: a waiting expert shows on Needs you, its card and its item until it ends, no reload", async ({
  fake,
  page,
  context,
}) => {
  fake.setBoard(chatsBoard());
  const board = await context.newPage();
  const item = await context.newPage();
  const boardErrors = await collectErrors(board);
  const itemErrors = await collectErrors(item);
  for (const p of [page, board, item]) await p.clock.setFixedTime(CHATS_NOW);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });

  await page.goto("/needs-you");
  const waits = group(page, "An expert waits for you");
  await expect(waits.getByText("It waits for your answer in its terminal.")).toBeVisible();
  await expect(waits.locator(".px-needs__item")).toHaveAttribute("href", `/items/${CHATS}`);

  await board.goto("/board");
  const card = board.locator(`[data-id="${CHATS}"]`);
  await expect(card.locator(".px-flag--waiting-human")).toContainText("Waiting on you");

  const top = item.locator(".px-item__top");
  const waitChip = top.locator(".px-flag--waiting-human", { hasText: "Waiting on you" });
  const info = (text: string) => top.getByRole("button", { name: `Reason: ${text}` });
  const release = fake.hold(`/api/items/${CHATS}/consultations`);
  await item.goto(`/items/${CHATS}`);
  await expect(waitChip).toBeVisible();
  await info("An expert waits for your answer.").click();
  await expect(item.getByRole("tooltip")).toContainText("An expert waits for your answer.");
  await item.keyboard.press("Escape");
  release();
  await expect(info("PostgreSQL DBA waits for your answer.")).toBeVisible();
  await info("PostgreSQL DBA waits for your answer.").click();
  await expect(item.getByRole("tooltip")).toContainText("PostgreSQL DBA waits for your answer.");
  await item.keyboard.press("Escape");
  await expect(item.locator('[aria-busy="true"]')).toHaveCount(0);
  const { violations } = await new AxeBuilder({ page: item })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(violations.map((v) => v.id)).toEqual([]);

  fake.setBoard(chatsBoard([]));
  fake.setItem(chatsItemEnded());
  fake.setConsults(CHATS, [chats.a, chats.b, chats.c, chatEnded()]);
  fake.emit(event(CHATS));
  await expect(group(page, "An expert waits for you")).toHaveCount(0);
  await expect(card.locator(".px-flag--waiting-human")).toHaveCount(0);
  await expect(waitChip).toHaveCount(0);
  expect([...boardErrors, ...itemErrors], "console errors").toEqual([]);
});

test("wait line sits under the row title on Needs you", async ({ fake, page }) => {
  await open(page, fake, "fixed", needsWithWait());
  const title = page.locator(".px-needs__title", { hasText: "Watch doorbell wake" }).first();
  const wait = page.locator(".px-needs__wait");
  await expect(wait).toHaveCount(1);
  await expect(wait).toContainText("Architect waits for your permission");
  const [t, w] = await Promise.all([title.boundingBox(), wait.boundingBox()]);
  expect(t).not.toBeNull();
  expect(w?.y).toBeGreaterThanOrEqual((t?.y ?? 0) + (t?.height ?? 0));
});
