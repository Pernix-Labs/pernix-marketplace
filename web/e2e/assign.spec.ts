import type { Page } from "@playwright/test";
import type { ItemView } from "../src/api";
import {
  ASSIGN,
  board,
  dagCapped,
  event,
  prMerged,
  SYS_NOW,
  startRefusal,
  systemHealthy,
  WAIT_SETS,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { choose, entry, expectEntry, openMenu } from "./menu";
import { agentPicker } from "./picker";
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
const CONFLICT = [/status of 409 /];

const tab = (page: Page) => page.getByRole("region", { name: "Assignments" });
const card = (page: Page, title: string) =>
  tab(page)
    .locator(".px-panel")
    .filter({ has: page.getByRole("heading", { name: title }) });
const action = (page: Page, name: string) =>
  page.locator(".px-ihead__actions button", { hasText: new RegExp(`^${name}$`) });
const banner = (page: Page) => page.locator(".px-item__notice > .px-banner");
const why = (page: Page, chip: string, text: string) =>
  page.locator(".px-ihead .px-flag", { hasText: chip }).getByRole("button", {
    name: `Reason: ${text}`,
    exact: true,
  });
const said = (page: Page) => page.locator('.px-item > [aria-live="polite"]');
const toasts = (page: Page) => page.locator(".px-toasts");
const sent = (fake: Fake, id: string) =>
  fake
    .commands()
    .filter((c) => c.item === id)
    .map((c) => c.body);

async function open(page: Page, fake: Fake, v: ItemView, isMobile: boolean) {
  fake.setItem(v);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(isMobile ? `/items/${v.id}` : `/items/${v.id}/assignments`);
  await expect.poll(() => fake.streams()).toBe(1);
  await expect(tab(page)).toBeVisible();
}

function push(fake: Fake, v: ItemView, key: string) {
  fake.setItem(v);
  fake.emit({ ...event(v.id, "assign"), id: { item: v.id, key, group: 0 } });
}

test("Ready to start: Start first Primary, Start card with pickers and caption, empty history", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake, ASSIGN.ready, isMobile);
  const buttons = page.locator(".px-ihead__actions > *");
  await expect(buttons.first()).toHaveText("Start");
  await expect(buttons.first()).toHaveClass(/px-btn--primary/);
  await expect(action(page, "Start")).toBeEnabled();
  const start = card(page, "Start");
  await expect(start.getByLabel("Agent", { exact: true })).toHaveAttribute("aria-haspopup", "menu");
  await expect(start.getByLabel("Agent", { exact: true })).toHaveText("Claude");
  await expect(start.getByLabel("Model", { exact: true })).toHaveText("Opus");
  await expect(start).toContainText(
    "Start asks the foreman to start the worker in its own Orca terminal. The item moves to In Progress once the worker is running.",
  );
  await expect(tab(page).getByRole("heading", { name: "This item has no runs yet" })).toBeVisible();
  await expect(tab(page)).toContainText(
    "Each start adds an attempt here with its agent, terminal and end reason.",
  );
  await expect(card(page, "Current assignment")).toHaveCount(0);
});

test("Start -> request-start; banner, busy Start and locked pickers come from the daemon's view", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake, ASSIGN.ready, isMobile);
  await action(page, "Start").click();
  await expect.poll(() => sent(fake, ASSIGN.ready.id)).toEqual([{ kind: "request-start" }]);
  await expect(said(page)).toHaveText("Start requested.");
  await expect(banner(page)).toContainText("Start requested");
  await expect(banner(page)).toContainText("Waiting for the foreman to start Claude · Opus.");
  await expect(action(page, "Start")).toHaveCount(0);
  await openMenu(page);
  await expect(entry(page, "Start")).toHaveAttribute("aria-disabled", "true");
  await expect(entry(page, "Start")).toContainText("Waits for the foreman to start the agent.");
  await page.keyboard.press("Escape");
  await expect(card(page, "Start").getByLabel("Agent", { exact: true })).toHaveAttribute(
    "aria-readonly",
    "true",
  );
});

test("Cancel request sends cancel-start-request; the banner clears from the answer", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake, ASSIGN.requested, isMobile);
  const cancel = banner(page).getByRole("button", { name: "Cancel request" });
  await cancel.click();
  await expect
    .poll(() => sent(fake, ASSIGN.requested.id))
    .toEqual([{ kind: "cancel-start-request", reason: null }]);
  await expect(said(page)).toHaveText("Start request cancelled.");
  await expect(banner(page)).toHaveCount(0);
  await expect(action(page, "Start")).toBeEnabled();
});

test("CL7: no model, the banner names the agent only", async ({ fake, page, isMobile }) => {
  await open(page, fake, ASSIGN.noModel, isMobile);
  await expect(banner(page)).toContainText("Waiting for the foreman to start OpenCode.");
});

test.describe("refusals", () => {
  test.use({ allowed: CONFLICT });
  test("nothing-held: No start request to cancel; the banner stays", async ({
    fake,
    page,
    isMobile,
  }) => {
    fake.onCommand(() => startRefusal("nothing-held"));
    await open(page, fake, ASSIGN.requested, isMobile);
    await banner(page).getByRole("button", { name: "Cancel request" }).click();
    await expect(toasts(page)).toContainText("No start request to cancel");
    await expect(said(page)).toHaveText("No start request to cancel");
    await expect(banner(page)).toContainText("Start requested");
  });
  for (const [r, text] of [
    ["assignment-open", "Already assigned"],
    ["actor-not-allowed", "Only you can request a start"],
  ] as const)
    test(`${r}: ${text}`, async ({ fake, page, isMobile }) => {
      fake.onCommand(() => startRefusal(r));
      await open(page, fake, ASSIGN.ready, isMobile);
      await action(page, "Start").click();
      await expect(toasts(page)).toContainText(text);
      await expect(said(page)).toHaveText(text);
      await expect(banner(page)).toHaveCount(0);
      await expect(action(page, "Start")).toBeEnabled();
    });
});

test("Working: current assignment card and history, newest first", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake, ASSIGN.working, isMobile);
  await expect(action(page, "Start")).toHaveCount(0);
  const cur = card(page, "Current assignment");
  await expect(cur.locator(".px-panel__meta")).toHaveText("Attempt #2");
  await expect(cur).toContainText("working · ");
  await expect(cur.locator(".px-agent__dot--working")).toHaveCount(1);
  for (const [k, val] of [
    ["Worktree", "/scratch/worktrees/pernix/watch-cursor"],
    ["Dispatch", "ctx_7b2b7c647a30"],
    ["Task", "task_1f07efe1b990"],
    ["Last push", "4e1b9c0"],
  ])
    await expect(cur.locator(".px-kv", { hasText: k })).toContainText(val);
  const hist = card(page, "Assignment history");
  await expect(hist.locator(".px-panel__meta")).toHaveText("2 attempts");
  const rows = hist.locator("tbody tr");
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText("#2");
  await expect(rows.nth(0)).toContainText("Running");
  await expect(rows.nth(1)).toContainText("#1");
  await expect(rows.nth(1)).toContainText("Failed: dispatch lost on restart");
  await expect(rows.nth(1)).toContainText("2f8e7aa");
  await expect(hist.locator("thead")).toBeVisible({ visible: !isMobile });
  await expect(tab(page).getByRole("heading", { name: "This item has no runs yet" })).toHaveCount(
    0,
  );
});

test("Orca not answering: the line keeps the last value with its age", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake, ASSIGN.frozen, isMobile);
  await expect(card(page, "Current assignment")).toContainText(/working · \S+ · as of 4m ago/);
});

test("Agent blocked on you: Waiting on you flag and blocked liveness", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake, ASSIGN.blocked, isMobile);
  await expect(page.locator(".px-ihead")).toContainText("Waiting on you");
  await expect(card(page, "Current assignment")).toContainText("blocked · ");
  await expect(card(page, "Current assignment").locator(".px-agent__dot--blocked")).toHaveCount(1);
});

test("Terminal gone: Error banner, Request restart sends request-start", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake, ASSIGN.gone, isMobile);
  await expect(banner(page)).toHaveClass(/px-banner--error/);
  await expect(banner(page)).toContainText("Claude's terminal is gone");
  await expect(banner(page)).toContainText(/No heartbeat since \d\d:\d\d\./);
  await expect(banner(page).getByRole("link", { name: "Open history" })).toHaveAttribute(
    "href",
    `/items/${ASSIGN.gone.id}/history`,
  );
  await expect(action(page, "Request restart")).toHaveClass(/px-btn--primary/);
  await expectEntry(page, "Drop assignment");
  await action(page, "Request restart").click();
  await expect.poll(() => sent(fake, ASSIGN.gone.id)).toEqual([{ kind: "request-start" }]);
  await expect(said(page)).toHaveText("Restart requested.");
  await expect(banner(page)).toHaveCount(2);
  await expect(banner(page).first()).toContainText("Claude's terminal is gone");
  await expect(banner(page).last()).toContainText("Restart requested");
});

test("Run failed: after Request restart, Cancel request is on every tab and sends the cancel", async ({
  fake,
  page,
  isMobile,
}) => {
  const v: ItemView = {
    ...ASSIGN.working,
    flags: [{ kind: "attention", reason: "dispatch-failed", raisedAt: SYS_NOW }],
  };
  await open(page, fake, v, isMobile);
  const cancel = page.getByRole("button", { name: "Cancel request" });
  await expect(action(page, "Request restart")).toBeEnabled();
  await expect(cancel).toHaveCount(0);
  await action(page, "Request restart").click();
  await expect(cancel).toHaveCount(1);
  for (const path of ["", "/threads", "/reports", "/history", "/assignments"]) {
    await page.goto(`/items/${v.id}${path}`);
    await expect(banner(page)).toContainText("Restart requested");
    await expect(cancel).toHaveCount(1);
  }
  await cancel.click();
  await expect
    .poll(() => sent(fake, v.id))
    .toEqual([{ kind: "request-start" }, { kind: "cancel-start-request", reason: null }]);
  await expect(said(page)).toHaveText("Start request cancelled.");
  await expect(cancel).toHaveCount(0);
  await expect(banner(page)).toHaveCount(0);
  await expect(action(page, "Request restart")).toBeEnabled();
});

test("Drop assignment opens the Move back to Planned confirm", async ({ fake, page, isMobile }) => {
  await open(page, fake, ASSIGN.gone, isMobile);
  await choose(page, "Drop assignment");
  const d = page.getByRole("dialog", { name: `Move ${ASSIGN.gone.id} back to Planned?` });
  await expect(d).toBeVisible();
  await expect(d).toContainText("This drops the current assignment.");
  await expect(d).toContainText(
    "Claude's assignment ends with reason dropped. The branch and its pushed commits stay.",
  );
  await d.getByRole("button", { name: "Move to Planned" }).click();
  await expect
    .poll(() => sent(fake, ASSIGN.gone.id))
    .toEqual([expect.objectContaining({ kind: "move", to: "planned" })]);
});

test("Run failed in QA: no restart, Drop assignment says the cost and sends the move", async ({
  fake,
  page,
  isMobile,
}) => {
  const v: ItemView = {
    ...ASSIGN.working,
    status: "qa",
    moves: ASSIGN.gone.moves,
    flags: [{ kind: "attention", reason: "dispatch-failed", raisedAt: SYS_NOW }],
  };
  await open(page, fake, v, isMobile);
  await expect(banner(page)).toHaveCount(0);
  await expect(action(page, "Request restart")).toHaveCount(0);
  await choose(page, "Drop assignment");
  const d = page.getByRole("dialog", { name: `Move ${v.id} back to Planned?` });
  await expect(d).toContainText("This drops the current assignment.");
  await d.getByRole("button", { name: "Move to Planned" }).click();
  await expect
    .poll(() => sent(fake, v.id))
    .toEqual([expect.objectContaining({ kind: "move", to: "planned" })]);
});

test("Run failed after the merge: no drop on any tab, and the chip Merged", async ({
  fake,
  page,
  isMobile,
}) => {
  const v: ItemView = {
    ...ASSIGN.working,
    status: "pr",
    pr: prMerged.pr,
    moves: ASSIGN.gone.moves,
    flags: [{ kind: "attention", reason: "dispatch-failed", raisedAt: SYS_NOW }],
  };
  await open(page, fake, v, isMobile);
  for (const path of ["/assignments", "", "/threads"]) {
    await page.goto(`/items/${v.id}${path}`);
    await expect(page.locator(".px-ihead .px-flag", { hasText: "Merged" })).toBeVisible();
    await expectEntry(page, "Move to…");
    await expectEntry(page, "Drop assignment", false);
    await expect(page.getByText("Drop the assignment")).toHaveCount(0);
  }
});

test("Spike report: the sentence on every tab leads to Accept report, which sends accept-spike", async ({
  fake,
  page,
  isMobile,
}) => {
  const v: ItemView = {
    ...ASSIGN.human,
    spike: { report: "at_0000000001", accepted: null },
    flags: [{ kind: "waiting-foreman", reason: "spike-review", raisedAt: SYS_NOW }],
  };
  await open(page, fake, v, isMobile);
  for (const path of ["/history", "/threads"]) {
    await page.goto(`/items/${v.id}${path}`);
    await expect(
      why(
        page,
        "Waiting on foreman",
        "You or the foreman can accept the report on the Overview tab.",
      ),
    ).toHaveCount(1);
  }
  await page.getByRole("link", { name: "Overview" }).click();
  await page.getByRole("button", { name: "Accept report" }).click();
  await expect
    .poll(() => sent(fake, v.id))
    .toEqual([expect.objectContaining({ kind: "accept-spike" })]);
});

test("You hold this item: card with logins and body, no Start card", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake, ASSIGN.human, isMobile);
  const held = card(page, "You hold this item");
  await expect(held).toContainText("octo");
  await expect(held).toContainText(
    "No agent starts this item while you hold it. Steps that need your machine stay with you. Done needs the Spike report accepted and a follow-up or a no-follow-up reason.",
  );
  await expect(card(page, "Start")).toHaveCount(0);
  await expect(action(page, "Start")).toHaveCount(0);
});

test("Done: read-only, history stays", async ({ fake, page, isMobile }) => {
  await open(page, fake, ASSIGN.done, isMobile);
  const rows = card(page, "Assignment history").locator("tbody tr");
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText("Done");
  await expect(card(page, "Current assignment")).toHaveCount(0);
  await expect(card(page, "Start")).toHaveCount(0);
});

test("offline disables Start, Cancel request, pickers, Request restart and Drop assignment", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake, ASSIGN.ready, isMobile);
  fake.down(true);
  await expect(action(page, "Start")).toBeDisabled();
  await expect(action(page, "Start")).toHaveAttribute("title", "Reconnect to send.");
  await expect(card(page, "Start").getByLabel("Agent", { exact: true })).toHaveAttribute(
    "aria-readonly",
    "true",
  );
  fake.down(false);
  await expect(action(page, "Start")).toBeEnabled({ timeout: 15_000 });

  await page.goto(
    isMobile ? `/items/${ASSIGN.requested.id}` : `/items/${ASSIGN.requested.id}/assignments`,
  );
  await expect(banner(page)).toContainText("Start requested");
  fake.down(true);
  const cancel = banner(page).getByRole("button", { name: "Cancel request" });
  await expect(cancel).toBeDisabled();
  await expect(cancel).toHaveAttribute("title", "Reconnect to send.");
  fake.down(false);
  await expect(cancel).toBeEnabled({ timeout: 15_000 });

  await page.goto(isMobile ? `/items/${ASSIGN.gone.id}` : `/items/${ASSIGN.gone.id}/assignments`);
  await expect(action(page, "Request restart")).toBeEnabled();
  fake.down(true);
  await expect(action(page, "Request restart")).toBeDisabled();
  await expect(action(page, "Request restart")).toHaveAttribute("title", "Reconnect to send.");
  await openMenu(page);
  await expect(entry(page, "Drop assignment")).toHaveAttribute("aria-disabled", "true");
  await expect(entry(page, "Drop assignment")).toContainText("Reconnect to send.");
  await page.keyboard.press("Escape");
  fake.down(false);
  await expect(action(page, "Request restart")).toBeEnabled({ timeout: 15_000 });
  expect(fake.commands()).toEqual([]);
});

test("another login's item: no Start; Cancel request and pickers read-only with the reason", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake, { ...ASSIGN.requested, writable: false }, isMobile);
  await expect(action(page, "Start")).toHaveCount(0);
  const cancel = banner(page).getByRole("button", { name: "Cancel request" });
  await expect(cancel).toBeDisabled();
  await expect(cancel).toHaveAttribute(
    "title",
    "This item is on another login's board. It can't be changed here.",
  );
  await expect(card(page, "Start").getByLabel("Agent", { exact: true })).toHaveAttribute(
    "aria-readonly",
    "true",
  );
});

test("SSE updates banner, buttons and cards without reload", async ({ fake, page, isMobile }) => {
  await open(page, fake, ASSIGN.ready, isMobile);
  await page.evaluate(() => {
    (window as unknown as { __stay: number }).__stay = 1;
  });
  push(fake, { ...ASSIGN.ready, startRequest: { by: "system", at: 0, restart: false } }, "sse-1");
  await expect(banner(page)).toContainText("Start requested");
  await expect(action(page, "Start")).toHaveCount(0);
  await openMenu(page);
  await expect(entry(page, "Start")).toHaveAttribute("aria-disabled", "true");
  await expect(entry(page, "Start")).toContainText("Waits for the foreman to start the agent.");
  await page.keyboard.press("Escape");
  push(fake, { ...ASSIGN.working, id: ASSIGN.ready.id }, "sse-2");
  await expect(banner(page)).toHaveCount(0);
  await expect(card(page, "Current assignment")).toContainText("working · ");
  await expect(card(page, "Start")).toHaveCount(0);
  push(fake, { ...ASSIGN.gone, id: ASSIGN.ready.id }, "sse-3");
  await expect(banner(page)).toContainText("Claude's terminal is gone");
  await expect(action(page, "Request restart")).toBeVisible();
  expect(await page.evaluate(() => (window as unknown as { __stay?: number }).__stay)).toBe(1);
});

async function pick(page: Page, label: string, option: string) {
  await agentPicker(card(page, "Start"), label).click();
  await page
    .getByRole("menuitemradio")
    .filter({ hasText: new RegExp(`^${option}`) })
    .first()
    .click();
}

test("Start card edits send edit-agent-model and edit-effort (R2.7)", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake, ASSIGN.ready, isMobile);
  await pick(page, "Model", "Sonnet");
  await expect
    .poll(() => sent(fake, ASSIGN.ready.id)[0])
    .toEqual({ kind: "edit-agent-model", agent: "claude", model: "sonnet" });
  await expect(card(page, "Start").getByLabel("Model", { exact: true })).toHaveText("Sonnet");
  const before = sent(fake, ASSIGN.ready.id).length;
  await pick(page, "Effort", "high");
  await expect
    .poll(() => sent(fake, ASSIGN.ready.id).slice(before))
    .toEqual([{ kind: "edit-effort", effort: "high" }]);
  await expect(card(page, "Start").getByLabel("Effort", { exact: true })).toHaveText("high");
});

test("Start card model change clears the effort before edit-agent-model (F1)", async ({
  fake,
  page,
  isMobile,
}) => {
  const v: ItemView = { ...ASSIGN.ready, agent: "codex", model: "gpt-5", effort: "minimal" };
  await open(page, fake, v, isMobile);
  await pick(page, "Model", "GPT-5 Mini");
  await expect
    .poll(() => sent(fake, v.id))
    .toEqual([
      { kind: "edit-effort", effort: null },
      { kind: "edit-agent-model", agent: "codex", model: "gpt-5-mini" },
    ]);
  await expect(card(page, "Start").getByLabel("Model", { exact: true })).toHaveText("GPT-5 Mini");
  await expect(toasts(page).locator(".px-toast--error")).toHaveCount(0);
});

test("Start card agent change away from an unlisted saved agent with an effort (review 2 F1)", async ({
  fake,
  page,
  isMobile,
}) => {
  const v: ItemView = { ...ASSIGN.ready, agent: "gemini", model: "flash", effort: "high" };
  await open(page, fake, v, isMobile);
  await pick(page, "Agent", "Codex");
  await expect
    .poll(() => sent(fake, v.id))
    .toEqual([
      { kind: "edit-agent-model", agent: "codex", model: null },
      { kind: "edit-effort", effort: null },
    ]);
  await expect(card(page, "Start").getByLabel("Agent", { exact: true })).toHaveText("Codex");
  await expect(toasts(page).locator(".px-toast--error")).toHaveCount(0);
});

test.describe("start preconditions", () => {
  test.use({ allowed: CONFLICT });
  test("Start with no model: the R12.1 matrix text (review 2 F6)", async ({
    fake,
    page,
    isMobile,
  }) => {
    await open(page, fake, { ...ASSIGN.ready, model: null, effort: null }, isMobile);
    await action(page, "Start").click();
    await expect(toasts(page)).toContainText("Choose a model.");
    await expect(banner(page)).toHaveCount(0);
  });
});

test("CL10: the tooltip of the limit chip follows each board read's count/limit (R7.5, F2, F11)", async ({
  fake,
  page,
  isMobile,
}) => {
  fake.setSystem(systemHealthy);
  const v: ItemView = {
    ...ASSIGN.ready,
    flags: [{ kind: "blocked", reason: "capacity", raisedAt: SYS_NOW }],
  };
  fake.setBoard({ ...board, inProgress: { count: 3, limit: 5 } });
  await open(page, fake, v, isMobile);
  await expect(why(page, "Item limit reached", "3 of 5 items are in progress.")).toHaveCount(1);
  fake.setBoard({ ...board, inProgress: { count: 4, limit: 6 } });
  push(fake, v, "k-ip");
  await expect(why(page, "Item limit reached", "4 of 6 items are in progress.")).toHaveCount(1);
});

test("CL10: a capacity-blocked item names the in-progress limit once on every tab (R7.4)", async ({
  fake,
  page,
  isMobile,
}) => {
  fake.setSystem(systemHealthy);
  const v: ItemView = {
    ...ASSIGN.ready,
    flags: [{ kind: "blocked", reason: "capacity", raisedAt: SYS_NOW }],
  };
  await open(page, fake, v, isMobile);
  await expect(card(page, "Start")).toContainText(
    "Your request waits until an item leaves In Progress.",
  );
  for (const path of ["/assignments", "", "/threads", "/reports", "/history"]) {
    await page.goto(`/items/${v.id}${path}`);
    if (path === "/assignments") await expect(card(page, "Start")).toBeVisible();
    await expect(page.getByText("Item limit reached")).toHaveCount(1);
    await expect(why(page, "Item limit reached", "3 of 5 items are in progress.")).toHaveCount(1);
  }
});

test("Agent blocked on you: the Waiting on you flag shows its age (R4.3)", async ({
  fake,
  page,
  isMobile,
}) => {
  await page.clock.setFixedTime(SYS_NOW);
  await open(page, fake, ASSIGN.blocked, isMobile);
  const flag = page.locator(".px-ihead .px-flag", { hasText: "Waiting on you" });
  await expect(flag.locator(".px-flag__age")).toHaveText("12m");
});

test("Heartbeat: gone reads <HH:MM>, <age> ago as in the 08 frame; working shows the age", async ({
  fake,
  page,
  isMobile,
}) => {
  await page.clock.setFixedTime(SYS_NOW);
  const heartbeat = () =>
    card(page, "Current assignment").locator(".px-kv", { hasText: "Heartbeat" });
  await open(page, fake, ASSIGN.gone, isMobile);
  const hm = await page.evaluate(
    (t) => new Date(t).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" }),
    SYS_NOW - 6 * 60_000,
  );
  await expect(heartbeat()).toContainText(`${hm}, 6m ago`);
  await open(page, fake, ASSIGN.working, isMobile);
  await expect(heartbeat()).toContainText(/Heartbeat\s*6m ago$/);
});

test("Last push with age present and absent, current and history", async ({
  fake,
  page,
  isMobile,
}) => {
  await page.clock.setFixedTime(SYS_NOW);
  const last = () => card(page, "Current assignment").locator(".px-kv", { hasText: "Last push" });
  const rows = () => card(page, "Assignment history").locator("tbody tr td:last-child");
  await open(page, fake, ASSIGN.working, isMobile);
  await expect(last()).toContainText(/Last push\s*4e1b9c0$/);
  await expect(rows()).toHaveText(["4e1b9c0", "2f8e7aa"]);
  await open(page, fake, ASSIGN.pushed, isMobile);
  await expect(last()).toContainText(/Last push\s*4e1b9c0 · 5m ago$/);
  await expect(rows()).toHaveText(["4e1b9c0 · 5m ago", "2f8e7aa · 20h ago"]);
});

const twoLimits: ItemView = {
  ...dagCapped,
  descriptionHtml: Array.from({ length: 80 }, (_, i) => `<p>Line ${i + 1}</p>`).join(""),
  review: { ...dagCapped.review, rejections: 3, heldSince: 1 },
};

test("a waiting agent and two limits: three banners that do not touch", async ({ fake, page }) => {
  fake.setItem({ ...twoLimits, ...WAIT_SETS.one });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${twoLimits.id}`);
  await expect(banner(page)).toHaveCount(3);
  await expect(banner(page).first()).toContainText("An agent waits for you");
  const gaps = () =>
    banner(page).evaluateAll((els) => {
      const box = els.map((el) => el.getBoundingClientRect());
      return box.slice(1).map((b, i) => Math.round(b.top - box[i].bottom));
    });
  // As far apart as the other blocks of the page.
  const gap = await page
    .locator(".px-item")
    .evaluate((el) => Math.round(Number.parseFloat(getComputedStyle(el).rowGap)));
  expect(gap).toBeGreaterThan(0);
  await expect.poll(gaps).toEqual([gap, gap]);
});

for (const place of ["page", "dialog"] as const)
  test(`limits and a start request that come and go keep the line in place without scroll anchoring, ${place}`, async ({
    fake,
    page,
  }) => {
    // As Safari: no `overflow-anchor`.
    await page.addInitScript(() => {
      const real = CSS.supports.bind(CSS) as (...a: string[]) => boolean;
      CSS.supports = (...a: string[]) => a[0] !== "overflow-anchor" && real(...a);
      addEventListener("DOMContentLoaded", () => {
        const s = new CSSStyleSheet();
        s.replaceSync("* { overflow-anchor: none !important }");
        document.adoptedStyleSheets = [s];
      });
    });
    const none = { ...twoLimits, flags: [], dag: undefined, review: dagCapped.review };
    fake.setItem(none);
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(place === "page" ? `/items/${none.id}` : `/board?item=${none.id}`);
    const line = page.getByText("Line 45", { exact: true });
    const y = () => line.evaluate((el) => Math.round(el.getBoundingClientRect().top));
    await expect(line).toBeVisible();
    await expect.poll(() => fake.streams()).toBe(1);
    // The dialog is scaled while it opens.
    await expect
      .poll(() =>
        page.evaluate(
          () => document.querySelector(".px-dialog, .px-sheet")?.getAnimations().length ?? 0,
        ),
      )
      .toBe(0);
    await page.evaluate(() =>
      (
        document.querySelector(".px-dialog__body, .px-sheet__body") ?? document.documentElement
      ).scrollTo({ top: 900, behavior: "instant" }),
    );
    const was = await y();
    const requested = { ...twoLimits, startRequest: ASSIGN.requested.startRequest };
    for (const [step, [v, count]] of (
      [
        [twoLimits, 2],
        [requested, 3],
        [twoLimits, 2],
        [{ ...twoLimits, ...WAIT_SETS.one }, 3],
        [twoLimits, 2],
        [none, 0],
      ] as const
    ).entries()) {
      push(fake, v, `limits-${step}`);
      await expect(banner(page)).toHaveCount(count);
      await expect.poll(y).toBe(was);
    }
  });
