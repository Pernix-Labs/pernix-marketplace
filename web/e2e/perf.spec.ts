import { appendFileSync } from "node:fs";
import type { Page } from "@playwright/test";
import type { Board, Status } from "../src/api";
import {
  AT,
  applied,
  blocksDoc,
  boardOf,
  entryWithMoves,
  event,
  itemFor,
  itemOf,
  post,
  SPEC,
  spec,
  thread,
  withEvents,
} from "./fake/fixtures";
import { mixDoc } from "./fake/mix";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

// Local targets in design "Budgets"; asserts are the CI ceilings (6x).
test.skip(({ isMobile }) => isMobile, "budgets are measured on desktop only");
test.describe.configure({ timeout: 120_000 });

const STATUSES: Status[] = [
  "draft",
  "planned",
  "specifying",
  "in-progress",
  "code-review",
  "qa",
  "pr",
  "done",
  "abandoned",
];
const RUNS = 5;
const ITEM_CHUNK = /\/assets\/ItemPage-[^/]*\.js$/;

async function ready(page: Page, fake: Fake, board: Board) {
  fake.setBoard(board);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await waitMark(page, "pernix:board-paint");
}

const waitMark = (page: Page, name: string) =>
  expect
    .poll(() => page.evaluate((n) => performance.getEntriesByName(n).length, name))
    .toBeGreaterThan(0);

/** Time ceiling. With `PERNIX_PERF_REPORT` (a rows file, set only by .github/workflows/perf.yml) a miss is recorded, not failed. */
function ceiling(label: string, value: number, max: number, unit = "ms") {
  const file = process.env.PERNIX_PERF_REPORT;
  if (file) appendFileSync(file, `${label}\t${value.toFixed(4)}\t${max.toFixed(4)}\t${unit}\n`);
  else expect(value, label).toBeLessThanOrEqual(max);
}

/** Median of `xs` against `max` ms. */
function budget(label: string, xs: number[], max: number) {
  ceiling(`${label}, median`, report(label, xs), max);
}

function report(label: string, xs: number[], unit = "ms") {
  const median = [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
  console.log(
    `${label} median ${median.toFixed(1)} ${unit} (${xs.map((x) => x.toFixed(1)).join(", ")})`,
  );
  return median;
}

/** Clicks every "Show n more" in one task and resolves after the next paint. */
const expandAll = (page: Page) =>
  page.evaluate(async () => {
    const t0 = performance.now();
    for (const b of document.querySelectorAll<HTMLElement>(".px-col__more")) b.click();
    await new Promise((done) => requestAnimationFrame(() => setTimeout(done, 0)));
    return performance.now() - t0;
  });

type LongTask = {
  duration: number;
  startTime: number;
  attribution: {
    name: string;
    containerType: string;
    containerName: string;
    containerSrc: string;
  }[];
};

const startLongTasks = (page: Page) =>
  page.evaluate(() => {
    const w = window as unknown as {
      __lt: { t0: number; d: LongTask[]; obs: PerformanceObserver };
    };
    const t0 = performance.now();
    const d: LongTask[] = [];
    const obs = new PerformanceObserver((l) => {
      for (const e of l.getEntries())
        if (e.startTime >= t0)
          d.push({
            duration: e.duration,
            startTime: e.startTime,
            attribution: (
              (e as unknown as { attribution?: LongTask["attribution"] }).attribution ?? []
            ).map(({ name, containerType, containerName, containerSrc }) => ({
              name,
              containerType,
              containerName,
              containerSrc,
            })),
          });
    });
    obs.observe({ type: "longtask", buffered: true });
    w.__lt = { t0, d, obs };
  });

const stopLongTasks = (page: Page) =>
  page.evaluate(async () => {
    // Long task entries are delivered after the task ends.
    await new Promise((done) => setTimeout(done, 200));
    const w = window as unknown as { __lt: { d: LongTask[]; obs: PerformanceObserver } };
    w.__lt.obs.disconnect();
    return w.__lt.d;
  });

/** Logs each long task's timing and attribution; reporting only, never asserted. */
function logLongTasks(label: string, tasks: LongTask[]) {
  console.log(`${label}: ${tasks.length} long tasks`);
  for (const t of tasks)
    console.log(
      `${label} long task ${t.duration.toFixed(1)} ms at ${t.startTime.toFixed(1)} ms attribution ${JSON.stringify(t.attribution)}`,
    );
}

test("B2 300 entries, default view: board-data -> board-paint <= 300 ms", async ({
  fake,
  page,
}) => {
  const xs: number[] = [];
  await ready(page, fake, boardOf(300));
  for (let i = 0; i < RUNS; i++) {
    if (i > 0) {
      await page.reload();
      await waitMark(page, "pernix:board-paint");
    }
    xs.push(
      await page.evaluate(
        () =>
          performance.getEntriesByName("pernix:board-paint")[0].startTime -
          performance.getEntriesByName("pernix:board-data")[0].startTime,
      ),
    );
  }
  budget("B2 board-data -> board-paint", xs, 300);
});

test("B3 300 entries, every column expanded: render -> paint <= 900 ms", async ({ fake, page }) => {
  const xs: number[] = [];
  await ready(page, fake, boardOf(300));
  for (let i = 0; i < RUNS; i++) {
    if (i > 0) {
      await page.reload();
      await waitMark(page, "pernix:board-paint");
    }
    xs.push(await expandAll(page));
    await expect(page.locator(".px-col__more")).toHaveCount(0);
  }
  budget("B3 expand all columns -> paint", xs, 900);
});

test("B4 expanded board: scroll sideways and every column, 0 long tasks", async ({
  fake,
  page,
}) => {
  await ready(page, fake, boardOf(300));
  await expandAll(page);
  const xs: number[] = [];
  for (let i = 0; i < RUNS; i++) {
    await startLongTasks(page);
    await page.evaluate(async () => {
      const frame = () => new Promise((done) => requestAnimationFrame(done));
      const sc = document.querySelector<HTMLElement>(".px-board__cols") as HTMLElement;
      sc.scrollTo({ left: 0, behavior: "instant" });
      await frame();
      const max = sc.scrollWidth - sc.clientWidth;
      for (let s = 1; s <= 10; s++) {
        sc.scrollTo({ left: (max * s) / 10, behavior: "instant" });
        await frame();
      }
      for (const col of document.querySelectorAll<HTMLElement>(".px-col[data-status]")) {
        sc.scrollTo({ left: col.offsetLeft - sc.offsetLeft, behavior: "instant" });
        const list = col.querySelector<HTMLElement>(".px-col__cards") as HTMLElement;
        const end = list.scrollHeight - list.clientHeight;
        for (let s = 1; s <= 10; s++) {
          list.scrollTo({ top: (end * s) / 10, behavior: "instant" });
          await frame();
        }
        list.scrollTo({ top: 0, behavior: "instant" });
      }
    });
    xs.push((await stopLongTasks(page)).length);
  }
  report("B4 long tasks while scrolling", xs, "tasks");
  ceiling("B4 long tasks while scrolling, most in a run", Math.max(...xs), 0, "tasks");
});

test("B5 expanded board: drag across all 9 columns in 30 moves, 0 long tasks", async ({
  fake,
  page,
}) => {
  const board = boardOf(300);
  for (const e of board.entries) if (e.status === "draft") fake.setItem(itemOf(e));
  await ready(page, fake, board);
  await expandAll(page);
  const card = page.locator('.px-col[data-status="draft"] .px-card--movable').first();
  const drag = async () => {
    await page.evaluate(() =>
      document.querySelector(".px-board__cols")?.scrollTo({ left: 0, behavior: "instant" }),
    );
    const box = await card.boundingBox();
    if (!box) throw new Error("no draft card");
    const y = box.y + box.height / 2;
    await page.mouse.move(box.x + box.width / 2, y);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2 + 10, y + 10);
    await expect(page.locator(".px-col--accept").first()).toBeVisible(); // moves loaded
    await startLongTasks(page);
    for (let m = 0; m < 30; m++) {
      const s = STATUSES[Math.floor((m * STATUSES.length) / 30)];
      const x = await page.evaluate((st) => {
        const sc = document.querySelector<HTMLElement>(".px-board__cols") as HTMLElement;
        const col = document.querySelector<HTMLElement>(
          `.px-col[data-status="${st}"]`,
        ) as HTMLElement;
        const b = sc.getBoundingClientRect();
        let r = col.getBoundingClientRect();
        if (r.left < b.left + 40 || r.right > b.right - 40) {
          sc.scrollTo({
            left: col.offsetLeft - sc.offsetLeft - (b.width - r.width) / 2,
            behavior: "instant",
          });
          r = col.getBoundingClientRect();
        }
        return r.left + r.width / 2;
      }, s);
      await page.mouse.move(x, y + 10);
    }
    const tasks = await stopLongTasks(page);
    await page.mouse.move(box.x, 5); // above the columns: drop on nothing, no move
    await page.mouse.up();
    await expect(page.locator(".px-col--accept")).toHaveCount(0);
    return tasks;
  };
  // Hosted macOS shows one long task on the cold first drag only; observe it, do not assert it.
  logLongTasks("B5 warm-up drag", await drag());
  const xs: number[] = [];
  for (let i = 0; i < RUNS; i++) {
    const tasks = await drag();
    logLongTasks(`B5 run ${i + 1}`, tasks);
    xs.push(tasks.length);
  }
  report("B5 long tasks while dragging", xs, "tasks");
  ceiling("B5 long tasks while dragging, most in a run", Math.max(...xs), 0, "tasks");
});

test("B6 expanded board: one ev + snapshot changing one entry, board-update <= 50 ms", async ({
  fake,
  page,
}) => {
  const board = boardOf(300);
  await ready(page, fake, board);
  await expandAll(page);
  const xs: number[] = [];
  for (let i = 0; i < RUNS; i++) {
    const changed = board.entries.map((e, k) => (k === 10 ? { ...e, title: `Changed ${i}` } : e));
    fake.setBoard({ ...board, entries: changed });
    await page.evaluate(() => performance.clearMeasures("pernix:board-update"));
    fake.emit(event(board.entries[10].id, "field"));
    await expect(page.getByText(`Changed ${i}`)).toBeVisible();
    await waitMark(page, "pernix:board-update");
    xs.push(
      await page.evaluate(() => performance.getEntriesByName("pernix:board-update")[0].duration),
    );
  }
  budget("B6 board-update", xs, 50);
});

for (const served of [false, true]) {
  test(`B7 50-event item${served ? ", moves served" : ""}: gesture start -> targets shown <= 180 ms`, async ({
    fake,
    page,
  }) => {
    const b = boardOf(300);
    const board = served ? { ...b, entries: b.entries.map((e) => entryWithMoves(e)) } : b;
    await ready(page, fake, board);
    const card = page.locator('.px-col[data-status="draft"] .px-card--movable').first();
    const id = await card.getAttribute("data-id");
    const e = board.entries.find((x) => x.id === id);
    if (!e) throw new Error("no draft card");
    fake.setItem(itemOf(e, { history: withEvents(50, e.id) }));
    const xs: number[] = [];
    for (let i = 0; i < RUNS; i++) {
      await page.evaluate(() => {
        const w = window as unknown as { __b7: { start?: number; end?: number } };
        const t: { start?: number; end?: number } = {};
        w.__b7 = t;
        window.addEventListener("pointerdown", () => (t.start = performance.now()), {
          capture: true,
          once: true,
        });
        const mo = new MutationObserver(() => {
          if (t.start === undefined || !document.querySelector(".px-col--accept")) return;
          t.end = performance.now();
          mo.disconnect();
        });
        mo.observe(document.body, { subtree: true, attributes: true, attributeFilter: ["class"] });
      });
      const box = await card.boundingBox();
      if (!box) throw new Error("no draft card");
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      await page.mouse.down();
      await page.mouse.move(box.x + box.width / 2 + 10, box.y + box.height / 2 + 10);
      const read = () =>
        page.evaluate(() => {
          const t = (window as unknown as { __b7: { start?: number; end?: number } }).__b7;
          return t.end === undefined || t.start === undefined ? null : t.end - t.start;
        });
      await expect.poll(read).not.toBeNull();
      xs.push((await read()) as number);
      await page.mouse.up(); // dropped on its own column: no move
      await expect(page.locator(".px-col--accept")).toHaveCount(0);
    }
    budget(`B7 gesture start -> targets shown${served ? " (moves served)" : ""}`, xs, 180);
    if (served) expect(fake.requests.filter((r) => r === `GET /api/items/${e.id}`)).toEqual([]);
  });
}

test("B9 warm cache: card click -> item paint <= 600 ms, no item chunk, card never blocks", async ({
  fake,
  page,
}) => {
  const assets: string[] = [];
  page.on("request", (r) => {
    if (new URL(r.url()).pathname.startsWith("/assets/")) assets.push(r.url());
  });
  // DS1: the card chunk is held for the whole run, so no item paint can wait on it.
  let release = () => {};
  const held = new Promise<void>((ok) => (release = ok));
  await page.route(/\/assets\/AttachmentsCard-[^/]*\.js$/, async (r) => {
    await held;
    await r.continue();
  });
  const warm = page.waitForResponse((r) => ITEM_CHUNK.test(new URL(r.url()).pathname));
  await ready(page, fake, boardOf(300));
  await warm;
  const xs: number[] = [];
  for (let i = 0; i < RUNS; i++) {
    await page.evaluate(() => {
      performance.clearMarks("pernix:item-click");
      performance.clearMarks("pernix:item-paint");
      window.addEventListener("click", () => performance.mark("pernix:item-click"), {
        capture: true,
        once: true,
      });
    });
    const before = assets.length;
    const card = page.locator(".px-card[data-id]").nth(i);
    await card.click();
    await waitMark(page, "pernix:item-paint");
    xs.push(
      await page.evaluate(
        () =>
          performance.getEntriesByName("pernix:item-paint")[0].startTime -
          performance.getEntriesByName("pernix:item-click")[0].startTime,
      ),
    );
    expect(
      assets.slice(before).filter((u) => ITEM_CHUNK.test(new URL(u).pathname)),
      "no item chunk request between click and paint",
    ).toEqual([]);
    await expect(page.locator('main .px-panel[aria-busy="true"]')).toBeVisible();
    await page.goBack();
    await expect(page.locator(".px-card[data-id]").first()).toBeVisible();
  }
  release();
  budget("B9 item-click -> item-paint", xs, 600);
});

const FORM_CHUNK = /\/assets\/FormPage-[^/]*\.js$/;

/** Runs `click` RUNS times on a warm form chunk; returns pernix:form-click -> pernix:form-paint. */
async function formClicks(page: Page, open: () => Promise<void>, back: () => Promise<void>) {
  const assets: string[] = [];
  page.on("request", (r) => {
    if (new URL(r.url()).pathname.startsWith("/assets/")) assets.push(r.url());
  });
  const xs: number[] = [];
  for (let i = 0; i < RUNS; i++) {
    await page.evaluate(() => {
      performance.clearMarks("pernix:form-click");
      performance.clearMarks("pernix:form-paint");
      window.addEventListener("click", () => performance.mark("pernix:form-click"), {
        capture: true,
        once: true,
      });
    });
    const before = assets.length;
    await open();
    await waitMark(page, "pernix:form-paint");
    xs.push(
      await page.evaluate(
        () =>
          performance.getEntriesByName("pernix:form-paint")[0].startTime -
          performance.getEntriesByName("pernix:form-click")[0].startTime,
      ),
    );
    expect(assets.slice(before), "no chunk request between click and paint").toEqual([]);
    await back();
  }
  return xs;
}

test("B10 warm form chunk: New item click -> form h1 <= 600 ms", async ({ fake, page }) => {
  await ready(page, fake, boardOf(300));
  const newItem = page.getByRole("banner").getByRole("button", { name: "New item" });
  const warm = page.waitForResponse((r) => FORM_CHUNK.test(new URL(r.url()).pathname));
  await newItem.hover();
  await warm;
  const xs = await formClicks(
    page,
    async () => {
      await newItem.click();
      await expect(page.getByRole("heading", { level: 1, name: "New item" })).toBeVisible();
    },
    async () => {
      await page.goBack();
      await expect(newItem).toBeEnabled();
    },
  );
  budget("B10 form-click -> form-paint", xs, 600);
});

test("B11 warm form chunk: Edit click -> filled form incl. item read <= 600 ms", async ({
  fake,
  page,
}) => {
  const board = boardOf(300);
  const e = board.entries.find((x) => x.status === "planned");
  if (!e) throw new Error("no planned entry");
  fake.setItem(itemOf(e));
  await ready(page, fake, board);
  await page.goto(`/items/${e.id}`);
  await expect(page.locator("main h1")).toContainText(e.title);
  const edit = page.getByRole("link", { name: "Edit", exact: true });
  const warm = page.waitForResponse((r) => FORM_CHUNK.test(new URL(r.url()).pathname));
  await edit.hover();
  await warm;
  const reads = () => fake.requests.filter((r) => r === `GET /api/items/${e.id}`).length;
  const before = reads();
  const xs = await formClicks(
    page,
    async () => {
      await edit.click();
      await expect(page.getByLabel("Title", { exact: true })).toHaveValue(e.title);
    },
    async () => {
      await page.goBack();
      await expect(edit).toBeVisible();
    },
  );
  expect(reads() - before, "each edit page reads the item").toBeGreaterThanOrEqual(RUNS);
  budget("B11 form-click -> filled form-paint", xs, 600);
});

const THREADS_CHUNK = /\/assets\/ThreadsTab-[^/]*\.js$/;
const TID = "it_0000000001";
const TH = "th_000000000a";

/** Item with one open thread; replies land via the fake's command reply. */
function threadsItem(fake: Fake) {
  let v = itemFor("in-progress", {
    id: TID,
    title: "Perf threads",
    threads: [thread({ id: TH, posts: [post({ body: "Ready?", bodyHtml: "<p>Ready?</p>" })] })],
  });
  fake.setItem(v);
  let n = 100;
  fake.onCommand((_id, body) => {
    const c = body as { kind: string; thread: string; post: { body: string } };
    if (c.kind !== "reply") return { status: 200, body: applied(v) };
    const np = post({ id: `po_${n++}`, body: c.post.body, bodyHtml: `<p>${c.post.body}</p>` });
    v = {
      ...v,
      threads: v.threads.map((t) => (t.id === c.thread ? { ...t, posts: [...t.posts, np] } : t)),
    };
    fake.setItem(v);
    return { status: 200, body: applied(v, [{ post: { thread: c.thread, post: np.id } }]) };
  });
}

/** Marks `name` in the page on the next click, in the capture phase, right before the app sees it. */
const markOnClick = (page: Page, name: string, clear: string[]) =>
  page.evaluate(
    ([n, c]) => {
      for (const m of [n, ...c]) performance.clearMarks(m);
      window.addEventListener("click", () => performance.mark(n), { capture: true, once: true });
    },
    [name, clear] as const,
  );

const between = (page: Page, from: string, to: string) =>
  page.evaluate(
    ([a, b]) =>
      performance.getEntriesByName(b)[0].startTime - performance.getEntriesByName(a)[0].startTime,
    [from, to] as const,
  );

test("B12 warm Threads chunk: tab click -> list painted <= 600 ms, no chunk request", async ({
  fake,
  page,
}) => {
  const assets: string[] = [];
  page.on("request", (r) => {
    if (new URL(r.url()).pathname.startsWith("/assets/")) assets.push(r.url());
  });
  threadsItem(fake);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${TID}`);
  await expect(page.locator("main h1")).toHaveText("Perf threads");
  const tab = page
    .getByRole("navigation", { name: "Item" })
    .getByRole("link", { name: /^Threads/ });
  const overview = page.getByRole("navigation", { name: "Item" }).getByRole("link", {
    name: "Overview",
  });
  const warm = page.waitForResponse((r) => THREADS_CHUNK.test(new URL(r.url()).pathname));
  await tab.hover();
  await warm;
  const list = page.getByRole("region", { name: "Thread list" });
  const xs: number[] = [];
  for (let i = 0; i < RUNS; i++) {
    await markOnClick(page, "pernix:threads-click", ["pernix:threads-paint"]);
    const before = assets.length;
    await tab.click();
    // The mark also fires when no list renders (empty state); this item has a list.
    await expect(list).toBeVisible();
    await waitMark(page, "pernix:threads-paint");
    xs.push(await between(page, "pernix:threads-click", "pernix:threads-paint"));
    expect(assets.slice(before), "no chunk request between click and paint").toEqual([]);
    await overview.click();
    await expect(list).toHaveCount(0);
  }
  budget("B12 threads-click -> threads-paint", xs, 600);
});

test("B13 Reply click -> Sending post painted <= 300 ms", async ({ fake, page }) => {
  threadsItem(fake);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${TID}/threads?thread=${TH}`);
  const t = page.getByRole("region", { name: "Ready?" });
  const reply = page.getByLabel("Reply", { exact: true });
  await reply.click();
  await expect(page.locator(".px-ed")).toBeVisible();
  const send = page.getByRole("button", { name: "Reply", exact: true });
  const xs: number[] = [];
  for (let i = 0; i < RUNS; i++) {
    await reply.fill(`Reply ${i}`);
    const release = fake.hold(`/api/items/${TID}/commands`);
    await markOnClick(page, "pernix:reply-click", ["pernix:post-sending"]);
    await send.click();
    await expect(t.getByRole("article", { name: "You, now" })).toContainText("Sending");
    await waitMark(page, "pernix:post-sending");
    xs.push(await between(page, "pernix:reply-click", "pernix:post-sending"));
    release();
    await expect(t.getByRole("article", { name: "You, now" })).toHaveCount(0);
    await expect(t.getByRole("article")).toHaveCount(i + 2);
  }
  budget("B13 reply-click -> post-sending", xs, 300);
});

async function tabClicks(page: Page, fake: Fake, tab: string, chunk: RegExp, shown: string) {
  const assets: string[] = [];
  page.on("request", (r) => {
    if (new URL(r.url()).pathname.startsWith("/assets/")) assets.push(r.url());
  });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${SPEC}`);
  await expect(page.locator("main h1")).toHaveText("Spec fixture");
  const nav = page.getByRole("navigation", { name: "Item" });
  const link = nav.getByRole("link", { name: new RegExp(`^${tab}`) });
  // Docs opens in a modal dialog over the item page (#99): its Close button, not the nav, leaves it.
  const overview =
    tab === "Docs"
      ? page.getByRole("dialog").getByRole("button", { name: "Close" })
      : nav.getByRole("link", { name: "Overview" });
  const warm = page.waitForResponse((r) => chunk.test(new URL(r.url()).pathname));
  await link.hover();
  await warm;
  const key = tab.toLowerCase();
  const xs: number[] = [];
  for (let i = 0; i < RUNS; i++) {
    await markOnClick(page, `pernix:${key}-click`, [`pernix:${key}-paint`]);
    const before = assets.length;
    await link.click();
    await expect(page.locator(shown)).toBeVisible();
    await waitMark(page, `pernix:${key}-paint`);
    xs.push(await between(page, `pernix:${key}-click`, `pernix:${key}-paint`));
    expect(assets.slice(before), "no chunk request between click and paint").toEqual([]);
    await overview.click();
    await expect(page.locator(shown)).toHaveCount(0);
  }
  return xs;
}

test("B14 warm Docs chunk: tab click -> doc header painted <= 600 ms", async ({ fake, page }) => {
  const xs = await tabClicks(
    page,
    fake,
    "Docs",
    /\/assets\/DocsTab-[^/]*\.js$/,
    ".px-dochead__head",
  );
  budget("B14 docs-click -> docs-paint", xs, 600);
});

test("B15 warm Reports chunk: tab click -> report list painted <= 600 ms", async ({
  fake,
  page,
}) => {
  const xs = await tabClicks(
    page,
    fake,
    "Reports",
    /\/assets\/ReportsTab-[^/]*\.js$/,
    ".px-reports__list",
  );
  budget("B15 reports-click -> reports-paint", xs, 600);
});

test("B16 200-block doc: selection end -> Selection bar painted <= 300 ms", async ({
  fake,
  page,
}) => {
  fake.setItem({
    ...spec,
    attachments: spec.attachments.map((a) => (a.id === AT.design ? { ...a, lines: 399 } : a)),
  });
  fake.setRendered(SPEC, AT.design, { html: blocksDoc(200), lines: 399 });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${SPEC}/attachments/${AT.design}`);
  const rows = page.locator(".px-annotate__row");
  await expect(rows).toHaveCount(200);
  const bar = page.getByRole("button", { name: /^Add note on / });
  const xs: number[] = [];
  for (let i = 0; i < RUNS; i++) {
    const from = await rows
      .nth(2 + i)
      .locator(".px-annotate__block")
      .boundingBox();
    const to = await rows
      .nth(4 + i)
      .locator(".px-annotate__block")
      .boundingBox();
    if (!from || !to) throw new Error("no block boxes");
    // The test marks the selection end; the bar marks its own paint once per mount.
    await page.evaluate(() => {
      for (const m of ["pernix:selection-end", "pernix:selection-bar"]) performance.clearMarks(m);
      window.addEventListener("pointerup", () => performance.mark("pernix:selection-end"), {
        capture: true,
        once: true,
      });
    });
    await page.mouse.move(from.x + 4, from.y + 4);
    await page.mouse.down();
    await page.mouse.move(to.x + 20, to.y + to.height - 4, { steps: 5 });
    await page.mouse.up();
    await expect(bar).toHaveAccessibleName(
      `Add note on lines ${2 * (2 + i) + 1}–${2 * (4 + i) + 1}`,
    );
    await waitMark(page, "pernix:selection-bar");
    xs.push(await between(page, "pernix:selection-end", "pernix:selection-bar"));
    await page.keyboard.press("Escape");
    await expect(bar).toHaveCount(0);
  }
  budget("B16 selection-end -> selection-bar", xs, 300);
});

const TODAY_PAINT = 313;
test("B14 annotate 1 MiB with marks: parseDoc + first gutter layout", async ({ fake, page }) => {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  for (const mib of [1, 1 / 16]) {
    const doc = mixDoc(mib);
    fake.setItem({
      ...spec,
      attachments: spec.attachments.map((a) =>
        a.id === AT.design ? { ...a, lines: doc.lines ?? null } : a,
      ),
    });
    fake.setRendered(SPEC, AT.design, doc);
    const [paint, gutter]: number[][] = [[], []];
    for (let i = 0; i < RUNS; i++) {
      await page.goto(`/items/${SPEC}/attachments/${AT.design}`);
      await waitMark(page, "pernix:doc-paint");
      await waitMark(page, "pernix:gutter-layout");
      paint.push(await between(page, "pernix:parse-doc", "pernix:doc-paint"));
      gutter.push(await between(page, "pernix:doc-paint", "pernix:gutter-layout"));
    }
    const kib = mib * 1024;
    report(`B14 ${kib} KiB parse -> doc text paint`, paint);
    const g = report(`B14 ${kib} KiB doc paint -> visible gutter placed`, gutter);
    const n = await page.locator(".px-annotate__unit").count();
    console.log(`B14 ${kib} KiB unit buttons in the DOM: ${n}`);
    // The gutter mark follows the paint mark, so no sample is negative.
    expect(Math.min(...gutter)).toBeGreaterThanOrEqual(0);
    if (mib === 1) {
      // Min, not median: shared runners vary widely (1907-3472 ms in windows run 46443027043 job 141932876339); the median is still logged.
      ceiling(
        `B14 ${kib} KiB parse -> doc text paint, min`,
        Math.min(...paint),
        6 * (TODAY_PAINT + 50),
      );
      ceiling(`B14 ${kib} KiB doc paint -> visible gutter placed, median`, g, 6 * 200);
      expect(n).toBeLessThan(500);
    }
  }
});
