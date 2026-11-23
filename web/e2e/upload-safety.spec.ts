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

const ID = "it_0000000001";
const T0 = 1_795_000_000_000;

const FILES = [
  {
    name: "evil.svg",
    mimeType: "image/svg+xml",
    buffer: Buffer.from(
      '<svg xmlns="http://www.w3.org/2000/svg" onload="window.__px=2"><script>window.__px=1</script></svg>',
    ),
  },
  {
    name: "evil.html",
    mimeType: "text/html",
    buffer: Buffer.from("<!doctype html><script>window.__px=3</script>"),
  },
];

async function ready(page: Page, fake: Fake, v: ItemView, path: string) {
  fake.setItem(v);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect.poll(() => fake.streams()).toBe(1);
}

async function inert(page: Page, url: string) {
  expect(await page.evaluate(() => (window as { __px?: number }).__px)).toBeUndefined();
  expect(page.url()).toBe(url);
  const embeds = await page.evaluate(() =>
    [...document.querySelectorAll("img, iframe, object, embed")]
      .map((e) => e.getAttribute("src") ?? e.getAttribute("data") ?? "")
      .filter((s) => s.includes("/attachments/") || s.startsWith("blob:")),
  );
  expect(embeds).toEqual([]);
}

test.describe("as post image", () => {
  const refused = /Failed to load resource.*422/;
  // Tuple form: a bare two-element array would read as [value, options].
  test.use({ allowed: [[refused, refused], { scope: "test" }] });
  test("the daemon refuses both; each shows as a refusal row", async ({ page, fake }) => {
    fake.onUpload(() => refusal("image-rejected"));
    const t = thread();
    const path = `/items/${ID}/threads?thread=${t.id}`;
    await ready(page, fake, { ...item(ID), threads: [t] }, path);
    const composer = page.locator(".px-composer");
    await page.getByPlaceholder("Reply in thread…").focus();
    const [chooser] = await Promise.all([
      page.waitForEvent("filechooser"),
      composer.getByRole("button", { name: "Attach image" }).click(),
    ]);
    await chooser.setFiles(FILES);
    await expect(composer.getByRole("alert")).toHaveText([
      "That image type is not supported.",
      "That image type is not supported.",
    ]);
    await expect(composer.getByText("evil.svg")).toBeVisible();
    await expect(composer.getByText("evil.html")).toBeVisible();
    expect(fake.mutations().map((m) => m.path)).toEqual([
      `/api/items/${ID}/uploads`,
      `/api/items/${ID}/uploads`,
    ]);
    await inert(page, `${fake.url}${path}`);
  });
});

test("as Attachments file: accepted, served as attachment, shown as download links", async ({
  page,
  fake,
}) => {
  let v: ItemView = { ...item(ID), threads: [thread({ posts: [post()] })] };
  fake.onCommand((_id, body) => {
    const { kind, ...b } = body as NewAttachment & { kind: string };
    if (kind !== "add-attachment") return { status: 200, body: applied(v) };
    const at = `at_${String(v.attachments.length + 100).padStart(10, "0")}`;
    v = { ...v, attachments: [...v.attachments, attachment({ ...b, id: at, at: T0 })] };
    fake.setItem(v);
    return { status: 200, body: applied(v, [{ "attachment-added": at }]) };
  });
  await ready(page, fake, v, `/items/${ID}`);
  const url = page.url();
  const card = page.getByRole("region", { name: "Attachments" });
  await card.locator("input[type=file]").setInputFiles(FILES);
  await expect(card.getByText("2 files")).toBeVisible();

  for (const f of FILES) {
    const link = card.getByRole("link", { name: f.name });
    await expect(link).toHaveAttribute("download", f.name);
    const href = (await link.getAttribute("href")) as string;
    const res = await page.request.get(href);
    expect(res.headers()["content-disposition"]).toBe("attachment");
    expect(res.headers()["content-type"]).toBe(f.mimeType);
    expect(await res.body()).toEqual(f.buffer);
    const [dl] = await Promise.all([page.waitForEvent("download"), link.click()]);
    expect(dl.suggestedFilename()).toBe(f.name);
    await inert(page, url);
  }
});
