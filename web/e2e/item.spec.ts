import type { Page, Request } from "@playwright/test";
import type { ItemView } from "../src/api";
import { applied, boardOf, event, item, movesFor, withEvents } from "./fake/fixtures";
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

const STATES: { name: string; v: ItemView; check(page: Page): Promise<void> }[] = [
  {
    name: "Draft",
    v: view({ status: "draft", moves: movesFor("draft") }),
    async check(page) {
      await expect(page.getByRole("button", { name: "Move to Planned" })).toBeVisible();
      await expect(page.getByRole("button", { name: "Move to…" })).toHaveCount(0);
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
    name: "PR CI running",
    v: view({ status: "pr", pr: pr() }),
    async check(page) {
      await expect(page.getByRole("heading", { name: "Pull request #42" })).toBeVisible();
      await expect(
        page
          .locator(".px-panel")
          .filter({ hasText: "Pull request #42" })
          .locator(".px-panel__meta"),
      ).toContainText("CI running");
      await expect(page.locator(".px-result")).toHaveText("Running");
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
      await expect(page.locator(".px-check-row__name")).toHaveText(["CI", "Merged", "Cleanup"]);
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
    name: "Abandoned",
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
      await expect(page.getByText(/^Abandoned by you · /)).toBeVisible();
      await expect(page.getByText("“Not needed” This item is read-only.")).toBeVisible();
      await expect(page.getByRole("link", { name: "Open it_0000000002" })).toBeVisible();
      await expect(page.getByRole("button", { name: /^Move to/ })).toHaveCount(0);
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

test("state: dark", async ({ fake, page }) => {
  const canvas = () =>
    page.evaluate(() =>
      getComputedStyle(document.documentElement).getPropertyValue("--canvas").trim(),
    );
  fake.setItem(STATES[2].v);
  await page.emulateMedia({ colorScheme: "light" });
  await ready(page, fake, "/items/it_0000000001");
  await expect(h1(page)).toHaveText("State item");
  const light = await canvas();
  await page.emulateMedia({ colorScheme: "dark" });
  expect(await canvas()).not.toBe(light);
  await STATES[2].check(page);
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
    await expect(page.getByRole("link", { name: "History" })).toHaveCount(0);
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

async function frozenBoard(page: Page, fake: Fake) {
  const chunks: string[] = [];
  page.on("request", (r) => {
    if (isChunk(r)) chunks.push(r.url());
  });
  fake.setBoard(boardOf(24));
  await page.clock.install();
  const release = fake.hold("/api/board");
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect.poll(() => fake.requests).toContain("GET /api/board");
  await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 100);
  release();
  await expect(page.locator(".px-card").first()).toBeVisible();
  expect(await page.evaluate(() => performance.getEntriesByName("pernix:board-paint").length)).toBe(
    0,
  );
  expect(chunks).toEqual([]);
  return chunks;
}

test("prefetch: card pointerenter starts the chunk fetch, once", async ({ fake, page }) => {
  const chunks = await frozenBoard(page, fake);
  await page.locator(".px-card").nth(0).hover();
  await expect.poll(() => chunks.length).toBe(1);
  await page.locator(".px-card").nth(1).hover();
  await page.locator(".px-card").nth(0).hover();
  await page.waitForTimeout(300);
  expect(chunks).toHaveLength(1);
});

test("prefetch: card focus starts the chunk fetch", async ({ fake, page }) => {
  const chunks = await frozenBoard(page, fake);
  const onCard = () => page.evaluate(() => !!document.activeElement?.closest(".px-card"));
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
  await expect(skeleton(page)).toBeVisible();
  await expect(h1(page)).toBeFocused();
  release();
  await expect(h1(page)).toHaveText(`Fixture ${id}`); // the fake's default item
  await expect(h1(page)).toBeFocused();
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
  fake.setItem(view({ status: "draft", moves }));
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
  await page.waitForTimeout(100);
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

test("breadcrumb links navigate in place, no page reload", async ({ fake, page, isMobile }) => {
  test.skip(isMobile, "the breadcrumb is desktop only");
  fake.setItem(view({}));
  await ready(page, fake, "/items/it_0000000001");
  await expect(h1(page)).toHaveText("State item");
  await page.evaluate(() => {
    (window as unknown as { kept: boolean }).kept = true;
  });
  await page
    .getByRole("navigation", { name: "Breadcrumb" })
    .getByRole("link", { name: "Board" })
    .click();
  await expect(page).toHaveURL(/\/board$/);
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
  fake.setItem(view({ status: "draft", moves: planned(false) }));
  await ready(page, fake, "/items/it_0000000001");
  await expect(h1(page)).toHaveText("State item");
  const get = "GET /api/items/it_0000000001";
  const n = reads(fake, get);
  fake.setItem(view({ status: "draft", moves: planned(true) }));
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
