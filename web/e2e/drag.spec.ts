import type { Page } from "@playwright/test";
import type { BoardEntry, ItemView, MoveVerdictView, Status } from "../src/api";
import {
  applied,
  boardOf,
  entryWithMoves,
  itemOf,
  type MoveScenario,
  movesFor,
  ruleError,
  skipsBoard,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

type Post = { key: string | undefined; body: unknown };

const test = shared.extend<{ expected: string[]; posts: Post[]; mobileSheet: boolean }>({
  mobileSheet: [false, { option: true }],
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  expected: async ({}, use) => use([]),
  page: async ({ context, expected }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    for (const x of expected) {
      const i = errors.indexOf(x);
      expect(i, `expected console error: ${x}`).toBeGreaterThanOrEqual(0);
      errors.splice(i, 1);
    }
    expect(errors, "console errors, page errors or CSP violations").toEqual([]);
  },
  posts: [
    async ({ page }, use) => {
      const posts: Post[] = [];
      page.on("request", (r) => {
        if (r.method() === "POST" && /\/api\/items\/[^/]+\/commands$/.test(r.url()))
          posts.push({ key: r.headers()["idempotency-key"], body: r.postDataJSON() });
      });
      await use(posts);
      const bodies = new Map<string | undefined, string>();
      for (const p of posts) {
        expect(p.key, "Idempotency-Key").toBeTruthy();
        const b = JSON.stringify(p.body);
        expect(bodies.get(p.key) ?? b, "key reused for another body").toBe(b);
        bodies.set(p.key, b);
      }
    },
    { auto: true },
  ],
});

test.skip(({ isMobile, mobileSheet }) => isMobile !== mobileSheet, "drag is desktop only");

const REFUSED = "Failed to load resource: the server responded with a status of 409 (Conflict)";
const reads = (fake: Fake, r: string) => fake.requests.filter((x) => x === r).length;
const col = (page: Page, s: Status) => page.locator(`.px-col[data-status="${s}"]`);
const inCol = (page: Page, s: Status, id: string) =>
  col(page, s).locator(`.px-card[data-id="${id}"]`);

async function box(l: ReturnType<Page["locator"]>) {
  const b = await l.boundingBox();
  if (!b) throw new Error("no box");
  return b;
}

function setup(fake: Fake, from: Status = "in-progress", scenario?: MoveScenario) {
  const b = boardOf(24);
  fake.setBoard(b);
  const e = b.entries.find((x) => x.status === from) as BoardEntry;
  fake.setItem(itemOf(e, { moves: movesFor(from, scenario) }));
  return { b, e };
}

async function ready(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

const scrollEnd = (page: Page) =>
  page
    .locator(".px-board__cols")
    .evaluate((el) => el.scrollTo({ left: el.scrollWidth, behavior: "instant" }));

async function lift(page: Page, e: BoardEntry) {
  await expect(page.locator("[inert]")).toHaveCount(0); // a closed dialog lifts inert a frame later
  const b = await box(inCol(page, e.status, e.id));
  await page.mouse.move(b.x + 20, b.y + 20);
  await page.mouse.down();
  await page.mouse.move(b.x + 30, b.y + 30, { steps: 2 });
  await expect(page.locator(".px-card--ghost")).toHaveCount(1);
}

async function over(page: Page, s: Status) {
  const b = await box(col(page, s));
  await page.mouse.move(b.x + b.width / 2, b.y + 20, { steps: 4 });
}

async function drop(page: Page, e: BoardEntry, to: Status) {
  await lift(page, e);
  await over(page, to);
  await page.mouse.up();
}

const commands = (fake: Fake, id: string) => reads(fake, `POST /api/items/${id}/commands`);
const toast = (page: Page, text: string) => page.locator(".px-toasts").getByText(text);

test("allowed columns accent with hint; rejected text only under the pointer; drop there returns", async ({
  fake,
  page,
}) => {
  const { e } = setup(fake, "in-progress", "assignee-required");
  await ready(page, fake);
  await lift(page, e);
  await expect(col(page, "specifying")).toHaveClass(/px-col--accept/);
  await expect(col(page, "specifying").locator(".px-col__drop")).toHaveText(
    "Drop to move back to Specifying",
  );
  await expect(col(page, "abandoned").locator(".px-col__drop")).toHaveText(
    "Drop to move to Abandoned",
  );
  const rejected = col(page, "code-review");
  await expect(rejected).not.toHaveClass(/px-col--reject/);
  await expect(rejected.locator(".px-col__drop")).toHaveCount(0);
  await expect(col(page, "qa").locator(".px-col__drop")).toHaveCount(0);

  await over(page, "code-review");
  await expect(rejected).toHaveClass(/px-col--reject/);
  await expect(rejected.locator(".px-col__drop")).toHaveText(
    "Needs an assignee. Assign it first, or ask the foreman to start it.",
  );
  await over(page, "planned");
  await expect(rejected.locator(".px-col__drop")).toHaveCount(0);

  await over(page, "code-review");
  await page.mouse.up();
  await expect(page.locator(".px-card--ghost")).toHaveCount(0);
  await expect(inCol(page, "in-progress", e.id)).toBeVisible();
  await page.waitForTimeout(300);
  expect(commands(fake, e.id)).toBe(0);
});

test("moves in flight: columns stay neutral, the drop waits, then resolves", async ({
  fake,
  page,
}) => {
  const { e } = setup(fake);
  await ready(page, fake);
  const release = fake.hold(`/api/items/${e.id}`);
  await lift(page, e);
  await over(page, "code-review");
  await expect(page.locator("html")).toHaveClass(/px-drag--wait/);
  await expect(page.locator(".px-col--accept, .px-col--reject, .px-col__drop")).toHaveCount(0);
  await page.mouse.up();
  await expect(page.locator(".px-card--ghost")).toHaveCount(1);
  await expect(page.locator("html")).toHaveClass(/px-drag--wait/);
  await expect.poll(() => reads(fake, `GET /api/items/${e.id}`)).toBe(1);
  expect(commands(fake, e.id)).toBe(0);
  release();
  await expect(inCol(page, "code-review", e.id)).toBeVisible();
  await expect(page.locator(".px-card--ghost")).toHaveCount(0);
  await expect(page.locator("html")).not.toHaveClass(/px-drag/);
  await expect.poll(() => commands(fake, e.id)).toBe(1);
});

test("optimistic move, then Applied, then a contradicting board read wins", async ({
  fake,
  page,
  posts,
}) => {
  const { e } = setup(fake);
  fake.onCommand((id) => ({ status: 200, body: applied(id) })); // the board keeps the old status
  await ready(page, fake);
  const release = fake.hold(`/api/items/${e.id}/commands`);
  await drop(page, e, "code-review");
  await expect.poll(() => commands(fake, e.id)).toBe(1);
  await expect(inCol(page, "code-review", e.id)).toBeVisible();
  await expect(inCol(page, "in-progress", e.id)).toHaveCount(0);
  expect(posts[0].body).toEqual({
    kind: "move",
    to: "code-review",
    reason: null,
    quote: null,
    supersededBy: null,
    pr: null,
  });

  release();
  await expect(page.locator(".px-sr-only[role=status]")).toHaveText(
    `Moved ${e.id} to Code Review.`,
  );
  await expect(inCol(page, "code-review", e.id)).toBeVisible();

  const n = reads(fake, "GET /api/board");
  fake.dropStreams();
  await expect.poll(() => reads(fake, "GET /api/board")).toBeGreaterThan(n);
  await expect(inCol(page, "in-progress", e.id)).toBeVisible();
  await expect(inCol(page, "code-review", e.id)).toHaveCount(0);
});

test("preconditions refusal opens Failed precondition and rolls back", async ({
  fake,
  page,
  expected,
}) => {
  expected.push(REFUSED);
  const { e } = setup(fake);
  fake.onCommand(() => ({
    status: 409,
    body: ruleError({
      preconditions: {
        row: "T4",
        checked: ["title-valid", "description-set"],
        failed: ["description-set"],
        primary: "description-missing",
      },
    }),
  }));
  await ready(page, fake);
  await drop(page, e, "code-review");
  const dialog = page.getByRole("dialog", { name: "Can't move to Code Review" });
  await expect(dialog).toContainText("The daemon rejected the move. Nothing changed.");
  await expect(dialog).toContainText(`Moving ${e.id} to Code Review needs:`);
  await expect(dialog.locator(".px-mv-check")).toHaveText([
    "Pass: A valid title",
    "Fail: A description",
  ]);
  await expect(inCol(page, "in-progress", e.id)).toBeVisible();
  await dialog.getByRole("button", { name: "Got it" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(inCol(page, "in-progress", e.id)).toBeVisible();
});

test("other rule refusal shows an Error toast and rolls back", async ({ fake, page, expected }) => {
  expected.push(REFUSED);
  const { e } = setup(fake);
  fake.onCommand(() => ({ status: 409, body: ruleError("item-terminal") }));
  await ready(page, fake);
  await drop(page, e, "code-review");
  await expect(toast(page, "This item is read-only.")).toBeVisible();
  await expect(inCol(page, "in-progress", e.id)).toBeVisible();
  await expect(inCol(page, "code-review", e.id)).toHaveCount(0);
});

test("assignee-required refusal (engine 409 shape) shows the daemon's reason in Failed precondition", async ({
  fake,
  page,
  expected,
}) => {
  expected.push(REFUSED);
  const { e } = setup(fake, "planned");
  fake.onCommand(() => ({
    status: 409,
    body: ruleError({
      preconditions: {
        row: "T4",
        checked: ["assignee-resolved"],
        failed: ["assignee-resolved"],
        primary: "assignee-required",
      },
    }),
  }));
  await ready(page, fake);
  await drop(page, e, "specifying");
  const dialog = page.getByRole("dialog", { name: "Can't move to Specifying" });
  await expect(dialog).toContainText(
    "Needs an assignee. Assign it first, or ask the foreman to start it.",
  );
  await expect(inCol(page, "planned", e.id)).toBeVisible();
});

test("network failure retries once with the same key, then rolls back with an Error toast", async ({
  fake,
  page,
  posts,
}) => {
  const { e } = setup(fake);
  fake.onCommand(() => "destroy");
  await ready(page, fake);
  await drop(page, e, "code-review");
  await expect(toast(page, `Couldn't confirm the move of ${e.id}.`)).toBeVisible();
  // Chromium may itself resend on a reset socket, so count keys, not requests.
  expect(posts.length).toBeGreaterThanOrEqual(2);
  expect(new Set(posts.map((p) => p.key)).size).toBe(1);
  await expect(inCol(page, "in-progress", e.id)).toBeVisible();
  await expect(inCol(page, "code-review", e.id)).toHaveCount(0);
});

test("Abandon: reason required, then reason and supersededBy sent", async ({
  fake,
  page,
  posts,
}) => {
  const { b, e } = setup(fake, "pr", "superseded-by");
  const other = b.entries.find((x) => x.id !== e.id) as BoardEntry;
  await ready(page, fake);
  await scrollEnd(page);
  await drop(page, e, "abandoned");
  const dialog = page.getByRole("dialog", { name: `Abandon ${e.id}?` });
  await expect(dialog).toContainText(
    "It becomes read-only. Threads freeze and the assignment ends.",
  );
  const primary = dialog.getByRole("button", { name: "Abandon item" });
  await expect(primary).toBeDisabled();
  await dialog.getByLabel("Superseded by (optional)").selectOption(other.id);
  await expect(primary).toBeDisabled();
  await dialog.getByLabel("Reason").fill("Replaced");
  await primary.click();
  await expect(dialog).toHaveCount(0);
  await expect.poll(() => posts.length).toBe(1);
  expect(posts[0].body).toEqual({
    kind: "move",
    to: "abandoned",
    reason: "Replaced",
    quote: null,
    supersededBy: other.id,
    pr: null,
  });
});

test("Move back asks to confirm with a reason", async ({ fake, page, posts }) => {
  const { e } = setup(fake);
  await ready(page, fake);
  await drop(page, e, "specifying");
  const dialog = page.getByRole("dialog", { name: `Move ${e.id} back to Specifying?` });
  await expect(dialog).toContainText("This drops the current assignment.");
  const primary = dialog.getByRole("button", { name: "Move to Specifying" });
  await expect(primary).toBeDisabled();
  await dialog.getByLabel("Reason").fill("Scope changed");
  await primary.click();
  await expect(inCol(page, "specifying", e.id)).toBeVisible();
  await expect.poll(() => posts.length).toBe(1);
  expect(posts[0].body).toEqual({
    kind: "move",
    to: "specifying",
    reason: "Scope changed",
    quote: null,
    supersededBy: null,
    pr: null,
  });
});

const said = (page: Page) => page.locator(".px-sr-only[role=status]");

test("Override outside the held stage (T7) only lifts the hold, then sends the move", async ({
  fake,
  page,
  posts,
}) => {
  const { e } = setup(fake, "in-progress", "override");
  await ready(page, fake);
  await drop(page, e, "code-review");
  const dialog = page.getByRole("dialog", { name: "Override the round cap" });
  await expect(dialog).toContainText(`Lets ${e.id} enter Code Review round 1.`);
  await expect(dialog).toContainText("Round cap reached");
  const primary = dialog.getByRole("button", { name: "Override" });
  await expect(primary).toBeDisabled();
  await dialog.getByLabel("Reason").fill("Reviewer is wrong");
  const release = fake.hold(`/api/items/${e.id}/commands`);
  await primary.click();
  await expect.poll(() => posts.length).toBe(1);
  expect(posts[0].body).toEqual({ kind: "override", reason: "Reviewer is wrong" });
  await expect(inCol(page, "in-progress", e.id)).toBeVisible();
  release();
  await expect.poll(() => posts.length).toBe(2);
  expect(posts[1].body).toEqual({
    kind: "move",
    to: "code-review",
    reason: null,
    quote: null,
    supersededBy: null,
    pr: null,
  });
  await expect(said(page)).toHaveText(`Moved ${e.id} to Code Review.`);
  await expect(inCol(page, "code-review", e.id)).toBeVisible();
});

test("Override in the held stage (T8) is the move back: one command", async ({
  fake,
  page,
  posts,
}) => {
  const { e } = setup(fake, "code-review", "override");
  await ready(page, fake);
  await drop(page, e, "in-progress");
  const dialog = page.getByRole("dialog", { name: "Override the round cap" });
  await dialog.getByLabel("Reason").fill("Reviewer is wrong");
  await dialog.getByRole("button", { name: "Override" }).click();
  await expect(said(page)).toHaveText(`Moved ${e.id} to In Progress.`);
  await expect(inCol(page, "in-progress", e.id)).toBeVisible();
  await page.waitForTimeout(300);
  expect(posts.map((p) => p.body)).toEqual([{ kind: "override", reason: "Reviewer is wrong" }]);
});

test("going offline closes an open board dialog and sends nothing", async ({ fake, page }) => {
  const { e } = setup(fake);
  await ready(page, fake);
  await drop(page, e, "specifying");
  const dialog = page.getByRole("dialog", { name: `Move ${e.id} back to Specifying?` });
  await expect(dialog).toBeVisible();
  fake.down(true);
  await expect(dialog).toHaveCount(0);
  expect(commands(fake, e.id)).toBe(0);
});

test("going offline while the dialog chunk loads opens no dialog", async ({ fake, page }) => {
  const { e } = setup(fake);
  let requested = () => {};
  const asked = new Promise<void>((ok) => (requested = ok));
  let release = () => {};
  const gate = new Promise<void>((ok) => (release = ok));
  await page.route(/\/assets\/dialogs-[^/]+\.js$/, async (route) => {
    requested();
    await gate;
    await route.continue();
  });
  await ready(page, fake);
  await drop(page, e, "specifying");
  await asked;
  fake.down(true);
  await expect(page.locator(".px-conn--connected")).toHaveCount(0);
  release();
  await page.waitForTimeout(300);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect(commands(fake, e.id)).toBe(0);
});

test("a pending drop ending does not clear a second drag's classes", async ({ fake, page }) => {
  const { b, e } = setup(fake);
  const other = b.entries.find((x) => x.status === "planned") as BoardEntry;
  await ready(page, fake);
  const release = fake.hold(`/api/items/${e.id}`);
  await drop(page, e, "code-review");
  await expect(page.locator("html")).toHaveClass(/px-drag--wait/);
  const o = await box(inCol(page, other.status, other.id));
  await page.mouse.move(o.x + 20, o.y + 20);
  await page.mouse.down();
  await page.mouse.move(o.x + 30, o.y + 30, { steps: 2 });
  await expect(page.locator(".px-card--ghost")).toHaveCount(2);
  release();
  await expect(inCol(page, "code-review", e.id)).toBeVisible();
  await expect(page.locator(".px-card--ghost")).toHaveCount(1);
  await expect(page.locator("html")).toHaveClass(/(^| )px-drag( |$)/);
  await page.mouse.up();
  await expect(page.locator("html")).not.toHaveClass(/px-drag/);
});

test("Cancel and Escape in a dialog change nothing", async ({ fake, page }) => {
  const { e } = setup(fake);
  await ready(page, fake);
  await drop(page, e, "specifying");
  const dialog = page.getByRole("dialog", { name: `Move ${e.id} back to Specifying?` });
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toHaveCount(0);
  await drop(page, e, "specifying");
  // Preact runs the modal's focus effect after paint; a user's Escape comes after it.
  await expect.poll(() => dialog.evaluate((d) => d.contains(document.activeElement))).toBe(true);
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(inCol(page, "in-progress", e.id)).toBeVisible();
  expect(commands(fake, e.id)).toBe(0);
});

test("Escape cancels a drag", async ({ fake, page }) => {
  const { e } = setup(fake);
  await ready(page, fake);
  await lift(page, e);
  await over(page, "code-review");
  await expect(col(page, "code-review")).toHaveClass(/px-col--accept/);
  await page.keyboard.press("Escape");
  await expect(page.locator(".px-card--ghost")).toHaveCount(0);
  await expect(page.locator("html")).not.toHaveClass(/px-drag/);
  await expect(page.locator(".px-col--accept")).toHaveCount(0);
  await expect(inCol(page, "in-progress", e.id)).toBeVisible();
  await page.mouse.up();
  await page.waitForTimeout(300);
  expect(commands(fake, e.id)).toBe(0);
});

test("release after Escape does not open the item", async ({ fake, page }) => {
  const { e } = setup(fake);
  await ready(page, fake);
  await lift(page, e);
  await over(page, "code-review");
  await page.keyboard.press("Escape");
  await expect(page.locator(".px-card--ghost")).toHaveCount(0);
  // Release on the card itself, where an unsuppressed click would open the item.
  const b = await box(inCol(page, "in-progress", e.id));
  await page.mouse.move(b.x + 20, b.y + 20, { steps: 5 });
  await page.mouse.up();
  await page.waitForTimeout(300);
  await expect(page).toHaveURL(/\/board$/, { timeout: 1000 });
});

async function expectNoDrag(page: Page, fake: Fake, e: BoardEntry) {
  const n = reads(fake, `GET /api/items/${e.id}`);
  const b = await box(inCol(page, e.status, e.id));
  await page.mouse.move(b.x + 20, b.y + 20);
  await page.mouse.down();
  await page.mouse.move(b.x + 80, b.y + 60, { steps: 5 });
  await expect(page.locator(".px-card--ghost")).toHaveCount(0);
  await expect(page.locator("html")).not.toHaveClass(/px-drag/);
  expect(reads(fake, `GET /api/items/${e.id}`)).toBe(n);
  // Release back on the card: a plain press on a link that cannot drag opens the item.
  await page.mouse.move(b.x + 20, b.y + 20, { steps: 5 });
  await page.mouse.up();
  await expect(page).toHaveURL(new RegExp(`/items/${e.id}$`));
}

test("not draggable when offline", async ({ fake, page }) => {
  const { e } = setup(fake);
  await page.clock.install();
  await ready(page, fake);
  fake.down(true);
  await expect(page.locator(".px-conn--reconnecting, .px-toasts").first()).toBeVisible();
  await page.clock.runFor(10_000);
  await expect(page.getByRole("alert")).toContainText("Can't reach pernixd");
  await expectNoDrag(page, fake, e);
});

test("not draggable when the entry is not writable, or Done", async ({ fake, page }) => {
  const b = boardOf(24);
  const locked = b.entries.find((x) => x.status === "in-progress") as BoardEntry;
  locked.writable = false;
  const done = b.entries.find((x) => x.status === "done") as BoardEntry;
  fake.setBoard(b);
  await ready(page, fake);
  await expect(inCol(page, "in-progress", locked.id)).not.toHaveClass(/px-card--movable/);
  await expectNoDrag(page, fake, locked);
  await page.goBack();
  await expect(page).toHaveURL(/\/board$/);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await scrollEnd(page);
  await expect(inCol(page, "done", done.id)).toHaveClass(/px-card--readonly/);
  await expectNoDrag(page, fake, done);
});

const NEEDS_ASSIGNEE = "Needs an assignee. Assign it first, or ask the foreman to start it.";
const itemReads = (fake: Fake, id: string) => reads(fake, `GET /api/items/${id}`);

/** Like setup, but the board entry carries `moves` (DS8). */
function setupMoves(fake: Fake, from: Status = "in-progress", moves = movesFor(from)) {
  const b = boardOf(24);
  const i = b.entries.findIndex((x) => x.status === from);
  const e = entryWithMoves(b.entries[i], { moves });
  e.statusSince = Math.max(...b.entries.map((x) => x.statusSince)) + 1;
  b.entries[i] = e;
  fake.setBoard(b);
  fake.setItem(itemOf(e, { moves }));
  return { b, e };
}

/** Planned: In Progress allowed but `needs.assignee` (T4/T5); other moves as movesFor. */
function plannedNeedsAssignee() {
  const moves = movesFor("planned");
  const fwd = moves.find((m) => m.to === "specifying")?.verdict as Extract<
    MoveVerdictView,
    { allowed: unknown }
  >;
  return moves.map((m) =>
    m.to === "in-progress"
      ? { to: m.to, verdict: { allowed: { needs: { ...fwd.allowed.needs, assignee: true } } } }
      : m,
  ) as ItemView["moves"];
}

test("drag start sends no item read", async ({ fake, page, posts }) => {
  const { e } = setupMoves(fake);
  await ready(page, fake);
  await lift(page, e);
  await expect(col(page, "code-review")).toHaveClass(/px-col--accept/);
  await expect(col(page, "specifying")).toHaveClass(/px-col--accept/);
  await expect(page.locator("html")).not.toHaveClass(/px-drag--wait/);
  await over(page, "code-review");
  await page.mouse.up();
  await expect(inCol(page, "code-review", e.id)).toBeVisible();
  await expect.poll(() => posts.length).toBe(1);
  expect(posts[0].body).toMatchObject({ kind: "move", to: "code-review" });
  expect(itemReads(fake, e.id)).toBe(0);
});

test("board drag refusal names the predecessor with skips", async ({ fake, page }) => {
  fake.setBoard(skipsBoard);
  const e = skipsBoard.entries.find((x) => x.skips?.includes("code-review")) as BoardEntry;
  await ready(page, fake);
  await lift(page, e);
  await over(page, "qa");
  await expect(col(page, "qa")).toHaveClass(/px-col--reject/);
  await expect(col(page, "qa").locator(".px-col__drop")).toHaveText("Only after In Progress");
  await page.mouse.up();
  await expect(inCol(page, e.status, e.id)).toBeVisible();
  expect(itemReads(fake, e.id)).toBe(0);
});

test("planned to in progress shows needs an assignee", async ({ fake, page }) => {
  const { e } = setupMoves(fake, "planned", plannedNeedsAssignee());
  await ready(page, fake);
  await lift(page, e);
  await expect(col(page, "specifying")).toHaveClass(/px-col--accept/);
  await over(page, "in-progress");
  await expect(col(page, "in-progress")).toHaveClass(/px-col--reject/);
  await expect(col(page, "in-progress").locator(".px-col__drop")).toHaveText(NEEDS_ASSIGNEE);
  await page.mouse.up();
  await expect(inCol(page, "planned", e.id)).toBeVisible();

  await inCol(page, "planned", e.id).press("m");
  const menu = page.getByRole("menu", { name: "Move to" });
  const row = menu.getByRole("menuitemradio", { name: /^In Progress/ });
  await expect(row).toHaveText(`In Progress${NEEDS_ASSIGNEE}`);
  await expect(row).toHaveAttribute("data-state", "rejected");
  await expect(row).toHaveAttribute("aria-disabled", "true");
  await expect(menu.locator('[data-state="allowed"]').first()).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  await page.waitForTimeout(300);
  expect(commands(fake, e.id)).toBe(0);
  expect(itemReads(fake, e.id)).toBe(0);
});

test.describe("mobile sheet", () => {
  test.use({ mobileSheet: true });
  test("planned to in progress shows needs an assignee in the Move to sheet", async ({
    fake,
    page,
  }) => {
    const { e } = setupMoves(fake, "planned", plannedNeedsAssignee());
    await ready(page, fake);
    const b = await box(page.locator(`.px-col .px-card[data-id="${e.id}"]`));
    await page.mouse.move(b.x + 20, b.y + 20);
    await page.mouse.down();
    const sheet = page.getByRole("dialog", { name: "Move to…" });
    await expect(sheet).toBeVisible();
    await page.mouse.up();
    const row = sheet.getByRole("menuitemradio", { name: /^In Progress/ });
    await expect(row).toHaveText(`In Progress${NEEDS_ASSIGNEE}`);
    await expect(row).toHaveAttribute("data-state", "rejected");
    await expect(row).toHaveAttribute("aria-disabled", "true");
    await page.waitForTimeout(300);
    expect(commands(fake, e.id)).toBe(0);
    expect(itemReads(fake, e.id)).toBe(0);
  });
});

test("entries without moves read the item once per gesture", async ({ fake, page }) => {
  const { e } = setup(fake);
  await ready(page, fake);
  await lift(page, e);
  await expect.poll(() => itemReads(fake, e.id)).toBe(1);
  await page.keyboard.press("Escape");
  await page.mouse.up();
  await expect(page.locator(".px-card--ghost")).toHaveCount(0);
  await drop(page, e, "code-review");
  await expect(inCol(page, "code-review", e.id)).toBeVisible();
  await expect.poll(() => commands(fake, e.id)).toBe(1);
  expect(itemReads(fake, e.id)).toBe(2);
});

test("Override dialog reads the item when it opens", async ({ fake, page, posts }) => {
  const { e } = setupMoves(fake, "in-progress", movesFor("in-progress", "override"));
  await ready(page, fake);
  await lift(page, e);
  await over(page, "code-review");
  expect(itemReads(fake, e.id)).toBe(0);
  await page.mouse.up();
  const dialog = page.getByRole("dialog", { name: "Override the round cap" });
  await expect(dialog).toContainText("Round cap reached");
  await expect.poll(() => itemReads(fake, e.id)).toBe(1);
  await dialog.getByLabel("Reason").fill("Reviewer is wrong");
  await dialog.getByRole("button", { name: "Override" }).click();
  await expect(inCol(page, "code-review", e.id)).toBeVisible();
  expect(posts.map((p) => (p.body as { kind: string }).kind)).toEqual(["override", "move"]);
  expect(itemReads(fake, e.id)).toBe(1);
});

test("Failed precondition dialog reads the item when it opens", async ({
  fake,
  page,
  expected,
}) => {
  expected.push(REFUSED);
  const { e } = setupMoves(fake);
  fake.onCommand(() => ({
    status: 409,
    body: ruleError({
      preconditions: {
        row: "T4",
        checked: ["title-valid", "description-set"],
        failed: ["description-set"],
        primary: "description-missing",
      },
    }),
  }));
  await ready(page, fake);
  await drop(page, e, "code-review");
  const dialog = page.getByRole("dialog", { name: "Can't move to Code Review" });
  await expect(dialog.locator(".px-mv-check")).toHaveText([
    "Pass: A valid title",
    "Fail: A description",
  ]);
  await expect.poll(() => itemReads(fake, e.id)).toBe(1);
  await expect(inCol(page, "in-progress", e.id)).toBeVisible();
});

test("Override dialog closes when its item read fails and sends nothing", async ({
  fake,
  page,
}) => {
  const { e } = setupMoves(fake, "in-progress", movesFor("in-progress", "override"));
  fake.onItem((id) => (id === e.id ? "destroy" : { status: 200, body: itemOf(e) }));
  await ready(page, fake);
  await drop(page, e, "code-review");
  await expect(
    toast(page, `Couldn't check where ${e.id} can move. Nothing changed.`),
  ).toBeVisible();
  await expect(page.getByRole("dialog", { name: "Override the round cap" })).toHaveCount(0);
  expect(itemReads(fake, e.id)).toBeGreaterThanOrEqual(1);
  await page.waitForTimeout(300);
  expect(commands(fake, e.id)).toBe(0);
  await expect(inCol(page, "in-progress", e.id)).toBeVisible();
});
