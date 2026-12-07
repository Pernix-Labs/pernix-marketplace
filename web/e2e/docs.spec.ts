import type { Page } from "@playwright/test";
import type { Approval, DocState, HistoryView, ItemView } from "../src/api";
import { AT, event, hashOf, ONE_OFF, post, SPEC, spec, thread } from "./fake/fixtures";
import { MIX_LINES } from "./fake/mix";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const T0 = 1_795_000_000_000;
const BASE = `/items/${SPEC}/docs`;
const CLAUDE = { agent: { handle: "claude-1", agent: "claude", model: "opus", foreman: false } };

async function signIn(page: Page, fake: Fake, path = BASE) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

const switcher = (page: Page) => page.getByRole("navigation", { name: "Spec docs" });
const head = (page: Page) => page.locator(".px-dochead__head");
const record = (page: Page) => page.locator(".px-dochead__record");
const body = (page: Page) => page.locator(".px-docs__body");
const approve = (page: Page) => page.getByRole("button", { name: "Approve", exact: true });

const docs = (...d: Partial<DocState>[]) =>
  spec.docs?.map((x, i) => ({ ...x, ...d[i] })) as ItemView["docs"];
const approval = (o: Partial<Approval> = {}): Approval => ({
  by: "human",
  via: "ui",
  quote: null,
  at: T0 + 1000,
  hash: hashOf(AT.requirements),
  ...o,
});
const hist = (at: number, op: HistoryView["op"], actor: HistoryView["actor"] = "human") =>
  ({
    id: { item: SPEC, key: `k-${at}`, group: 0 },
    at,
    actor,
    channel: "ui",
    op,
  }) satisfies HistoryView;
const missing = { gate: "missing", current: null, submittedAt: null } as const;

type State = { name: string; path: string; v: ItemView; check(page: Page): Promise<void> };

const STATES: State[] = [
  {
    name: "Design waits for you",
    path: BASE,
    v: spec,
    async check(page) {
      await expect(switcher(page).getByRole("link", { name: /Design/ })).toHaveAttribute(
        "aria-current",
        "page",
      );
      await expect(head(page)).toContainText("DesignPending review");
      await expect(record(page)).toHaveText(/^Submitted · .+ · waits for you$/);
      await expect(approve(page)).toBeEnabled();
      await expect(page.getByRole("link", { name: "Request changes" })).toHaveAttribute(
        "href",
        `/items/${SPEC}/attachments/${AT.design}`,
      );
      await expect(body(page).locator("h1")).toHaveText("design.md");
    },
  },
  {
    name: "Requirements approved in the UI",
    path: `${BASE}?doc=requirements`,
    v: { ...spec, docs: docs({ approval: approval() }) },
    async check(page) {
      await expect(head(page)).toContainText("RequirementsApproved");
      await expect(record(page)).toHaveText(/^Approved by you · .+ · in the UI · hash 0000000$/);
      await expect(approve(page)).toHaveCount(0);
      await expect(body(page).locator("h1")).toHaveText("requirements.md");
    },
  },
  {
    name: "Design approved verbally",
    path: `${BASE}?doc=design`,
    v: {
      ...spec,
      flags: [],
      docs: docs(
        {},
        {
          gate: "approved",
          approval: approval({
            by: "foreman",
            via: "verbal",
            quote: "Ship it",
            hash: hashOf(AT.design),
          }),
        },
      ),
    },
    async check(page) {
      await expect(head(page)).toContainText("DesignApproved verbally");
      await expect(record(page)).toHaveText(
        /^Approved by foreman for you · quote: “Ship it” · .+$/,
      );
      await expect(approve(page)).toHaveCount(0);
    },
  },
  {
    name: "Requirements edited after approval",
    path: `${BASE}?doc=requirements`,
    v: {
      ...spec,
      docs: docs({ gate: "pending-review", approval: null }),
      history: [
        hist(T0 + 1000, { "doc-approved": { doc: "requirements", approval: approval() } }),
        hist(T0 + 5000, { "doc-reset": { doc: "requirements", previous: approval() } }, CLAUDE),
      ],
    },
    async check(page) {
      await expect(head(page)).toContainText("RequirementsChanged after approval");
      await expect(record(page)).toHaveText(
        "Edited by claude after approval · back to Pending review · approval kept in history",
      );
      await expect(page.getByRole("link", { name: "Request changes" })).toBeVisible();
      await approve(page).click();
      await page.getByRole("dialog").getByRole("button", { name: "Approve Requirements" }).click();
      await expect(head(page)).toContainText("RequirementsApproved");
    },
  },
  {
    name: "Tasks waits for Design",
    path: `${BASE}?doc=tasks`,
    v: { ...spec, docs: docs({}, {}, {}, missing) },
    async check(page) {
      await expect(page.getByText("Tasks comes after Design")).toBeVisible();
      await expect(page.getByText(/writes Tasks once Design is approved\./)).toBeVisible();
      await expect(head(page)).toHaveCount(0);
      await page.getByRole("link", { name: "Open Design" }).click();
      await expect(page).toHaveURL(`${BASE}?doc=design`);
      await expect(head(page)).toContainText("DesignPending review");
    },
  },
  {
    name: "No requirements yet",
    path: BASE,
    v: { ...spec, flags: [], docs: docs(missing, missing, missing, missing) },
    async check(page) {
      await expect(page.getByText("No requirements yet.")).toBeVisible();
      await expect(page.locator(".px-docs").getByRole("link", { name: /^Open / })).toHaveCount(0);
    },
  },
  {
    name: "Changes requested with notes",
    path: `${BASE}?doc=design`,
    v: {
      ...spec,
      flags: [],
      docs: docs({}, { gate: "changes-requested", changesOn: AT.design }),
    },
    async check(page) {
      await expect(head(page)).toContainText("DesignChanges requested");
      await expect(record(page)).toHaveText(
        /^You requested changes with 1 note · .+ · open the notes$/,
      );
      await expect(record(page).getByRole("link", { name: "open the notes" })).toHaveAttribute(
        "href",
        `/items/${SPEC}/attachments/${AT.design}`,
      );
      await expect(approve(page)).toHaveCount(0);
    },
  },
];

test.describe("04 states", () => {
  for (const s of STATES)
    test(s.name, async ({ fake, page }) => {
      fake.setItem(s.v);
      await signIn(page, fake, s.path);
      await s.check(page);
    });

  test("Design waits for you · Dark", async ({ fake, page }) => {
    await page.emulateMedia({ colorScheme: "dark" });
    await signIn(page, fake);
    await STATES[0].check(page);
  });
});

test("Docs tab, post and report html byte-identical to the served html", async ({ fake, page }) => {
  const mix = { html: MIX_LINES, lines: 48 };
  fake.setRendered(SPEC, AT.design, mix);
  fake.setRendered(SPEC, AT.review1, mix);
  const t = thread({ posts: [post({ bodyHtml: MIX_LINES })] });
  fake.setItem({ ...spec, threads: [t] });
  const pages = [
    [`${BASE}?doc=design`, ".px-docs__body .px-md"],
    [`/items/${SPEC}/threads?thread=${t.id}`, ".px-post .px-md"],
    [`/items/${SPEC}/reports?report=${AT.review1}`, ".px-md"],
  ];
  await signIn(page, fake, pages[0][0]);
  const served = await page.evaluate((h) => {
    const t = document.createElement("template");
    t.innerHTML = h;
    return t.innerHTML;
  }, MIX_LINES);
  expect(served).toContain('data-sl="25-25"');
  for (const [path, sel] of pages) {
    await page.goto(path);
    const md = page.locator(sel, { hasText: "qb" });
    await expect(md).toHaveCount(1);
    // MarkdownHtml wraps each table in a scroll region after render: unwrap it to compare the html.
    const html = await md.evaluate((e) => {
      const c = e.cloneNode(true) as Element;
      for (const w of c.querySelectorAll(".px-md__table")) w.replaceWith(...w.childNodes);
      return c.innerHTML;
    });
    expect(html, path).toBe(served);
  }
});

test("Task item: no Docs tab, /docs shows the empty state", async ({ fake, page }) => {
  await signIn(page, fake, `/items/${ONE_OFF}/docs`);
  await expect(page.getByText("This item has no spec docs.")).toBeVisible();
  await expect(page.getByRole("link", { name: "Docs", exact: true })).toHaveCount(0);
  await page.getByRole("link", { name: "Go to Overview" }).click();
  await expect(page).toHaveURL(`/items/${ONE_OFF}`);
});

test("?doc survives reload; a doc switch replaces the entry (R4.6)", async ({ fake, page }) => {
  await signIn(page, fake, `${BASE}?doc=requirements`);
  await expect(head(page)).toContainText("Requirements");
  const len = await page.evaluate(() => history.length);
  await switcher(page).getByRole("link", { name: /Tasks/ }).click();
  await expect(page).toHaveURL(`${BASE}?doc=tasks`);
  await expect(body(page).locator("h1")).toHaveText("tasks.md");
  expect(await page.evaluate(() => history.length)).toBe(len);
  await page.reload();
  await expect(switcher(page).getByRole("link", { name: /Tasks/ })).toHaveAttribute(
    "aria-current",
    "page",
  );
  await expect(body(page).locator("h1")).toHaveText("tasks.md");
});

test("an event with a new current version shows its HTML and keeps ?doc", async ({
  fake,
  page,
}) => {
  await signIn(page, fake, `${BASE}?doc=design`);
  await expect(body(page).locator("h1")).toHaveText("design.md");
  const a = fake.swapDoc("design");
  fake.emit({ ...event(SPEC, "attach"), id: { item: SPEC, key: "swap", group: 0 } });
  await expect(body(page).locator("h1")).toHaveText("design.md (new version)");
  await expect(page).toHaveURL(`${BASE}?doc=design`);
  expect(fake.requests).toContain(`GET /api/items/${SPEC}/attachments/${a.id}/rendered`);
});

for (const ro of [
  { name: "Done item", v: { ...spec, status: "done" } as ItemView, info: false },
  { name: "another login's item", v: { ...spec, writable: false }, info: true },
])
  test(`${ro.name} is read-only and keeps the doc`, async ({ fake, page }) => {
    fake.setItem(ro.v);
    await signIn(page, fake, `${BASE}?doc=design`);
    await expect(body(page).locator("h1")).toHaveText("design.md");
    await expect(head(page)).toContainText("DesignPending review");
    await expect(approve(page)).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Request changes" })).toHaveCount(0);
    await expect(
      page
        .getByRole("dialog")
        .getByText("This item is on another login's board. It can't be changed here."),
    ).toHaveCount(ro.info ? 1 : 0);
  });

test("offline disables Approve with the reconnect hint", async ({ fake, page }) => {
  await signIn(page, fake);
  await expect(approve(page)).toBeEnabled();
  fake.down(true);
  await expect(approve(page)).toBeDisabled();
  await expect(approve(page)).toHaveAttribute("title", "Reconnect to send.");
  fake.down(false);
  await expect(approve(page)).toBeEnabled({ timeout: 15_000 });
  expect(fake.commands()).toEqual([]);
});

test("E12 doc blocks are spaced, headings set apart", async ({ fake, page }) => {
  const html =
    '<div data-l="1-1">\n<h1>Title</h1>\n</div>\n<div data-l="3-3">\n<p>Intro</p>\n</div>\n' +
    '<div data-l="5-6">\n<ul>\n<li>a</li>\n<li>b</li>\n</ul>\n</div>\n' +
    '<div data-l="8-8">\n<h2>Next</h2>\n</div>\n<div data-l="10-10">\n<p>More</p>\n</div>\n';
  fake.setRendered(SPEC, AT.design, { html, lines: 10 });
  await signIn(page, fake, `${BASE}?doc=design`);
  // Docs tab, then the annotation view of the same version.
  for (const [path, blocks] of [
    [`${BASE}?doc=design`, ".px-docs__body .px-md > [data-l]"],
    [`/items/${SPEC}/attachments/${AT.design}`, ".px-annotate__block"],
  ]) {
    await page.goto(path);
    await expect(page.locator(blocks).filter({ hasText: "More" })).toBeVisible();
    const gaps = await page.locator(blocks).evaluateAll((els) =>
      els.slice(1).map((e, i) => {
        const prev = els[i].getBoundingClientRect().bottom;
        return Math.round(e.getBoundingClientRect().top - prev);
      }),
    );
    expect(gaps, path).toHaveLength(4);
    const [h1p, pul, ulh2, h2p] = gaps;
    for (const g of gaps) expect(g, path).toBeGreaterThanOrEqual(8);
    expect(ulh2, path).toBeGreaterThan(pul);
    expect(h1p, path).toBeLessThan(ulh2);
    expect(h2p, path).toBeLessThan(ulh2);
  }
});
