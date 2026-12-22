import type { Locator, Page } from "@playwright/test";
import type { ItemView, NewAttachment } from "../src/api";
import { applied, attachment, itemFor, refusal } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend<{ allowed: RegExp[] }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  allowed: async ({}, use) => use([]),
  page: async ({ context, allowed }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    for (const x of allowed) {
      const i = errors.findIndex((e) => x.test(e));
      expect(i, `expected console error: ${x}`).toBeGreaterThanOrEqual(0);
      errors.splice(i, 1);
    }
    expect(errors, "console errors, page errors or CSP violations").toEqual([]);
  },
});

const ID = "it_0000000001";
const AT = "at_0000000100";
const UPLOADS = `/api/items/${ID}/uploads`;

const base = (): ItemView =>
  itemFor("planned", { id: ID, title: "Edit me", description: "Intro", assignee: "none" });
const desc = (page: Page) => page.locator('[data-field="description"]');
const box = (page: Page) => desc(page).locator("textarea");

async function ready(page: Page, fake: Fake, path: string, heading: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect.poll(() => fake.streams()).toBe(1);
  await expect(page.getByRole("heading", { level: 1, name: heading })).toBeAttached();
}

const edit = async (page: Page, fake: Fake) => {
  const v = base();
  fake.setItem(v);
  fake.onCommand((_id, body) => {
    const { kind, ...b } = body as NewAttachment & { kind: string };
    if (kind !== "add-attachment") return { status: 200, body: applied(v) };
    const with1 = { ...v, attachments: [attachment({ ...b, id: AT })] };
    return { status: 200, body: applied(with1, [{ "attachment-added": AT }]) };
  });
  await ready(page, fake, `/items/${ID}/edit`, `Edit ${ID}`);
};

const paste = (el: Locator, name: string, bytes = [137, 80, 78, 71]) =>
  el.evaluate(
    (t, f) => {
      const dt = new DataTransfer();
      dt.items.add(new File([new Uint8Array(f.bytes)], f.name, { type: "image/png" }));
      t.dispatchEvent(
        new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }),
      );
    },
    { name, bytes },
  );

test("07 Description · image pasted, uploading; success inserts the markdown", async ({
  page,
  fake,
}) => {
  await edit(page, fake);
  await expect(desc(page).getByText("Markdown. Paste or drop images.")).toBeVisible();
  await box(page).focus();
  await box(page).press("End");
  const release = fake.hold(UPLOADS);
  await paste(box(page), "shot.png");
  await expect(desc(page).getByRole("progressbar", { name: "Uploading · 4 B" })).toBeVisible();
  await expect(
    desc(page).getByText("Images are added to the item when they upload."),
  ).toBeVisible();
  await expect(box(page)).toHaveValue("Intro");
  release();
  await expect(box(page)).toHaveValue(new RegExp(`^Intro[\\s\\S]*!\\[shot\\.png\\]\\(${AT}\\)`));
  await expect(desc(page).getByRole("progressbar")).toHaveCount(0);
  expect(fake.mutations().map((m) => (m.body as { kind?: string } | null)?.kind ?? m.path)).toEqual(
    [UPLOADS, "add-attachment"],
  );
});

test("an in-flight image blocks Save with a hint and arms the leave guard (F2)", async ({
  page,
  fake,
}) => {
  await edit(page, fake);
  await box(page).focus();
  const release = fake.hold(UPLOADS);
  await paste(box(page), "shot.png");
  const save = page.getByRole("button", { name: "Save" }).first();
  await expect(save).toBeDisabled();
  await expect(save).toHaveAccessibleDescription("Wait for images to upload.");
  await page.getByRole("button", { name: "Cancel" }).first().click();
  const dialog = page.getByRole("dialog", { name: "Discard changes?" });
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "Keep editing" }).click();
  release();
  await expect(box(page)).toHaveValue(new RegExp(`!\\[shot\\.png\\]\\(${AT}\\)`));
  await expect(save).toBeEnabled();
});

test("uploaded images show as thumbnails drawn in the browser; one opens the image view with stepping", async ({
  page,
  fake,
}) => {
  const PNG = [
    ...Buffer.from(
      "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=",
      "base64",
    ),
  ];
  let v = base();
  fake.setItem(v);
  fake.onCommand((_id, body) => {
    const { kind, ...b } = body as NewAttachment & { kind: string };
    if (kind !== "add-attachment") return { status: 200, body: applied(v) };
    const at = `at_${String(v.attachments.length + 100).padStart(10, "0")}`;
    v = { ...v, attachments: [...v.attachments, attachment({ ...b, id: at })] };
    fake.setItem(v);
    return { status: 200, body: applied(v, [{ "attachment-added": at }]) };
  });
  await ready(page, fake, `/items/${ID}/edit`, `Edit ${ID}`);
  await box(page).focus();
  await paste(box(page), "one.png", PNG);
  await paste(box(page), "two.png", PNG);
  const thumbs = desc(page).locator(".px-upload--thumb");
  await expect(thumbs).toHaveCount(2);
  await expect(thumbs.first()).toHaveAttribute("title", "one.png");
  await expect(desc(page).getByText(/\d+ B$/)).toHaveCount(0);
  const open = desc(page).getByRole("button", { name: "one.png" });
  await expect(open).toBeVisible();
  expect(fake.requests.filter((r) => r.includes("/attachments/"))).toEqual([]);
  await open.click();
  await expect(page.getByRole("dialog", { name: "one.png" })).toContainText("1 of 2");
  await page.getByRole("button", { name: "Next image" }).click();
  await expect(page.getByRole("dialog", { name: "two.png" })).toContainText("2 of 2");
});

test.describe("refused image", () => {
  test.use({ allowed: [/Failed to load resource.*422/] });
  test("07 Description · upload failed keeps the text", async ({ page, fake }) => {
    fake.onUpload(() => refusal("image-rejected"));
    await edit(page, fake);
    await box(page).focus();
    await paste(box(page), "shot.png");
    await expect(desc(page).getByRole("alert")).toHaveText("That image type is not supported.");
    await expect(desc(page).getByRole("button", { name: "Retry" })).toBeVisible();
    await expect(desc(page).getByRole("button", { name: "Remove" })).toBeVisible();
    await expect(box(page)).toHaveValue("Intro");
    expect(fake.mutations().map((m) => m.path)).toEqual([UPLOADS]);
  });
});

test("create: image button disabled with helper; paste leaves the text unchanged", async ({
  page,
  fake,
}) => {
  await ready(page, fake, "/items/new", "New item");
  const btn = desc(page).getByRole("button", { name: "Attach image" });
  await expect(btn).toBeDisabled();
  await expect(btn).toHaveAccessibleDescription("Add images after the item is created.");
  await box(page).fill("hello");
  await paste(box(page), "shot.png");
  await expect(box(page)).toHaveValue("hello");
  expect(fake.requests.filter((r) => r.includes("/uploads"))).toEqual([]);
});
