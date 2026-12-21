import type { Locator, Page } from "@playwright/test";
import type { BoardEntry } from "../src/api";
import { boardOf, item, SEARCH_MAX, system, withProjects } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

// Like ./test, but console errors listed in `expected` (any count, at least one) are allowed.
const test = shared.extend<{ expected: string[] }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  expected: async ({}, use) => use([]),
  page: async ({ context, expected }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    for (const x of expected) expect(errors, `expected console error: ${x}`).toContain(x);
    expect(
      errors.filter((x) => !expected.includes(x)),
      "console errors, page errors or CSP violations",
    ).toEqual([]);
  },
});

type Dim = "Project" | "Repo" | "Flag" | "Columns";
const b = boardOf(24);
const TOTAL = b.entries.length;
const isMobile = (page: Page) => (page.viewportSize()?.width ?? 0) < 640;
const count = (pred: (e: BoardEntry) => boolean) => b.entries.filter(pred).length;

const ROWS = ["alpha", "beta", "gamma"].map((name) => ({ key: `k-${name}`, name }));

async function ready(page: Page, fake: Fake, s = withProjects(system, ROWS)) {
  fake.setSystem(s);
  fake.setBoard(b);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

const filtersSheet = (page: Page) => page.getByRole("dialog", { name: "Filters" });

async function openSheet(page: Page) {
  if (!(await filtersSheet(page).isVisible()))
    await page.getByRole("button", { name: /^Filters/ }).click();
  await expect(filtersSheet(page)).toBeVisible();
  return filtersSheet(page);
}

async function closeSheet(page: Page) {
  await filtersSheet(page)
    .getByRole("button", { name: /^Show \d+ items$/ })
    .click();
  await expect(filtersSheet(page)).toHaveCount(0);
}

/** Desktop: the chip's popover. Mobile: the select sheet swapped in from Filters. */
async function openDim(page: Page, d: Dim): Promise<Locator> {
  if (isMobile(page)) {
    const sheet = await openSheet(page);
    await sheet.getByRole("button", { name: d, exact: true }).click();
  } else {
    await page.locator(".px-fb-bar .px-fb-chip__main").filter({ hasText: d }).click();
  }
  const menu = page.getByRole("dialog", { name: d });
  await expect(menu).toBeVisible();
  return menu;
}

const row = (menu: Locator, label: string) =>
  menu.locator("label.px-check", { hasText: new RegExp(`^${label}$`) });

async function pick(page: Page, d: Dim, labels: string[]) {
  const menu = await openDim(page, d);
  for (const l of labels) await row(menu, l).click();
  await menu.getByRole("button", { name: "Done" }).click();
  if (isMobile(page)) await closeSheet(page);
  else await expect(menu).toHaveCount(0);
}

async function pickType(page: Page, label: "Spec" | "Task") {
  if (!isMobile(page)) return pick(page, "Type" as Dim, [label]);
  const sheet = await openSheet(page);
  await sheet.getByRole("button", { name: label, exact: true }).click();
  await closeSheet(page);
}

async function mine(page: Page) {
  if (!isMobile(page)) return page.getByRole("button", { name: "Mine", exact: true }).click();
  const sheet = await openSheet(page);
  await sheet.getByRole("switch", { name: "Mine" }).click();
  await closeSheet(page);
}

async function expectShown(page: Page, n: number) {
  if (!isMobile(page)) {
    await expect(page.locator(".px-fb-count")).toHaveText(
      n === TOTAL ? `${TOTAL} items` : `${n} of ${TOTAL} items`,
    );
    return;
  }
  const sheet = await openSheet(page);
  await expect(sheet.getByRole("button", { name: `Show ${n} items` })).toBeVisible();
  await closeSheet(page);
}

const inAlpha = (e: BoardEntry) => e.project === "alpha";
const isMine = (e: BoardEntry) =>
  e.assignee === "human" || e.flags.some((f) => f.kind === "waiting-human");

test("each dimension filters on its own", async ({ fake, page }) => {
  await ready(page, fake);
  const cases: [string, () => Promise<unknown>, number][] = [
    ["project", () => pick(page, "Project", ["alpha"]), count(inAlpha)],
    ["repo", () => pick(page, "Repo", ["repo-b1"]), count((e) => e.repo === "repo-b1")],
    ["type", () => pickType(page, "Spec"), count((e) => e.type === "spec")],
    [
      "flag",
      () => pick(page, "Flag", ["Blocked"]),
      count((e) => e.flags.some((f) => f.kind === "blocked")),
    ],
    ["mine", () => mine(page), count(isMine)],
    [
      "text",
      () => page.getByRole("textbox", { name: "Search items" }).fill("item 1"),
      count((e) => e.title.includes("item 1")),
    ],
  ];
  for (const [name, apply, n] of cases) {
    await test.step(name, async () => {
      expect(n).toBeGreaterThan(0);
      expect(n).toBeLessThan(TOTAL);
      await apply();
      await expectShown(page, n);
      // The board stores its query in an effect: clear only once it has.
      await expect
        .poll(() => page.evaluate(() => localStorage.getItem("pernix.board.query")))
        .toBe(new URL(page.url()).search.slice(1));
      await page.evaluate(() => localStorage.clear());
      await page.goto("/board");
      await expectShown(page, TOTAL);
    });
  }
});

test("combinations narrow together", async ({ fake, page }) => {
  await ready(page, fake);
  await pick(page, "Project", ["alpha", "beta"]);
  await pickType(page, "Task");
  await mine(page);
  const n = count((e) => ["alpha", "beta"].includes(e.project) && e.type === "task" && isMine(e));
  expect(n).toBeGreaterThan(0);
  await expectShown(page, n);
  const chip = isMobile(page) ? page.locator(".px-fb-applied") : page.locator(".px-fb-bar");
  await expect(chip.locator(".px-fb-chip__main").filter({ hasText: "Project" })).toHaveText(
    /alpha \+1/,
  );
});

test("Project narrows Repo and drops repos of unchosen projects", async ({ fake, page }) => {
  await ready(page, fake);
  await pick(page, "Project", ["alpha"]);
  const menu = await openDim(page, "Repo");
  await expect(menu.locator(".px-fb-note")).toHaveText(
    isMobile(page) ? "Repos of alpha." : "Repos of the chosen projects.",
  );
  await expect(menu.locator("label.px-check")).toHaveText(["repo-a1", "repo-a2"]);
  await row(menu, "repo-a1").click();
  await menu.getByRole("button", { name: "Done" }).click();
  if (isMobile(page)) await closeSheet(page);
  await expectShown(
    page,
    count((e) => e.repo === "repo-a1"),
  );

  await pick(page, "Project", ["alpha", "beta"]);
  await expectShown(
    page,
    count((e) => e.project === "beta"),
  );
  const repo = await openDim(page, "Repo");
  await expect(repo.getByRole("checkbox", { checked: true })).toHaveCount(0);
  await expect(repo.locator("label.px-check")).toHaveText(["repo-b1", "repo-b2"]);
});

test("No match shows the empty state and Clear filters restores the board", async ({
  fake,
  page,
}) => {
  await ready(page, fake);
  await page.getByRole("textbox", { name: "Search items" }).fill("zzz");
  const empty = page.locator(".px-empty");
  await expect(empty.getByRole("heading", { name: "No items match" })).toBeVisible();
  await expect(empty).toContainText(`1 filter hides all ${TOTAL} items.`);
  await empty.getByRole("button", { name: "Clear filters" }).click();
  await expect(page.getByRole("textbox", { name: "Search items" })).toHaveValue("");
  await expect(page.locator(".px-card").first()).toBeVisible();
  await expectShown(page, TOTAL);
});

test("filters live in the URL across reload; bare /board restores the last query (R3.1-R3.3)", async ({
  fake,
  page,
}) => {
  await ready(page, fake);
  await pick(page, "Project", ["alpha"]);
  await pickType(page, "Spec");
  await page.getByRole("textbox", { name: "Search items" }).fill("item");
  const query = "project=k-alpha&type=spec&q=item";
  await expect(page).toHaveURL(new RegExp(`/board\\?${query}$`));
  const n = count((e) => inAlpha(e) && e.type === "spec");
  for (const go of [() => page.reload(), () => page.goto("/board")]) {
    await go();
    await expect(page.locator(".px-conn--connected")).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`/board\\?${query}$`));
    await expect(page.getByRole("textbox", { name: "Search items" })).toHaveValue("item");
    await expectShown(page, n);
  }
  expect(await page.evaluate(() => localStorage.getItem("pernix.board.query"))).toBe(query);
  expect(await page.evaluate(() => localStorage.getItem("pernix.board.filters"))).toBeNull();
  await page
    .getByRole("navigation", { name: "Main" })
    .getByRole("link", { name: "Board", exact: true })
    .click();
  await expect(page).toHaveURL(new RegExp(`/board\\?${query}$`));
  await expectShown(page, n);
  await page.goto("/board?mine=1");
  await expect(page.getByRole("textbox", { name: "Search items" })).toHaveValue("");
  await expectShown(page, count(isMine));
});

test("clearing the last filter sticks even within one frame of setting it (R3.3)", async ({
  fake,
  page,
}) => {
  test.skip(isMobile(page), "the Mine chip is desktop only");
  await ready(page, fake);
  // Two clicks a render apart but before the next paint: no deferred store may undo the clear.
  await page.evaluate(async () => {
    const chip = () =>
      [...document.querySelectorAll<HTMLButtonElement>(".px-fb-chip--toggle")].find(
        (b) => b.textContent?.trim() === "Mine",
      );
    chip()?.click();
    await new Promise((r) => setTimeout(r, 0));
    chip()?.click();
  });
  await expect(page).toHaveURL(/\/board$/);
  await expectShown(page, TOTAL);
  expect(await page.evaluate(() => localStorage.getItem("pernix.board.query"))).toBe("");
});

test("Columns shows the ticked columns alone, apart from the filters, across reload", async ({
  fake,
  page,
}) => {
  test.skip(isMobile(page), "the Columns chip is desktop only");
  await ready(page, fake);
  const cols = page.locator(".px-col");
  const text = page.locator(".px-fb-count");
  const inCols = (e: BoardEntry) => e.status === "draft" || e.status === "qa";
  await expect(cols).toHaveCount(9);
  const menu = await openDim(page, "Columns");
  await row(menu, "Draft").click();
  await expect(cols).toHaveCount(1);
  await row(menu, "QA").click();
  await menu.getByRole("button", { name: "Done" }).click();
  const chosen = async () => {
    await expect(cols).toHaveCount(2);
    await expect(page).toHaveURL(/\/board\?column=draft&column=qa$/);
    await expect(text).toHaveText(
      `${count(inCols)} of ${TOTAL} items · ${count((e) => !inCols(e))} in hidden columns`,
    );
  };
  await chosen();
  await mine(page);
  await expect(page).toHaveURL(/\/board\?mine=1&column=draft&column=qa$/);
  await page.getByRole("button", { name: "Clear filters" }).click();
  await chosen();
  await page.reload();
  await chosen();
  await page.getByRole("button", { name: "Clear Columns" }).click();
  await expect(cols).toHaveCount(9);
  await expect(page).toHaveURL(/\/board$/);
  await expectShown(page, TOTAL);
});

test("Board in the nav while on the filtered board adds no history entry (D6)", async ({
  fake,
  page,
}) => {
  await ready(page, fake);
  await page.goto("/board?mine=1");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  const nav = page.getByRole("navigation", { name: "Main" });
  await nav.getByRole("link", { name: "System", exact: true }).click();
  await expect(page).toHaveURL(/\/system$/);
  await nav.getByRole("link", { name: "Board", exact: true }).click();
  await expect(page).toHaveURL(/\/board\?mine=1$/);
  await nav.getByRole("link", { name: "Board", exact: true }).click();
  await expect(page).toHaveURL(/\/board\?mine=1$/);
  await page.goBack();
  await expect(page).toHaveURL(/\/system$/);
});

const LEGACY = JSON.stringify({
  v: 1,
  projects: ["alpha"],
  repos: [],
  mine: false,
  types: [],
  flags: [],
  text: "",
});

test("legacy filters apply only to a bare /board with nothing stored, then are removed (R3.6, D6)", async ({
  fake,
  page,
}) => {
  await ready(page, fake);
  // Seed off the board: ready()'s bare /board migrates whenever its /api/system lands, maybe after a seed.
  await page.goto("/system");
  const seed = (query: string | null) =>
    page.evaluate(
      ([legacy, q]) => {
        localStorage.setItem("pernix.board.filters", legacy);
        if (q === null) localStorage.removeItem("pernix.board.query");
        else localStorage.setItem("pernix.board.query", q);
      },
      [LEGACY, query] as const,
    );
  const legacy = () => page.evaluate(() => localStorage.getItem("pernix.board.filters"));
  await seed(null);
  await page.goto("/board?mine=1");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await expectShown(page, count(isMine));
  await expect(page).toHaveURL(/\/board\?mine=1$/);
  expect(await legacy()).toBe(LEGACY);
  await seed("");
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await expectShown(page, TOTAL);
  await expect(page).toHaveURL(/\/board$/);
  expect(await legacy()).toBe(LEGACY);
  await seed(null);
  await page.goto("/board");
  await expect(page).toHaveURL(/\/board\?project=k-alpha$/);
  await expect.poll(legacy).toBeNull();
});

test("a legacy migration that lands after leaving /board writes nothing onto the new page and keeps the filters as the last board query (R3.6)", async ({
  fake,
  page,
}) => {
  await ready(page, fake);
  await page.goto("/system");
  await page.evaluate((legacy) => {
    localStorage.setItem("pernix.board.filters", legacy);
    localStorage.removeItem("pernix.board.query");
  }, LEGACY);
  let release = () => {};
  const held = new Promise<void>((r) => {
    release = r;
  });
  let chunk = "";
  const requested = new Promise<void>((r) =>
    page.route(/\/assets\/legacy-[^/]+\.js$/, async (route) => {
      chunk = route.request().url();
      r();
      await held;
      await route.continue();
    }),
  );
  await page.goto("/board");
  await requested;
  await page
    .getByRole("link", { name: /^Needs you/ })
    .first()
    .click();
  await expect(page).toHaveURL(/\/needs-you$/);
  release();
  // The board's import() shares this module; one task after it resolves, its then has run.
  await page.evaluate(async (u) => {
    await import(u);
    await new Promise((r) => setTimeout(r));
  }, chunk);
  await expect(page).toHaveURL(/\/needs-you$/);
  await expect
    .poll(() => page.evaluate(() => localStorage.getItem("pernix.board.query")))
    .toBe("project=k-alpha");
  await page
    .getByRole("navigation", { name: "Main" })
    .getByRole("link", { name: "Board", exact: true })
    .click();
  await expect(page).toHaveURL(/\/board\?project=k-alpha$/);
});

test("/ focuses search on desktop", async ({ fake, page }) => {
  test.skip(isMobile(page), "keyboard shortcut is desktop only");
  await ready(page, fake);
  // The loaded bar's "/" listener is a Preact effect: it runs after rAF then setTimeout.
  await expectShown(page, TOTAL);
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => setTimeout(r))));
  const search = page.getByRole("textbox", { name: "Search items" });
  await expect(search).not.toBeFocused();
  await page.keyboard.press("/");
  await expect(search).toBeFocused();
  await expect(search).toHaveValue("");
  await page.keyboard.type("/1");
  await expect(search).toHaveValue("/1");
});

test("mobile filter sheet: badge, Reset filters keeps search, Show n items", async ({
  fake,
  page,
}) => {
  test.skip(!isMobile(page), "mobile sheet only");
  await ready(page, fake);
  await page.getByRole("textbox", { name: "Search items" }).fill("item");
  await pick(page, "Project", ["alpha"]);
  await mine(page);
  const opener = page.getByRole("button", { name: /^Filters/ });
  await expect(opener.locator(".px-badge")).toHaveText("2");
  const sheet = await openSheet(page);
  await expect(sheet.getByRole("switch", { name: "Mine" })).toHaveAttribute("aria-checked", "true");
  await sheet.getByRole("button", { name: "Reset filters" }).click();
  await expect(sheet.getByRole("switch", { name: "Mine" })).toHaveAttribute(
    "aria-checked",
    "false",
  );
  await expect(sheet.getByRole("button", { name: `Show ${TOTAL} items` })).toBeVisible();
  await closeSheet(page);
  await expect(page.getByRole("textbox", { name: "Search items" })).toHaveValue("item");
  await expect(page.locator(".px-fb-applied")).toHaveCount(0);
});

test("mobile select sheet swaps in place of Filters and Done swaps back", async ({
  fake,
  page,
}) => {
  test.skip(!isMobile(page), "mobile sheet only");
  await ready(page, fake);
  await openSheet(page);
  const menu = await openDim(page, "Project");
  await expect(page.getByRole("dialog")).toHaveCount(1);
  await expect(filtersSheet(page)).toHaveCount(0);
  await expect(menu.getByRole("button", { name: "Clear" })).toBeVisible();
  await menu.getByRole("button", { name: "Done" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(1);
  await expect(filtersSheet(page)).toBeVisible();
});

test("an applied chip clears its dimension", async ({ fake, page }) => {
  await ready(page, fake);
  await pick(page, "Project", ["alpha"]);
  await pick(page, "Flag", ["Blocked", "Paused"]);
  await page.getByRole("button", { name: "Clear Project" }).click();
  await expectShown(
    page,
    count((e) => e.flags.some((f) => ["blocked", "paused"].includes(f.kind))),
  );
  await page.getByRole("button", { name: "Clear Flag" }).click();
  await expectShown(page, TOTAL);
  await expect(page.getByRole("button", { name: /^Clear (Project|Flag)$/ })).toHaveCount(0);
});

const search = (page: Page) => page.getByRole("textbox", { name: "Search items" });
const card = (page: Page, id: string) => page.locator(`.px-card[data-id="${id}"]`);
// Both Draft, the column mobile shows first.
const [zebra, yak] = [b.entries[0], b.entries[9]];

/** Gives `zebra` and `yak` descriptions their ids and titles do not contain. */
function describeItems(fake: Fake) {
  fake.setItem({ ...item(zebra.id), description: "Striped zebra crossing" });
  fake.setItem({ ...item(yak.id), description: "Shaggy yak herd" });
}

/** Holds search answers for `text` until the returned release runs; resolves once one was asked. */
async function holdSearch(page: Page, text: string) {
  let asked = () => {};
  const seen = new Promise<void>((ok) => (asked = ok));
  let release = () => {};
  const gate = new Promise<void>((ok) => (release = ok));
  await page.route(/\/api\/board\/search\?/, async (route) => {
    if (new URL(route.request().url()).searchParams.get("text") === text) {
      asked();
      await gate;
    }
    await route.continue();
  });
  return { seen, release };
}

const answered = (page: Page, text: string) =>
  page.waitForResponse(
    (r) =>
      new URL(r.url()).pathname === "/api/board/search" &&
      new URL(r.url()).searchParams.get("text") === text,
  );

test("project menu lists Orca projects with items; URL holds the key, chip the name", async ({
  fake,
  page,
}) => {
  const rows = [
    { key: "k-beta", name: "beta" },
    { key: "k-alpha", name: "alpha" },
    { key: "k-delta", name: "delta" },
  ];
  await ready(page, fake, withProjects(system, rows));
  const by = (n: string) => count((e) => e.project === n);
  const menu = await openDim(page, "Project");
  await expect(menu.locator("label.px-check")).toHaveText(
    ["alpha", "beta"].sort((x, y) => by(y) - by(x) || x.localeCompare(y)),
  );
  await menu.getByRole("button", { name: "Done" }).click();
  if (isMobile(page)) await closeSheet(page);
  await pick(page, "Project", ["alpha"]);
  await expectShown(page, count(inAlpha));
  const chip = isMobile(page) ? page.locator(".px-fb-applied") : page.locator(".px-fb-bar");
  await expect(chip.locator(".px-fb-chip__main").filter({ hasText: "Project" })).toHaveText(
    /alpha/,
  );
  await expect(page).toHaveURL(/\/board\?project=k-alpha$/);
  expect(await page.evaluate(() => localStorage.getItem("pernix.board.query"))).toBe(
    "project=k-alpha",
  );
});
test("text filter matches description through search", async ({ fake, page }) => {
  describeItems(fake);
  await ready(page, fake);
  const asked = answered(page, "zebra");
  await search(page).fill("zebra");
  await asked;
  await expectShown(page, 1);
  await expect(card(page, zebra.id)).toHaveCount(1);
  expect(fake.requests.filter((r) => r.startsWith("GET /api/board/search?")).length).toBe(1);
});

test("a held answer for older text is dropped when newer text answers", async ({ fake, page }) => {
  describeItems(fake);
  await ready(page, fake);
  const held = await holdSearch(page, "zebra");
  await search(page).fill("zebra");
  await held.seen;
  await search(page).fill("yak");
  await expectShown(page, 1);
  await expect(card(page, yak.id)).toHaveCount(1);
  const late = answered(page, "zebra");
  held.release();
  await late;
  await page.waitForTimeout(100);
  await expectShown(page, 1);
  await expect(card(page, yak.id)).toHaveCount(1);
  await expect(card(page, zebra.id)).toHaveCount(0);
});

test("a held answer is dropped after the text is cleared", async ({ fake, page }) => {
  describeItems(fake);
  await ready(page, fake);
  const held = await holdSearch(page, "zebra");
  await search(page).fill("zebra");
  await held.seen;
  await search(page).fill("");
  await expectShown(page, TOTAL);
  const late = answered(page, "zebra");
  held.release();
  await late;
  await page.waitForTimeout(100);
  await expectShown(page, TOTAL);
});

for (const [name, reply] of [
  ["503", { status: 503, body: { kind: "unavailable", detail: null, message: "down" } }],
  ["network", "destroy"],
] as const) {
  test(`search failure (${name}) filters by id and title locally, no banner or toast`, async ({
    fake,
    page,
    expected,
  }) => {
    if (name === "503")
      expected.push(
        "Failed to load resource: the server responded with a status of 503 (Service Unavailable)",
      );
    describeItems(fake);
    fake.onSearch(() => reply);
    await ready(page, fake);
    const asked = page.waitForRequest((r) => r.url().includes("/api/board/search?"));
    await search(page).fill("zebra");
    await asked;
    await page.waitForTimeout(300);
    await expectShown(page, 0);
    await search(page).fill("item 1");
    await expectShown(
      page,
      count((e) => e.title.includes("item 1")),
    );
    await expect(page.locator(".px-banner, [role=alert]")).toHaveCount(0);
    await expect(page.locator(".px-toast")).toHaveCount(0);
  });
}

test("search input holds at most 200 characters; the fake counts code points", async ({
  fake,
  page,
}) => {
  await ready(page, fake);
  await search(page).fill("x".repeat(SEARCH_MAX + 50));
  await expect(search(page)).toHaveValue("x".repeat(SEARCH_MAX));
  const q = (n: number) => `/api/board/search?text=${encodeURIComponent("\u{1F600}".repeat(n))}`;
  expect((await page.request.get(q(SEARCH_MAX))).status()).toBe(200);
  expect((await page.request.get(q(SEARCH_MAX + 1))).status()).toBe(422);
});
