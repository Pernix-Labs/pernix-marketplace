import type { Page, Request } from "@playwright/test";
import type { ItemView } from "../src/api";
import { settled } from "./clock";
import {
  applied,
  boardOf,
  CHECKS,
  event,
  item,
  lwwLoss,
  MACHINES,
  movesFor,
  PR_URL,
  RUN_URL,
  renderPayload,
  restoreRefusal,
  TAMPERED,
  tamperedItem,
  WAIT_SETS,
  withEvents,
  withProjects,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend<{ allowed: string[] }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  allowed: async ({}, use) => use([]),
  page: async ({ context, allowed }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    for (const x of allowed) {
      const i = errors.indexOf(x);
      expect(i, `expected console error: ${x}`).toBeGreaterThanOrEqual(0);
      errors.splice(i, 1);
    }
    expect(errors, "console errors, page errors or CSP violations").toEqual([]);
  },
});

const T0 = 1_795_000_000_000;
const ITEM_CHUNK = /\/assets\/ItemPage-[^/]+\.js$/;
const isChunk = (r: Request) => ITEM_CHUNK.test(new URL(r.url()).pathname);
const reads = (fake: Fake, r: string) => fake.requests.filter((x) => x === r).length;
const h1 = (page: Page) => page.locator("main h1");
const skeleton = (page: Page) => page.locator('.px-item[aria-busy="true"]');
/** The waits notice: title, one row per wait in `rows` (oldest first), then the last line. */
async function checkWaits(page: Page, title: string, rows: string[]) {
  const n = page.getByRole("status").filter({ hasText: title });
  await expect(n).toBeVisible();
  const waits = n.locator(".px-wait");
  await expect(waits).toHaveCount(rows.length);
  for (const [i, text] of rows.entries())
    await expect(waits.nth(i).locator(".px-wait__what strong")).toHaveText(text);
  await expect(n.locator(".px-wait__end")).toHaveText(
    "Answer in its terminal. Pernix never answers for you.",
  );
  await expect(page.getByText("Open assignments")).toHaveCount(0);
}

async function ready(page: Page, fake: Fake, path: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect.poll(() => fake.streams()).toBe(1);
}

const view = (p: Partial<ItemView>): ItemView => ({
  ...item("it_0000000001"),
  title: "State item",
  ...p,
});
const hist = (op: ItemView["history"][number]["op"], at = T0) => ({
  id: { item: "it_0000000001", key: `k-${at}`, group: 0 },
  at,
  actor: "human" as const,
  channel: "ui" as const,
  op,
});
const pr = (p: Partial<NonNullable<ItemView["pr"]>> = {}): ItemView["pr"] => ({
  number: 42,
  head: "abcdef0123456789",
  ci: "pending",
  ciAt: T0,
  conflict: false,
  verdict: "pending",
  verdictAt: null,
  permission: null,
  merged: null,
  cleanupDone: false,
  ...p,
});

const refusedPlanned = (failed: string[]) =>
  movesFor("draft", "preconditions").map((m) =>
    m.to === "planned" && typeof m.verdict === "object" && "rejected" in m.verdict
      ? {
          ...m,
          verdict: {
            rejected: {
              error: {
                preconditions: {
                  row: "T3",
                  checked: ["title-valid", "description-set", "agent-set", "model-set"],
                  failed,
                  primary: {
                    "description-set": "description-missing",
                    "agent-set": "agent-missing",
                    "model-set": "model-missing",
                  }[failed[0]],
                },
              },
              needs: m.verdict.rejected.needs,
            },
          },
        }
      : m,
  ) as unknown as ItemView["moves"];

const STATES: { name: string; v: ItemView; check(page: Page): Promise<void> }[] = [
  {
    name: "Draft",
    v: view({
      status: "draft",
      agent: "claude",
      model: "claude-opus-5-5",
      moves: movesFor("draft"),
    }),
    async check(page) {
      const narrow = (page.viewportSize()?.width ?? 0) < 640;
      await expect(page.getByRole("button", { name: "Move to Planned" })).toBeVisible();
      await expect(page.getByRole("button", { name: narrow ? "More" : "Move to…" })).toBeVisible();
      await expect(page.getByRole("link", { name: "Choose agent" })).toHaveCount(0);
    },
  },
  {
    name: "Draft without agent",
    v: view({
      status: "draft",
      moves: refusedPlanned(["agent-set"]),
      flags: [{ kind: "waiting-human", reason: "proposal", raisedAt: T0 }],
    }),
    async check(page) {
      await expect(page.getByRole("link", { name: "Choose agent" })).toHaveAttribute(
        "href",
        "/items/it_0000000001/edit#agent",
      );
      await expect(page.getByRole("button", { name: "Move to Planned" })).toHaveCount(0);
      await expect(page.locator(".px-ihead")).toContainText("Waiting on you");
      await expect(
        page.getByRole("button", { name: "Reason: Missing before Planned: agent." }),
      ).toBeVisible();
    },
  },
  {
    name: "Draft without description",
    v: view({
      status: "draft",
      agent: "claude",
      model: "claude-opus-5-5",
      moves: refusedPlanned(["description-set"]),
    }),
    async check(page) {
      await expect(page.getByRole("link", { name: "Edit" })).toBeVisible();
      await expect(page.getByRole("link", { name: "Choose agent" })).toHaveCount(0);
      await expect(page.getByRole("button", { name: "Move to Planned" })).toHaveCount(0);
      await expect(
        page.getByRole("button", { name: "Reason: Missing before Planned: description." }),
      ).toBeVisible();
    },
  },
  {
    name: "Spec blocked on you",
    v: view({
      type: "spec",
      status: "in-progress",
      moves: movesFor("in-progress"),
      flags: [{ kind: "waiting-human", reason: "agent-blocked", raisedAt: T0 }],
    }),
    async check(page) {
      await expect(
        page.getByRole("button", { name: "Reason: The agent waits for your answer." }),
      ).toBeVisible();
      await expect(page.getByRole("link", { name: "Open assignments" })).toHaveCount(0);
      await expect(page.getByRole("button", { name: "Override" })).toHaveCount(0);
    },
  },
  {
    name: "Planned blocked",
    v: view({
      status: "planned",
      moves: movesFor("planned"),
      deps: [{ target: "it_0000000002", until: "start", addedAt: T0 }],
      flags: [
        {
          kind: "blocked",
          reason: { dependency: { target: "it_0000000002", until: "start", abandoned: false } },
          raisedAt: T0,
        },
      ],
    }),
    async check(page) {
      await expect(page.getByRole("heading", { name: "Dependencies" })).toBeVisible();
      await expect(page.locator(".px-dep")).toContainText("it_0000000002");
      await expect(page.locator(".px-dep")).toContainText("until start");
      await expect(page.getByRole("img", { name: "Still holds" })).toBeVisible();
    },
  },
  {
    name: "In Progress",
    v: view({ head: "0123456789abcdef", history: [hist({ push: "0123456789abcdef" })] }),
    async check(page) {
      await expect(page.getByRole("heading", { name: "Implementation" })).toBeVisible();
      await expect(page.locator(".px-panel").filter({ hasText: "Last push" })).toContainText(
        "0123456",
      );
    },
  },
  {
    name: "PR CI waiting",
    v: view({ status: "pr", pr: pr() }),
    async check(page) {
      await expect(page.getByRole("heading", { name: "Pull request #42" })).toBeVisible();
      await expect(
        page
          .locator(".px-panel")
          .filter({ hasText: "Pull request #42" })
          .locator(".px-panel__meta"),
      ).toContainText("CI waiting");
      await expect(page.locator(".px-result")).toHaveText("Waiting");
    },
  },
  {
    name: "CI failed",
    v: view({ status: "pr", pr: pr({ ci: { red: "own" } }) }),
    async check(page) {
      await expect(page.getByRole("status").filter({ hasText: "CI failed" })).toContainText(
        "The change broke the build.",
      );
      await expect(page.locator(".px-result")).toHaveText("FAIL");
    },
  },
  {
    name: "merged",
    v: view({ status: "pr", pr: pr({ ci: "green", merged: "fedcba9876543210" }) }),
    async check(page) {
      await expect(page.getByRole("status").filter({ hasText: "Merged" })).toContainText(
        "PR #42 merged. Cleanup is running.",
      );
      await expect(page.locator(".px-check-row__name")).toHaveText([
        "No checks",
        "Merged",
        "Cleanup",
      ]);
    },
  },
  {
    name: "Done sealed",
    v: view({ status: "done" }),
    async check(page) {
      await expect(page.getByText(/^Done · sealed /)).toBeVisible();
      await expect(
        page.getByText("This item is read-only. Start a follow-up item to continue."),
      ).toBeVisible();
      await expect(page.getByRole("link", { name: "New follow-up" })).toHaveAttribute(
        "href",
        "/items/new?from=it_0000000001",
      );
      await expect(page.getByRole("link", { name: "Edit", exact: true })).toHaveCount(0);
      await expect(page.getByRole("button", { name: /^Move to/ })).toHaveCount(0);
    },
  },
  {
    name: "Replaced",
    v: view({
      status: "abandoned",
      outcome: { superseded: "it_0000000002" },
      history: [
        hist({
          status: { from: "in-progress", to: "abandoned", reason: "Not needed", quote: null },
        }),
      ],
    }),
    async check(page) {
      await expect(page.getByText(/^Replaced by it_0000000002 · /)).toBeVisible();
      await expect(
        page.getByText("Closed by you. “Not needed” This item is read-only."),
      ).toBeVisible();
      await expect(page.getByRole("link", { name: "Open it_0000000002" })).toBeVisible();
      await expect(page.getByRole("button", { name: /^Move to/ })).toHaveCount(0);
    },
  },
  {
    name: "One agent waits",
    v: view({ status: "in-progress", ...WAIT_SETS.one }),
    async check(page) {
      await checkWaits(page, "An agent waits for you", ["Architect waits for your permission"]);
    },
  },
  {
    name: "Two agents wait",
    v: view({ status: "in-progress", ...WAIT_SETS.two }),
    async check(page) {
      await checkWaits(page, "2 agents wait for you", [
        "Architect waits for your permission",
        "PostgreSQL DBA waits for you to trust the folder",
      ]);
    },
  },
  {
    name: "Coordinator waits",
    v: view({ status: "in-progress", ...WAIT_SETS.other }),
    async check(page) {
      await checkWaits(page, "An agent waits for you", ["Coordinator waits for your answer"]);
    },
  },
  {
    name: "Tampered",
    v: view({ status: "done", seal: "mismatch" }),
    async check(page) {
      await expect(
        page.getByRole("alert").filter({ hasText: "Tampered after sealing" }),
      ).toContainText("This item's files no longer match its seal.");
    },
  },
  {
    name: "Edited on two machines",
    v: view({
      history: [
        hist({ status: { from: "planned", to: "in-progress", reason: null, quote: null } }, T0 - 1),
        hist({ lww: { wonAt: T0, lostAt: T0 - 1, itemMd: "item.md", state: "state" } }),
      ],
    }),
    async check(page) {
      const n = page.getByRole("status").filter({ hasText: "Edited on two machines" });
      await expect(n).toContainText("The newer change won. The other value is in History.");
      await expect(n.getByRole("link", { name: "View history" })).toHaveAttribute(
        "href",
        "/items/it_0000000001/history",
      );
    },
  },
];

for (const s of STATES)
  test(`state: ${s.name}`, async ({ fake, page }) => {
    fake.setItem(s.v);
    await ready(page, fake, "/items/it_0000000001");
    await expect(h1(page)).toHaveText("State item");
    await s.check(page);
  });

const DARK_STATE = STATES.find((s) => s.name === "In Progress") as (typeof STATES)[number];

test("state: dark", async ({ fake, page }) => {
  const canvas = () =>
    page.evaluate(() =>
      getComputedStyle(document.documentElement).getPropertyValue("--canvas").trim(),
    );
  fake.setItem(DARK_STATE.v);
  await page.emulateMedia({ colorScheme: "light" });
  await ready(page, fake, "/items/it_0000000001");
  await expect(h1(page)).toHaveText("State item");
  const light = await canvas();
  await page.emulateMedia({ colorScheme: "dark" });
  expect(await canvas()).not.toBe(light);
  await DARK_STATE.check(page);
});

test("Edit opens /items/<id>/edit", async ({ fake, page }) => {
  fake.setItem(view({ status: "planned", moves: movesFor("planned") }));
  await ready(page, fake, "/items/it_0000000001");
  await page.getByRole("link", { name: "Edit", exact: true }).click();
  await expect(page).toHaveURL(`${fake.url}/items/it_0000000001/edit`);
  await expect(h1(page)).toHaveText("Edit it_0000000001");
});

test("description HTML is inserted as returned", async ({ fake, page }) => {
  const html =
    '<h2>Plan</h2><p>Use <code>a &lt; b</code> and <a href="/board">the board</a>.</p><ul><li>one</li></ul>';
  fake.setItem(view({ description: "ignored", descriptionHtml: html }));
  await ready(page, fake, "/items/it_0000000001");
  await expect(page.locator(".px-md")).toBeVisible();
  expect(await page.locator(".px-md").innerHTML()).toBe(html);
});

test("History shows newest first; mobile puts it at the end of Overview", async ({
  fake,
  page,
  isMobile,
}) => {
  fake.setItem(view({ history: withEvents(4) }));
  const order = ["Title: Title 4", "Title: Title 3", "Title: Title 2", "Title: Title 1"];
  if (isMobile) {
    await ready(page, fake, "/items/it_0000000001");
    const last = page.locator(".px-item__main > .px-panel").last();
    await expect(last.getByRole("heading")).toHaveText("History");
    await expect(last.locator(".px-hist__op")).toHaveText(order);
    await expect(page.getByRole("link", { name: "History", exact: true })).toHaveAttribute(
      "href",
      "/items/it_0000000001/history",
    );
  } else {
    await ready(page, fake, "/items/it_0000000001/history");
    await expect(page.locator(".px-hist__op")).toHaveText(order);
    await expect(page.locator(".px-tabs a, [role=tablist] a").first()).toHaveText("Overview");
  }
});

test("not found", async ({ fake, page, allowed }) => {
  allowed.push("Failed to load resource: the server responded with a status of 404 (Not Found)");
  await page.route(/\/api\/items\/it_00000000ff$/, (r) =>
    r.fulfill({
      status: 404,
      contentType: "application/json",
      body: JSON.stringify({
        kind: "not-found",
        detail: { "not-found": { id: "it_00000000ff" } },
        message: "Not found: it_00000000ff",
      }),
    }),
  );
  await ready(page, fake, "/items/it_00000000ff");
  await expect(page.getByRole("heading", { name: "Item not found" }).last()).toBeVisible();
  await expect(page.getByText("There is no item it_00000000ff on this board.")).toBeVisible();
  await expect(page.getByRole("link", { name: "Go to board" })).toHaveAttribute("href", "/board");
});

test("load error, then Retry renders the item", async ({ fake, page }) => {
  fake.setItem(view({}));
  const read = /\/api\/items\/it_0000000001$/;
  await page.route(read, (r) => r.abort());
  await ready(page, fake, "/items/it_0000000001");
  await expect(page.getByText("Can't load this item", { exact: true }).last()).toBeVisible();
  await page.unroute(read);
  await page.getByRole("button", { name: "Retry" }).click();
  await expect(h1(page)).toHaveText("State item");
});

test("Loading while the item read is held", async ({ fake, page }) => {
  fake.setItem(view({}));
  const release = fake.hold("/api/items/it_0000000001");
  const chunk = page.waitForResponse((r) => isChunk(r.request()));
  await ready(page, fake, "/items/it_0000000001");
  await chunk;
  await expect(skeleton(page)).toBeVisible();
  release();
  await expect(h1(page)).toHaveText("State item");
  await expect(skeleton(page)).toHaveCount(0);
});

test("header move applies Applied.itemView at once; opening Move to sends no item read", async ({
  fake,
  page,
  isMobile,
}) => {
  const v = view({ moves: movesFor("in-progress") });
  fake.setItem(v);
  fake.onCommand((id) => ({
    status: 200,
    body: { ...applied(id), itemView: { ...v, status: "code-review", title: "Applied title" } },
  }));
  await ready(page, fake, "/items/it_0000000001");
  await expect(h1(page)).toHaveText("State item");
  const get = "GET /api/items/it_0000000001";
  const n = reads(fake, get);
  await page.getByRole("button", { name: isMobile ? "More" : "Move to…" }).click();
  const list = page.getByRole("menu", { name: "Move to" });
  await list.getByRole("menuitemradio", { name: /^Code Review/ }).click();
  await expect(h1(page)).toHaveText("Applied title");
  await expect(page.locator(".px-ihead__meta")).toContainText("Code Review");
  expect(reads(fake, "POST /api/items/it_0000000001/commands")).toBe(1);
  expect(reads(fake, get)).toBe(n);
});

test("lazy route: direct load shows the Skeleton while the chunk is held", async ({
  fake,
  page,
}) => {
  fake.setItem(view({}));
  let open = () => {};
  const gate = new Promise<void>((ok) => (open = ok));
  await page.route(ITEM_CHUNK, async (r) => {
    await gate;
    await r.continue();
  });
  await ready(page, fake, "/items/it_0000000001");
  await expect(skeleton(page)).toBeVisible();
  await expect(h1(page)).toHaveText("it_0000000001");
  open();
  await expect(h1(page)).toHaveText("State item");
  await expect(skeleton(page)).toHaveCount(0);
});

test("lazy route: chunk error shows Can't load this item, Retry renders the page", async ({
  fake,
  page,
  allowed,
}) => {
  // One failed load: Vite's preload helper fetches the chunk by <link rel=modulepreload> and import().
  allowed.push(
    "Failed to load resource: net::ERR_FAILED",
    "Failed to load resource: net::ERR_FAILED",
  );
  fake.setItem(view({}));
  await page.route(ITEM_CHUNK, (r) => r.abort());
  await ready(page, fake, "/items/it_0000000001");
  await expect(page.getByText("Can't load this item", { exact: true }).last()).toBeVisible();
  await page.unroute(ITEM_CHUNK);
  await page.getByRole("button", { name: "Retry" }).click();
  await expect(h1(page)).toHaveText("State item");
});

/** The board without its idle prefetch, so only a card can start the chunk fetch. */
async function idleBoard(page: Page, fake: Fake) {
  const chunks: string[] = [];
  page.on("request", (r) => {
    if (isChunk(r)) chunks.push(r.url());
  });
  fake.setBoard(boardOf(24));
  await page.addInitScript(() => {
    window.requestIdleCallback = () => 0;
  });
  await ready(page, fake, "/board");
  await expect(page.locator(".px-card").first()).toBeVisible();
  expect(chunks).toEqual([]);
  return chunks;
}

test("prefetch: card pointerenter starts the chunk fetch, once", async ({ fake, page }) => {
  const chunks = await idleBoard(page, fake);
  await page.locator(".px-card").nth(0).hover();
  await expect.poll(() => chunks.length).toBe(1);
  await page.locator(".px-card").nth(1).hover();
  await page.locator(".px-card").nth(0).hover();
  await settled(page, fake); // a chunk fetch started by the hovers would be seen before it
  expect(chunks).toHaveLength(1);
});

test("prefetch: card focus starts the chunk fetch", async ({ fake, page }) => {
  const chunks = await idleBoard(page, fake);
  const onCard = () => page.evaluate(() => !!document.activeElement?.closest(".px-card__link"));
  for (let i = 0; i < 60 && !(await onCard()); i++) await page.keyboard.press("Tab");
  expect(await onCard()).toBe(true);
  await expect.poll(() => chunks.length).toBe(1);
});

test("switching Overview and History keeps the page: no skeleton, no item read", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "tabs are desktop only");
  fake.setItem(view({ history: [hist({ title: { from: "a", to: "State item" } })] }));
  await ready(page, fake, "/items/it_0000000001");
  await expect(h1(page)).toHaveText("State item");
  const get = "GET /api/items/it_0000000001";
  const n = reads(fake, get);
  await page.evaluate(() => {
    (window as unknown as { skel: number }).skel = 0;
    new MutationObserver(() => {
      if (document.querySelector('.px-item[aria-busy="true"]'))
        (window as unknown as { skel: number }).skel++;
    }).observe(document.body, { subtree: true, childList: true });
  });
  const tabs = page.getByRole("navigation", { name: "Item" });
  await tabs.getByRole("link", { name: "History" }).click();
  await expect(page).toHaveURL(/\/history$/);
  await tabs.getByRole("link", { name: "Overview" }).click();
  await expect(page).toHaveURL(/it_0000000001$/);
  await expect(h1(page)).toHaveText("State item");
  expect(await page.evaluate(() => (window as unknown as { skel: number }).skel)).toBe(0);
  expect(reads(fake, get)).toBe(n);
});

test("card -> item: focus lands on the loaded item h1, not body", async ({ fake, page }) => {
  const b = boardOf(24);
  fake.setBoard(b);
  await ready(page, fake, "/board");
  const card = page.locator(".px-card[data-id]").first();
  const id = await card.getAttribute("data-id");
  const release = fake.hold("/api/items/");
  await card.click();
  const head = page.getByRole("dialog").locator("h1");
  await expect(skeleton(page)).toBeVisible();
  await expect(head).toBeFocused();
  release();
  await expect(head).toHaveText(`Fixture ${id}`); // the fake's default item
  await expect(head).toBeFocused();
});

test("Move to Planned that needs input opens its dialog directly", async ({ fake, page }) => {
  const moves = movesFor("draft").map((m) =>
    m.to === "planned"
      ? {
          to: m.to,
          verdict: {
            allowed: {
              needs: {
                reason: true,
                quote: false,
                override: false,
                confirmDrop: false,
                supersededBy: false,
                prRef: false,
              },
            },
          },
        }
      : m,
  ) as ItemView["moves"];
  fake.setItem(view({ status: "draft", agent: "claude", moves }));
  await ready(page, fake, "/items/it_0000000001");
  await page.getByRole("button", { name: "Move to Planned" }).click();
  await expect(page.getByRole("dialog", { name: "Move it_0000000001 to Planned?" })).toBeVisible();
  await expect(page.getByRole("menu", { name: "Move to" })).toHaveCount(0);
});

const B = "it_0000000002";
const withDep = (p: Partial<ItemView> = {}) =>
  view({
    deps: [{ target: B, until: "start", addedAt: T0 }],
    moves: movesFor("in-progress"),
    ...p,
  });
const depLink = (page: Page) => page.locator(".px-dep").getByRole("link", { name: B });

test("item -> item: a move on A answering after leaving for B leaves B alone", async ({
  fake,
  page,
  isMobile,
}) => {
  fake.setItem(withDep());
  await ready(page, fake, "/items/it_0000000001");
  await expect(h1(page)).toHaveText("State item");
  const release = fake.hold("/api/items/it_0000000001/commands");
  await page.getByRole("button", { name: isMobile ? "More" : "Move to…" }).click();
  await page
    .getByRole("menu", { name: "Move to" })
    .getByRole("menuitemradio", { name: /^Code Review/ })
    .click();
  await expect.poll(() => reads(fake, "POST /api/items/it_0000000001/commands")).toBe(1);
  await depLink(page).click();
  await expect(h1(page)).toHaveText(`Fixture ${B}`);
  const answered = page.waitForResponse((r) => r.url().endsWith("/it_0000000001/commands"));
  release();
  await answered;
  await settled(page, fake);
  await expect(h1(page)).toHaveText(`Fixture ${B}`);
  await expect(page).toHaveURL(new RegExp(`/items/${B}$`));
});

test("item -> item: focus lands on the next item's h1, not body", async ({ fake, page }) => {
  fake.setItem(withDep());
  await ready(page, fake, "/items/it_0000000001");
  await expect(h1(page)).toHaveText("State item");
  const release = fake.hold(`/api/items/${B}`);
  await depLink(page).click();
  await expect(skeleton(page)).toBeVisible();
  await expect(h1(page)).toBeFocused();
  release();
  await expect(h1(page)).toHaveText(`Fixture ${B}`);
  await expect(h1(page)).toBeFocused();
});

test("the header project link navigates in place, no page reload", async ({ fake, page }) => {
  fake.setSystem(withProjects());
  fake.setItem(view({ project: "pernix-e2e-sandbox" }));
  await ready(page, fake, "/items/it_0000000001");
  await expect(h1(page)).toHaveText("State item");
  await page.evaluate(() => {
    (window as unknown as { kept: boolean }).kept = true;
  });
  await page.locator(".px-ihead").getByRole("link", { name: "pernix-e2e-sandbox" }).click();
  await expect(page).toHaveURL(/\/projects\/orca-1$/);
  expect(await page.evaluate(() => (window as unknown as { kept?: boolean }).kept)).toBe(true);
});

test("Move to Planned decides its dialog from the settled view, not the rendered one", async ({
  fake,
  page,
}) => {
  const planned = (reason: boolean) =>
    movesFor("draft").map((m) =>
      m.to === "planned"
        ? {
            to: m.to,
            verdict: {
              allowed: {
                needs: {
                  reason,
                  quote: false,
                  override: false,
                  confirmDrop: false,
                  supersededBy: false,
                  prRef: false,
                },
              },
            },
          }
        : m,
    ) as ItemView["moves"];
  fake.setItem(view({ status: "draft", agent: "claude", moves: planned(false) }));
  await ready(page, fake, "/items/it_0000000001");
  await expect(h1(page)).toHaveText("State item");
  const get = "GET /api/items/it_0000000001";
  const n = reads(fake, get);
  fake.setItem(view({ status: "draft", agent: "claude", moves: planned(true) }));
  const release = fake.hold(get.slice(4));
  fake.emit({ ...event("it_0000000001"), id: { item: "it_0000000001", key: "other", group: 0 } });
  await expect.poll(() => reads(fake, get)).toBe(n + 1);
  await page.getByRole("button", { name: "Move to Planned" }).click();
  release();
  await expect(page.getByRole("dialog", { name: "Move it_0000000001 to Planned?" })).toBeVisible();
  expect(reads(fake, "POST /api/items/it_0000000001/commands")).toBe(0);
});

test("going offline closes the header Move to and sends nothing", async ({
  fake,
  page,
  isMobile,
}) => {
  fake.setItem(view({ moves: movesFor("in-progress") }));
  await ready(page, fake, "/items/it_0000000001");
  await page.getByRole("button", { name: isMobile ? "More" : "Move to…" }).click();
  const menu = page.getByRole("menu", { name: "Move to" });
  await expect(menu).toBeVisible();
  fake.down(true);
  await expect(menu).toHaveCount(0);
  expect(reads(fake, "POST /api/items/it_0000000001/commands")).toBe(0);
});

test("PR panel checks, Open PR, Open run", async ({ fake, page }) => {
  const red = { ci: { red: "own" }, runUrl: RUN_URL } as const;
  fake.setItem(view({ status: "pr", prUrl: PR_URL, pr: pr({ ...red, checks: CHECKS }) }));
  await ready(page, fake, "/items/it_0000000001");
  const rows = page.locator(".px-check-row");
  await expect(rows.locator(".px-check-row__name")).toHaveText(["build", "test", "lint"]);
  await expect(rows.locator(".px-result")).toHaveText(["PASS", "FAIL", "Running"]);
  for (const [i, c] of CHECKS.entries()) {
    const a = rows.nth(i).getByRole("link", { name: c.name });
    if (c.url === undefined) await expect(a).toHaveCount(0);
    else {
      await expect(a).toHaveAttribute("href", c.url);
      await expect(a).toHaveAttribute("target", "_blank");
    }
  }
  const open = page.getByRole("link", { name: "Open PR" });
  await expect(open).toBeVisible();
  await expect(open).toHaveAttribute("href", PR_URL);
  await expect(open).toHaveAttribute("rel", "noopener noreferrer");
  const failed = page.getByRole("status").filter({ hasText: "CI failed on test" });
  await expect(failed).toContainText("The change broke the build.");
  await expect(failed.getByRole("link", { name: "Open run" })).toHaveAttribute("href", RUN_URL);

  // R3.3 (Q3): no checks recorded -> today's single CI row, no Open run, even with runUrl served.
  fake.setItem(view({ status: "pr", pr: pr(red) }));
  await page.reload();
  await expect(rows.locator(".px-check-row__name")).toHaveText(["CI"]);
  await expect(rows.locator(".px-result")).toHaveText(["FAIL"]);
  const plain = page.getByRole("status").filter({ hasText: "CI failed" });
  await expect(plain).toContainText("The change broke the build.");
  await expect(plain).not.toContainText("CI failed on");
  await expect(page.getByRole("link", { name: "Open run" })).toHaveCount(0);
  await expect(page.getByRole("link", { name: "Open PR" })).toHaveCount(0);
});

const TID = "it_7a3e000001";
// Counted on arrival, before any hold.
const restores = (fake: Fake) => reads(fake, `POST /api/items/${TID}/seal/restore`);
const RESTORE = "Restore sealed version";

test("tampered show changes and restore", async ({ fake, page, allowed }) => {
  allowed.push(
    "Failed to load resource: the server responded with a status of 403 (Forbidden)",
    "Failed to load resource: the server responded with a status of 409 (Conflict)",
    "Failed to load resource: the server responded with a status of 409 (Conflict)",
    "Failed to load resource: the server responded with a status of 409 (Conflict)",
  );
  fake.setItem(tamperedItem());
  const chunk: string[] = [];
  page.on("request", (r) => {
    const f = new URL(r.url()).pathname.split("/").pop() ?? "";
    if (f.startsWith("changes-") && f.endsWith(".js")) chunk.push(f);
  });
  await ready(page, fake, `/items/${TID}`);
  const notice = page.getByRole("alert").filter({ hasText: "Tampered after sealing" });
  const files = TAMPERED.map((t) => t.path).join(", ");
  await expect(notice).toContainText(`4 files differ from the seal: ${files}.`);

  const seal = `GET /api/items/${TID}/seal`;
  const show = notice.getByRole("button", { name: "Show changes" });
  expect(chunk).toEqual([]);
  await show.hover();
  await expect.poll(() => chunk.length).toBeGreaterThan(0);
  await settled(page, fake);
  expect(reads(fake, seal)).toBe(0);
  await show.click();
  const changes = page.getByRole("dialog", { name: "Changes since sealing" });
  await expect(changes.getByRole("heading", { level: 3 })).toHaveText(TAMPERED.map((t) => t.path));
  expect(reads(fake, seal)).toBe(1);
  const path = (p: string) =>
    changes
      .locator(".px-changes__path")
      .filter({ has: page.getByRole("button", { name: `Copy path ${p}`, exact: true }) });
  await expect(path("item.md")).toContainText("Changed");
  await expect(path("item.md")).toContainText("-title: Sealed\n+title: Changed");
  await expect(path("notes/extra.md")).toContainText("Added");
  await expect(path("shot.png").locator(".px-changes__meta")).toHaveText([
    "Changed",
    "Sealed 2048 B · 4444444",
    "Current 4096 B · 5555555",
  ]);
  await expect(path(renderPayload)).toContainText("Removed");
  await expect(path(renderPayload)).toContainText("Diff shortened");
  await expect(path("item.md")).not.toContainText("Diff shortened");
  // R4.3: markup in a path and a diff stays literal text.
  await expect(path(renderPayload).locator("pre, code").first()).toContainText(`-${renderPayload}`);
  await expect(changes.locator("script, img")).toHaveCount(0);
  expect(await page.evaluate(() => (window as unknown as { __px?: number }).__px)).toBeUndefined();
  await changes.getByRole("button", { name: "Close" }).click();
  await expect(changes).toHaveCount(0);

  await page.getByRole("button", { name: RESTORE }).click();
  const dialog = page.getByRole("dialog", { name: "Restore sealed version?" });
  await expect(dialog).toContainText(`${TID} “Tampered fixture”`);
  await expect(dialog).toContainText(`4 file(s) with the sealed version: ${files}.`);
  expect(restores(fake)).toBe(0);
  const confirm = dialog.getByRole("button", { name: RESTORE });
  const tampered = async () => {
    await expect(notice).toBeVisible();
    await expect(
      page.locator(".px-ihead__actions").getByRole("button", { name: RESTORE }),
    ).toBeVisible();
  };

  // Refusals keep the dialog open and the page tampered; each Confirm is exactly one POST.
  const refusals: [Parameters<typeof restoreRefusal>[0], string][] = [
    ["human-only", "Only the human may restore a sealed item."],
    [
      { unclean: ["item.md"] },
      "1 local edit(s) in this item: item.md. Commit or discard the local edit, or delete it if git ignores it, then restore.",
    ],
    [
      "not-tampered",
      "this item is not tampered (never sealed, or it matches its seal); nothing to restore",
    ],
  ];
  for (const [i, [r, text]] of refusals.entries()) {
    fake.onRestore((id) => restoreRefusal(r, id));
    await confirm.click();
    await expect(dialog.getByRole("alert")).toHaveText(text);
    expect(restores(fake)).toBe(i + 1);
    await tampered();
  }

  // A destroyed request, then a held retry answering not-tampered: success, page unchanged until the answer.
  fake.onRestore(() => "destroy");
  await confirm.click();
  await expect(dialog.getByRole("alert")).toHaveText("Couldn't restore. Try again.");
  // Chromium resends a POST whose socket closed with no reply, so the drop counts one or more.
  const dropped = restores(fake);
  expect(dropped).toBeGreaterThan(3);
  await tampered();
  const { tampered: _, ...clean } = tamperedItem();
  fake.setItem({ ...clean, seal: "match", flags: [] });
  fake.onRestore((id) => restoreRefusal("not-tampered", id));
  const release = fake.hold(`/api/items/${TID}/seal/restore`);
  await dialog.getByRole("button", { name: RESTORE }).click();
  await expect(dialog.getByRole("button", { name: "Restoring…" })).toBeDisabled();
  await expect.poll(() => restores(fake)).toBe(dropped + 1);
  await settled(page, fake);
  await tampered();
  release();
  await expect(dialog).toHaveCount(0);
  await expect(notice).toHaveCount(0);
  await expect(page.getByRole("button", { name: RESTORE })).toHaveCount(0);
  await expect(page.locator('.px-item > .px-sr-only[aria-live="polite"]')).toHaveText(
    "Sealed version restored.",
  );
  expect(restores(fake)).toBe(dropped + 1);
  // One opening: every attempt carries the same Idempotency-Key.
  const keys = fake
    .mutations()
    .filter((m) => m.path.endsWith("/seal/restore"))
    .map((m) => m.key);
  expect(new Set(keys).size).toBe(1);
});

test("tampered: offline disables Restore", async ({ fake, page }) => {
  fake.setItem(tamperedItem());
  await ready(page, fake, `/items/${TID}`);
  const restore = page.getByRole("button", { name: RESTORE });
  await expect(restore).toBeEnabled();
  fake.down(true);
  await expect(restore).toBeDisabled();
  expect(restores(fake)).toBe(0);
});

test("two-machine notice names field and machine", async ({ fake, page, isMobile }) => {
  const at = (t: number) =>
    page.evaluate(
      (x) =>
        new Date(x).toLocaleTimeString("en-GB", {
          hour: "2-digit",
          minute: "2-digit",
          hour12: false,
        }),
      t,
    );
  const { won, lost } = MACHINES;
  const cases: [ReturnType<typeof lwwLoss>, (hm: string) => string, string][] = [
    [
      lwwLoss(),
      (hm) => `Kept the title from ${won} at ${hm}. The other value, from ${lost}, is in history.`,
      `Title kept from ${won}`,
    ],
    [
      lwwLoss(true, { lostOn: undefined }),
      (hm) => `Kept the title from ${won} at ${hm}. The other value is in history.`,
      `Title kept from ${won}`,
    ],
    [
      lwwLoss(true, { wonOn: undefined, lostOn: undefined }),
      (hm) => `Kept the newer title at ${hm}. The other value is in history.`,
      "Edited on two machines",
    ],
    [
      lwwLoss(false),
      () => "The newer change won. The other value is in History.",
      "Edited on two machines",
    ],
  ];
  let first = true;
  for (const [loss, body, row] of cases) {
    fake.setItem(
      view({
        history: [
          hist(
            { status: { from: "planned", to: "in-progress", reason: null, quote: null } },
            T0 - 1,
          ),
          hist({ lww: loss }),
        ],
      }),
    );
    if (first) await ready(page, fake, "/items/it_0000000001");
    else await page.goto("/items/it_0000000001");
    first = false;
    const n = page.getByRole("status").filter({ hasText: "Edited on two machines" });
    await expect(n).toContainText(body(await at(loss.wonAt)));
    if (!isMobile) await page.goto("/items/it_0000000001/history");
    await expect(page.locator(".px-hist__op").first()).toHaveText(row);
  }
});
