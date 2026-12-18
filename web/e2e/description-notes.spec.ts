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
