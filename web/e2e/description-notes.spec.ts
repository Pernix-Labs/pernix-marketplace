import { SPEC, spec } from "./fake/fixtures";
import { expect, test } from "./test";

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
    const m = await page.getByRole("button", { name: `Open note ${n}` }).boundingBox();
    const l = await line.boundingBox();
    const y = (m?.y ?? 0) + (m?.height ?? 0) / 2;
    expect(y).toBeGreaterThanOrEqual(l?.y ?? Infinity);
    expect(y).toBeLessThanOrEqual((l?.y ?? 0) + (l?.height ?? 0));
  }
});
