import type { Page } from "@playwright/test";
import { advance } from "./clock";
import {
  ASSIGN,
  AT,
  boardOf,
  itemFor,
  needsBoard,
  PROJECT_KEY,
  post,
  projectRow,
  SPEC,
  systemProjects,
  thread,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test } from "./test";

test.skip(({ isMobile }) => isMobile, "budgets are measured on desktop only");

test("first render: median pernix:ready of 5 cold loads <= 1500 ms", async ({ fake, browser }) => {
  const times: number[] = [];
  for (let i = 0; i < 5; i++) {
    const context = await browser.newContext({ baseURL: fake.url });
    await context.request.post("/api/session", { data: { token: fake.issueToken() } });
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await page.goto("/board");
    const t = await page.evaluate(
      () =>
        new Promise<number>((done) => {
          const read = () => performance.getEntriesByName("pernix:ready")[0]?.startTime;
          const poll = () => (read() === undefined ? setTimeout(poll, 10) : done(read() as number));
          poll();
        }),
    );
    expect(errors).toEqual([]);
    times.push(t);
    await context.close();
  }
  const median = [...times].sort((a, b) => a - b)[2];
  console.log(
    `first render pernix:ready median ${median.toFixed(1)} ms (${times.map((t) => t.toFixed(1)).join(", ")})`,
  );
  expect(median).toBeLessThanOrEqual(1500);
});

const api = (fake: Fake) => fake.requests.filter((r) => / \/api\//.test(r));
const CHUNKS = {
  item: /\/assets\/ItemPage-[^/]*\.js$/,
  form: /\/assets\/FormPage-[^/]*\.js$/,
  threads: /\/assets\/ThreadsTab-[^/]*\.js$/,
  upload: /\/assets\/upload-[^/]*\.js$/,
  compose: /\/assets\/(Composer|MarkdownEditor)-[^/]*\.js$/,
};

function chunkFetches(page: Page) {
  const seen = { item: 0, form: 0, threads: 0, upload: 0, compose: 0 };
  page.on("request", (r) => {
    const path = new URL(r.url()).pathname;
    for (const [k, re] of Object.entries(CHUNKS)) if (re.test(path)) seen[k as keyof typeof seen]++;
  });
  return seen;
}

test("B8 idle /board: no /api/* requests, one stream, one item and no form, threads or upload chunk over 120 s", async ({
  fake,
  page,
}) => {
  const chunks = chunkFetches(page);
  await page.clock.install();
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  // becomeReady asks /api/system once for the login.
  await expect.poll(() => fake.requests).toContain("GET /api/system");
  const before = api(fake);
  await advance(page, fake, 120_000);
  expect(api(fake)).toEqual(before);
  expect(fake.streams()).toBe(1);
  expect(chunks).toEqual({ item: 1, form: 0, threads: 0, upload: 0, compose: 0 });
  await expect(page.locator(".px-conn--connected")).toBeVisible();
});

test("B8 idle /items/:id: no /api/* requests, one stream, one item and no form, threads or upload chunk over 120 s", async ({
  fake,
  page,
}) => {
  const chunks = chunkFetches(page);
  const board = boardOf(24);
  const id = board.entries[0].id;
  fake.setBoard(board);
  await page.clock.install();
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${id}`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await expect.poll(() => fake.requests).toContain(`GET /api/items/${id}`);
  await expect.poll(() => fake.requests).toContain("GET /api/system");
  // The Expert chats panel reads once when the overview opens.
  await expect.poll(() => fake.requests).toContain(`GET /api/items/${id}/consultations`);
  await expect.poll(() => fake.requests).toContain(`GET /api/items/${id}/experts`);
  await expect.poll(() => fake.requests).toContain("GET /api/experts/availability");
  const before = api(fake);
  await advance(page, fake, 120_000);
  expect(api(fake)).toEqual(before);
  expect(fake.streams()).toBe(1);
  expect(chunks).toEqual({ item: 1, form: 0, threads: 0, upload: 0, compose: 0 });
  await expect(page.locator(".px-conn--connected")).toBeVisible();
});

test("B8 idle thread read: no /api/* requests, one stream and no compose or upload chunk over 120 s", async ({
  fake,
  page,
}) => {
  const chunks = chunkFetches(page);
  const id = "it_0000000001";
  const th = "th_000000000a";
  fake.setItem(
    itemFor("in-progress", {
      id,
      title: "Idle thread",
      threads: [thread({ id: th, posts: [post({ body: "Idle?", bodyHtml: "<p>Idle?</p>" })] })],
    }),
  );
  await page.clock.install();
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${id}/threads?thread=${th}`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await expect(page.getByRole("region", { name: "Idle?" }).getByRole("article")).toHaveCount(1);
  await expect.poll(() => fake.requests).toContain("GET /api/system");
  const before = api(fake);
  await advance(page, fake, 120_000);
  expect(api(fake)).toEqual(before);
  expect(fake.streams()).toBe(1);
  expect(chunks).toEqual({ item: 1, form: 0, threads: 1, upload: 0, compose: 0 });
  await expect(page.locator(".px-conn--connected")).toBeVisible();
});

const GESTURE_CHUNKS =
  /\/assets\/(ConfirmDialog|confirm|approvals|NoteEditor|MarkdownEditor)-[^/]*\.js$/;

for (const [name, path, shown] of [
  ["docs", `/items/${SPEC}/docs`, ".px-docs__body h1"],
  ["reports", `/items/${SPEC}/reports`, ".px-reports__open h1"],
  ["annotation", `/items/${SPEC}/attachments/${AT.design}`, ".px-note"],
] as const)
  test(`B8 idle ${name}: no /api/* requests, one stream and no approvals, confirm or note chunk over 120 s`, async ({
    fake,
    page,
  }) => {
    const gestures: string[] = [];
    page.on("request", (r) => {
      if (GESTURE_CHUNKS.test(new URL(r.url()).pathname)) gestures.push(r.url());
    });
    await page.clock.install();
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(path);
    await expect(page.locator(".px-conn--connected")).toBeVisible();
    await expect(page.locator(shown).first()).toBeVisible();
    await expect.poll(() => fake.requests).toContain("GET /api/system");
    const before = api(fake);
    await advance(page, fake, 120_000);
    expect(api(fake)).toEqual(before);
    expect(fake.streams()).toBe(1);
    expect(gestures).toEqual([]);
    await expect(page.locator(shown).first()).toBeVisible();
    await expect(page.locator(".px-conn--connected")).toBeVisible();
  });

// /system and /settings poll by design (D9); the cadence is covered in system.spec.ts.
for (const [name, path, shown, setup] of [
  ["/needs-you", "/needs-you", ".px-needs__group", (f: Fake) => f.setBoard(needsBoard)],
  [
    "/projects/:key",
    `/projects/${PROJECT_KEY}`,
    ".px-proj__card",
    (f: Fake) => {
      f.setBoard(boardOf(24));
      f.setSystem({ ...systemProjects, projects: [...systemProjects.projects, projectRow] });
    },
  ],
  [
    "/items/:id/assignments",
    `/items/${ASSIGN.working.id}/assignments`,
    ".px-assign .px-panel",
    (f: Fake) => f.setItem(ASSIGN.working),
  ],
] as const)
  test(`B8 idle ${name}: no /api/* requests, one stream and no confirm chunk over 120 s`, async ({
    fake,
    page,
  }) => {
    const gestures: string[] = [];
    page.on("request", (r) => {
      if (GESTURE_CHUNKS.test(new URL(r.url()).pathname)) gestures.push(r.url());
    });
    setup(fake);
    await page.clock.install();
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(path);
    await expect(page.locator(".px-conn--connected")).toBeVisible();
    await expect(page.locator(shown).first()).toBeVisible();
    await expect.poll(() => fake.requests).toContain("GET /api/system");
    if (name === "/needs-you")
      await expect.poll(() => fake.requests).toContain("GET /api/messages");
    if (name === "/projects/:key") {
      await expect(page.getByRole("region", { name: "Charter", exact: true })).toBeVisible();
      expect(fake.requests.filter((r) => r.startsWith("GET /api/project?"))).toEqual([
        `GET /api/project?project=${projectRow.name}`,
      ]);
    }
    const before = api(fake);
    await advance(page, fake, 120_000);
    expect(api(fake)).toEqual(before);
    expect(fake.streams()).toBe(1);
    expect(gestures).toEqual([]);
    await expect(page.locator(shown).first()).toBeVisible();
  });
