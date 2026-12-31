import type { Page, Response } from "@playwright/test";
import { SPEC, spec } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { boxes, expect, test } from "./test";

// it_e40e0d153c: notes on the item description, keyboard only, wide and phone.
test("description: keyboard note, marker opens the card, Send sends only that note", async ({
  fake,
  page,
}) => {
  fake.setItem({
    ...spec,
    notes: [],
    submissions: [],
    description: "First line here\n\nSecond line of the description",
    descriptionHtml: "<p>First line here</p>\n<p>Second line of the description</p>",
  });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${SPEC}`);
  await page.getByRole("group", { name: "Description" }).focus();
  const text = page.getByRole("group", { name: "Description" });
  // The notes part has loaded once the text carries the keyboard hint.
  await expect(text).toHaveAttribute("aria-describedby", /.+/);
  await expect(text).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await page.getByRole("textbox", { name: "Note" }).fill("Say which run");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  const add = fake.commands().find((c) => c.body?.kind === "add-note");
  expect(add?.body).toEqual({
    kind: "add-note",
    lines: { start: 3, end: 3 },
    body: "Say which run",
    quote: "Second line of the description",
  });
  await expect(page.getByRole("button", { name: "Request changes (1)" })).toBeVisible();
  await page.getByRole("button", { name: "Open note 1" }).click();
  const card = page.locator(".px-note");
  await expect(card).toContainText("Second line of the description");
  await card.getByRole("button", { name: "Send note" }).click();
  const sent = fake.commands().find((c) => c.body?.kind === "request-changes");
  expect(sent?.body).toEqual({ kind: "request-changes", note: expect.any(String) });
  await expect(page.locator(".px-sentnotes > summary")).toHaveText("Sent notes (1)");
  await expect(page.getByRole("button", { name: "Open note 1" })).toHaveCount(0);
});

// Review F1: markdown syntax never renders, so a note without a selected quote places by its line, not "On changed text".
test("description: notes on a heading and a list line sit on their lines", async ({
  fake,
  page,
}) => {
  fake.setItem({
    ...spec,
    submissions: [],
    description: "## Goal\n\n1. Selecting text first",
    descriptionHtml: "<h2>Goal</h2>\n<ol><li>Selecting text first</li></ol>",
    // As `pernix item note --description --lines 1-1` without --quote stores it: the source line.
    notes: [
      {
        id: "nt_0000000001",
        number: 1,
        file: "description",
        lines: { start: 1, end: 1 },
        excerpt: "## Goal",
        quote: "## Goal",
        author: "human",
        at: 0,
        body: "From the CLI",
        bodyHtml: "<p>From the CLI</p>",
        state: "draft",
        submission: null,
      },
    ],
  });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${SPEC}`);
  const text = page.getByRole("group", { name: "Description" });
  await text.focus();
  await expect(text).toHaveAttribute("aria-describedby", /.+/);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await page.getByRole("textbox", { name: "Note" }).fill("By keyboard");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  const add = fake.commands().find((c) => c.body?.kind === "add-note");
  expect(add?.body).toEqual({
    kind: "add-note",
    lines: { start: 3, end: 3 },
    body: "By keyboard",
    quote: "Selecting text first",
  });
  await expect(page.getByRole("button", { name: "Open note 2" })).toBeVisible();
  await expect(page.getByText("On changed text")).toHaveCount(0);
  for (const [n, line] of [
    [1, text.locator("h2")],
    [2, text.locator("li")],
  ] as const) {
    // Markers are placed by script after the text resizes: compare marker and line of one moment.
    await expect
      .poll(async () => {
        const [m, l] = await boxes(page.getByRole("button", { name: `Open note ${n}` }), line);
        const y = m.y + m.height / 2;
        return y >= l.y && y <= l.y + l.height;
      }, `note ${n} marker on its line`)
      .toBe(true);
  }
});

const BLOCKS: [string, string][] = [
  ["1-2", "<p>Soft line one\nsoft line two</p>"],
  [
    "4-6",
    '<table><thead><tr data-sl="4-4"><th>Key</th><th>Use</th></tr></thead><tbody>\n<tr data-sl="6-6"><td>Enter</td><td>adds</td></tr>\n</tbody></table>',
  ],
  [
    "8-10",
    '<ul>\n<li data-sl="8-9">top\n<ul>\n<li data-sl="9-9">nested</li>\n</ul>\n</li>\n<li data-sl="10-10">after</li>\n</ul>',
  ],
];
const SOURCE =
  "Soft line one\nsoft line two\n\n| Key | Use |\n| - | - |\n| Enter | adds |\n\n- top\n  - nested\n- after";

async function fresh(page: Page, fake: Fake) {
  fake.setItem({
    ...spec,
    notes: [],
    submissions: [],
    description: SOURCE,
    descriptionHtml: BLOCKS.map(([, h]) => h.replace(/ data-sl="[^"]*"/g, "")).join("\n"),
  });
  fake.setRendered(SPEC, "description", {
    html: BLOCKS.map(([l, h]) => `<div data-l="${l}">\n${h}\n</div>\n`).join(""),
    lines: 10,
  });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${SPEC}`);
  await expect(page.getByRole("group", { name: "Description" })).toBeVisible();
}

const edge = (page: Page, w: string, end: boolean) =>
  page.evaluate(
    ([w, end]) => {
      const root = document.querySelector(".px-dnotes__text") as Element;
      const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      for (let n = walk.nextNode() as Text | null; n; n = walk.nextNode() as Text | null) {
        const i = n.data.indexOf(w);
        if (i < 0) continue;
        const r = document.createRange();
        r.setStart(n, i);
        r.setEnd(n, i + w.length);
        const b = r.getBoundingClientRect();
        return { x: end ? b.right - 1 : b.left + 1, y: b.top + b.height / 2 };
      }
      throw new Error(`no "${w}" in the description`);
    },
    [w, end] as const,
  );

// Two frames after an answer the page has drawn whatever it did with it.
async function drawn(page: Page, answer: Promise<Response>) {
  await (await answer).finished();
  await page.evaluate(
    () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))),
  );
}

// The first press loads the notes part; it arrives with the pointer still down. A press in a table focuses the
// table's scroll region instead, so there the part loads on release.
async function drag(page: Page, from: string, to: string, loads: boolean) {
  const a = await edge(page, from, false);
  const b = await edge(page, to, true);
  const text = await page.locator(".px-dnotes__text").elementHandle();
  const loaded = loads ? page.waitForResponse("**/assets/DescriptionNotes-*.js") : null;
  await page.mouse.move(a.x, a.y);
  await page.mouse.down();
  await page.mouse.move((a.x + b.x) / 2, (a.y + b.y) / 2);
  if (loaded) await drawn(page, loaded);
  expect(await text?.evaluate((e) => e.isConnected), "the text stays during the drag").toBe(true);
  await page.mouse.move(b.x, b.y, { steps: 3 });
  await page.mouse.up();
}

const save = async (page: Page, body: string) => {
  await page.getByRole("textbox", { name: "Note" }).fill(body);
  await page.getByRole("button", { name: "Save", exact: true }).click();
};
const added = (fake: Fake) =>
  fake
    .commands()
    .map((c) => c.body)
    .filter((b) => b?.kind === "add-note");

for (const c of [
  { name: "inside a line", from: "line one", to: "line one", on: "line 1", quote: "line one" },
  { name: "over a soft line break", from: "one", to: "soft", on: "lines 1–2", quote: "one soft" },
  { name: "over two cells", from: "Enter", to: "adds", on: "line 6", quote: "Enter adds" },
])
  test(`F1 F2: the first mouse drag on a fresh page, ${c.name}`, async ({
    fake,
    page,
    isMobile,
  }) => {
    test.skip(isMobile, "a mouse drag is desktop");
    await fresh(page, fake);
    await drag(page, c.from, c.to, c.from !== "Enter");
    await page.getByRole("button", { name: `Add note on ${c.on}`, exact: true }).click();
    await save(page, "By mouse");
    expect(added(fake)).toEqual([expect.objectContaining({ quote: c.quote })]);
    await expect(page.locator(".px-dnotes__body .px-dnote__mark")).toHaveCount(1);
    await expect(page.getByText("On changed text")).toHaveCount(0);
  });

test("F2 F3: the arrow keys pass a nested list, keyboard notes keep their words apart", async ({
  fake,
  page,
}) => {
  await fresh(page, fake);
  const text = page.getByRole("group", { name: "Description" });
  await text.focus();
  await expect(text).toHaveAttribute("aria-describedby", /.+/);
  const said = page.locator(".px-dnotes > .px-sr-only[role=status]");
  const lines = ["Line 1", "Line 2", "Line 4", "Line 6", "Lines 8–9", "Line 9", "Line 10"];
  for (const l of lines) {
    await page.keyboard.press("ArrowDown");
    await expect(said).toHaveText(l);
  }
  for (const l of lines.slice(0, -1).reverse()) {
    await page.keyboard.press("ArrowUp");
    await expect(said).toHaveText(l);
  }
  await page.keyboard.press("Shift+ArrowDown");
  await page.keyboard.press("Enter");
  await save(page, "Two lines");
  await expect(page.locator(".px-dnotes__body .px-dnote__mark")).toHaveCount(1);
  await text.focus();
  for (let i = 0; i < 6; i++) await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await save(page, "Nested");
  await expect(page.locator(".px-dnotes__body .px-dnote__mark")).toHaveCount(2);
  expect(added(fake)).toEqual([
    expect.objectContaining({ lines: { start: 1, end: 2 }, quote: "Soft line one soft line two" }),
    expect.objectContaining({ lines: { start: 9, end: 9 }, quote: "nested" }),
  ]);
  await expect(page.getByText("On changed text")).toHaveCount(0);
});

test("F4: an emptied description keeps its drafts in reach", async ({ fake, page }) => {
  fake.setItem({
    ...spec,
    submissions: [],
    description: "",
    descriptionHtml: "",
    notes: [
      {
        id: "nt_0000000001",
        number: 1,
        file: "description",
        lines: { start: 1, end: 1 },
        excerpt: "",
        quote: "Old words",
        author: "human",
        at: 0,
        body: "Still here",
        bodyHtml: "<p>Still here</p>",
        state: "draft",
        submission: null,
      },
    ],
  });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${SPEC}`);
  await expect(page.getByText("On changed text")).toBeVisible();
  await page.getByRole("button", { name: "Open note 1" }).click();
  const card = page.locator(".px-note");
  await expect(card).toContainText("has changed since the note was written");
  await card.getByRole("button", { name: "Send note" }).click();
  await expect(page.locator(".px-sentnotes > summary")).toHaveText("Sent notes (1)");
});

test("F1: the text is not replaced during a drag, and keys work after a click", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "a mouse drag is desktop");
  await fresh(page, fake);
  const text = page.getByRole("group", { name: "Description" });
  const release = fake.hold(`/api/items/${SPEC}/description/rendered`);
  const a = await edge(page, "Soft", false);
  const asked = page.waitForRequest("**/description/rendered");
  await page.mouse.click(a.x, a.y);
  await asked;
  const b = await edge(page, "one", true);
  await page.mouse.move(a.x, a.y);
  await page.mouse.down();
  await page.mouse.move((a.x + b.x) / 2, a.y);
  const answer = page.waitForResponse("**/description/rendered");
  release();
  await drawn(page, answer);
  // Only the new text carries line marks.
  const marks = page.locator(".px-dnotes__text [data-l]");
  await expect(marks).toHaveCount(0);
  await page.mouse.move(b.x, b.y, { steps: 3 });
  await page.mouse.up();
  await expect(marks).toHaveCount(BLOCKS.length);
  await expect(page.getByRole("button", { name: "Add note on line 1", exact: true })).toBeVisible();
  expect(await page.evaluate(() => getSelection()?.toString())).toBe("Soft line one");
  await expect(text).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("button", { name: "Add note on line 2", exact: true })).toBeVisible();
});
