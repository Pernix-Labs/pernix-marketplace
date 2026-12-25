import type { Page } from "@playwright/test";
import type { ItemView, NewAttachment } from "../src/api";
import { applied, attachment, item, post, refusal, thread } from "./fake/fixtures";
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

const T0 = 1_795_000_000_000;
const ID = "it_0000000001";
const PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=",
  "base64",
);

const view = (p: Partial<ItemView> = {}): ItemView => ({ ...item(ID), title: "Files", ...p });
const card = (page: Page) => page.getByRole("region", { name: "Attachments" });

async function ready(page: Page, fake: Fake, v: ItemView) {
  fake.setItem(v);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${v.id}`);
  await expect.poll(() => fake.streams()).toBe(1);
  await expect(card(page)).toBeVisible();
}

function adds(fake: Fake, start: ItemView) {
  let v = start;
  fake.onCommand((_id, body) => {
    const { kind, ...b } = body as NewAttachment & { kind: string };
    if (kind !== "add-attachment") return { status: 200, body: applied(v) };
    const at = `at_${String(v.attachments.length + 100).padStart(10, "0")}`;
    const a = attachment({ ...b, id: at, at: T0 + 1000 });
    v = { ...v, attachments: [...v.attachments, a] };
    fake.setItem(v);
    return { status: 200, body: applied(v, [{ "attachment-added": at }]) };
  });
}

test("03 card lists files newest first with size, by and origin link", async ({ page, fake }) => {
  const t = thread({ posts: [post({ bodyHtml: "<p>Layout question</p>" })] });
  await ready(
    page,
    fake,
    view({
      threads: [t],
      attachments: [
        attachment({ id: "at_0000000001", name: "old.md", size: 512, at: T0 }),
        attachment({
          id: "at_0000000002",
          name: "spec.md",
          size: 212 * 1024,
          at: T0 + 60_000,
          origin: { post: { thread: t.id, post: t.posts[0].id } },
        }),
      ],
    }),
  );
  const c = card(page);
  await expect(c.getByText("2 files")).toBeVisible();
  await expect(c.locator(".px-att__name")).toHaveText(["spec.md", "old.md"]);
  await expect(c.locator(".px-att__size")).toHaveText(["212 KB", "512 B"]);
  const origin = c.getByRole("link", { name: "from thread Layout question" });
  await expect(origin).toHaveAttribute("href", `/items/${ID}/threads?thread=${t.id}`);
  await origin.click();
  await expect(page).toHaveURL(`/items/${ID}/threads?thread=${t.id}`);
});

test("empty card says so", async ({ page, fake }) => {
  await ready(page, fake, view());
  await expect(card(page).getByText("No attachments yet.")).toBeVisible();
  await expect(card(page).getByText("0 files")).toBeVisible();
});

test("Add file uploads, adds the attachment and lists it", async ({ page, fake }) => {
  const v = view();
  adds(fake, v);
  await ready(page, fake, v);
  const release = fake.hold(`/api/items/${ID}/uploads`);
  await card(page)
    .locator("input[type=file]")
    .setInputFiles({ name: "plan.md", mimeType: "text/markdown", buffer: Buffer.from("a\nb\n") });
  await expect(card(page).getByRole("progressbar", { name: "Uploading · 4 B" })).toBeVisible();
  release();
  await expect(card(page).getByRole("link", { name: "plan.md" })).toBeVisible();
  await expect(card(page).getByRole("progressbar")).toHaveCount(0);
  await expect(card(page).getByText("1 file")).toBeVisible();
  const [up, add] = fake.mutations();
  expect(up.path).toBe(`/api/items/${ID}/uploads`);
  expect(add.body).toMatchObject({ kind: "add-attachment", name: "plan.md", media: "markdown" });
  expect(add.key).not.toBe(up.key);
});

test.describe("refused upload", () => {
  test.use({ allowed: [/Failed to load resource.*413/] });
  test("shows the daemon's numbers; Retry adds the file", async ({ page, fake }) => {
    const v = view();
    adds(fake, v);
    fake.onUpload(() => refusal({ "too-large": 1024 * 1024 }));
    await ready(page, fake, v);
    const big = Buffer.alloc(1536 * 1024, 1);
    await card(page)
      .locator("input[type=file]")
      .setInputFiles({ name: "big.bin", mimeType: "application/octet-stream", buffer: big });
    await expect(card(page).getByRole("alert")).toHaveText("1.5 MB · limit is 1 MB");
    expect(fake.mutations().map((m) => m.path)).toEqual([`/api/items/${ID}/uploads`]);

    fake.onUpload((_i, media, bytes) => ({
      status: 200,
      body: { hash: `sha256:${"1".repeat(64)}`, size: bytes.length, lines: null, media },
    }));
    await card(page).getByRole("button", { name: "Retry" }).click();
    await expect(card(page).getByRole("link", { name: "big.bin" })).toBeVisible();
    await expect(card(page).getByRole("alert")).toHaveCount(0);
    const ups = fake.mutations().filter((m) => m.path.endsWith("/uploads"));
    expect(ups[1].key).toBe(ups[0].key);
  });
});

test.describe("refused upload, card remounted", () => {
  test.use({ allowed: [/Failed to load resource.*413/] });
  test("the failed row is still there after leaving the tab and coming back (F5)", async ({
    page,
    fake,
  }) => {
    fake.onUpload(() => refusal({ "too-large": 1024 * 1024 }));
    await ready(page, fake, view());
    await card(page)
      .locator("input[type=file]")
      .setInputFiles({
        name: "big.bin",
        mimeType: "application/octet-stream",
        buffer: Buffer.alloc(1536 * 1024, 1),
      });
    await expect(card(page).getByRole("alert")).toHaveText("1.5 MB · limit is 1 MB");
    const nav = page.getByRole("navigation", { name: "Item" });
    await nav.getByRole("link", { name: /^Threads/ }).click();
    await expect(card(page)).toHaveCount(0);
    await nav.getByRole("link", { name: "Overview" }).click();
    await expect(card(page).getByRole("alert")).toHaveText("1.5 MB · limit is 1 MB");
  });
});

test.describe("offline upload row", () => {
  test.use({ allowed: [/Failed to load resource.*413/] });
  test("Retry and Remove are disabled with Reconnect to send.", async ({ page, fake }) => {
    fake.onUpload(() => refusal({ "too-large": 1024 * 1024 }));
    await ready(page, fake, view());
    await card(page)
      .locator("input[type=file]")
      .setInputFiles({
        name: "big.bin",
        mimeType: "application/octet-stream",
        buffer: Buffer.alloc(1536 * 1024, 1),
      });
    await expect(card(page).getByRole("alert")).toHaveText("1.5 MB · limit is 1 MB");
    for (const name of ["Retry", "Remove"])
      await expect(card(page).getByRole("button", { name })).toBeEnabled();
    fake.down(true);
    for (const name of ["Retry", "Remove"]) {
      const b = card(page).getByRole("button", { name });
      await expect(b).toBeDisabled();
      await expect(b).toHaveAccessibleDescription("Reconnect to send.");
    }
  });
});

test("image thumb opens the overlay; Escape closes it and focus returns", async ({
  page,
  fake,
}) => {
  const a = attachment({ id: "at_0000000003", name: "shot.png", media: "png", size: PNG.length });
  fake.addAttachment(ID, a, PNG);
  await ready(page, fake, view({ attachments: [a] }));
  const thumb = card(page).getByRole("button", { name: "shot.png" });
  await thumb.click();
  const dialog = page.getByRole("dialog", { name: "shot.png" });
  await expect(dialog.getByRole("button", { name: "Zoom image" })).toHaveAttribute(
    "src",
    `/api/items/${ID}/attachments/${a.id}`,
  );
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(thumb).toBeFocused();
});

test("other files are download links; markdown opens the annotation view", async ({
  page,
  fake,
}) => {
  const md = attachment({ id: "at_0000000004", name: "notes.md", size: 8 });
  const pdf = attachment({
    id: "at_0000000005",
    name: "report.pdf",
    media: { other: "application/pdf" },
    size: 4,
    at: T0 + 1,
  });
  fake.addAttachment(ID, md, Buffer.from("# notes\n"));
  fake.addAttachment(ID, pdf, Buffer.from("%PDF"));
  await ready(page, fake, view({ attachments: [md, pdf] }));
  const url = page.url();
  const link = card(page).getByRole("link", { name: pdf.name });
  await expect(link).toHaveAttribute("download", pdf.name);
  await expect(link).toHaveAttribute("href", `/api/items/${ID}/attachments/${pdf.id}`);
  const [dl] = await Promise.all([page.waitForEvent("download"), link.click()]);
  expect(dl.suggestedFilename()).toBe(pdf.name);
  expect(page.url()).toBe(url);
  await expect(card(page).locator("img")).toHaveCount(0);

  const open = card(page).getByRole("link", { name: md.name });
  await expect(open).not.toHaveAttribute("download");
  await expect(open).toHaveAttribute("href", `/items/${ID}/attachments/${md.id}`);
  await open.click();
  await expect(page).toHaveURL(`/items/${ID}/attachments/${md.id}`);
  await expect(page.getByRole("region", { name: "Annotation" })).toBeVisible();
});

test("E14 the type label sits beside the file name, never over it", async ({ page, fake }) => {
  await ready(page, fake, view({ attachments: [attachment({ name: "tasks.md" })] }));
  const icon = await card(page).locator(".px-att__icon").boundingBox();
  const name = await card(page).locator(".px-att__name").boundingBox();
  const text = await card(page)
    .locator(".px-att__icon")
    .evaluate((e) => ({ scroll: e.scrollWidth, client: e.clientWidth }));
  expect(text.scroll).toBeLessThanOrEqual(text.client);
  expect((icon?.x ?? 0) + (icon?.width ?? 0)).toBeLessThanOrEqual(name?.x ?? 0);
});
