import { crc32, deflateSync } from "node:zlib";
import AxeBuilder from "@axe-core/playwright";
import type { Locator, Page } from "@playwright/test";
import type { ItemView } from "../src/api";
import { attachment, item, post, thread } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const ID = "it_0000000001";
const T0 = 1_795_000_000_000;

function png(w: number, h: number): Buffer {
  const row = Buffer.alloc(1 + w * 3);
  row.fill(120, 1);
  const chunk = (type: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(body));
    return Buffer.concat([len, body, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8;
  ihdr[9] = 2;
  return Buffer.concat([
    Buffer.from("89504e470d0a1a0a", "hex"),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(Buffer.concat(Array.from({ length: h }, () => row)))),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

const LARGE = png(1800, 1200);
const SMALL = png(40, 30);
const PORTRAIT = png(300, 900);
const TALL = png(600, 1800);
const TALL_NAME = "tall.png";
const SECOND = png(300, 200);
const SPOT = { scrim: { x: 2, y: 2 }, scrimOther: { x: 2, y: 60 } } as const;
const CLOSING = [
  { from: "image", to: "scrim", open: true },
  { from: "title", to: "scrim", open: true },
  { from: "scrim", to: "image", open: true },
  { from: "scrim", to: "title", open: true },
  { from: "scrim", to: "scrimOther", open: false },
] as const;

const view = (p: Partial<ItemView> = {}): ItemView => ({ ...item(ID), title: "Files", ...p });
const card = (page: Page) => page.getByRole("region", { name: "Attachments" });
// The zoom control is the image itself: a toggle button whose aria-pressed is the zoomed state.
const zoomCtl = (scope: Page | Locator) => scope.getByRole("button", { name: "Zoom image" });

async function ready(page: Page, fake: Fake, v: ItemView) {
  fake.setItem(v);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${v.id}`);
  await expect.poll(() => fake.streams()).toBe(1);
  await expect(card(page)).toBeVisible();
}

test("image dialog fits 90% of the window, keeps small images at their size, closes on an outside click", async ({
  page,
  fake,
}) => {
  const big = attachment({
    id: "at_0000000011",
    name: "big.png",
    media: "png",
    size: LARGE.length,
  });
  const small = attachment({
    id: "at_0000000012",
    name: "small.png",
    media: "png",
    size: SMALL.length,
    at: T0 + 1,
  });
  fake.addAttachment(ID, big, LARGE);
  fake.addAttachment(ID, small, SMALL);
  await ready(page, fake, view({ attachments: [big, small] }));
  const vp = page.viewportSize();
  if (!vp) throw new Error("no viewport");
  const limitW = vp.width * 0.9;
  const limitH = vp.height * 0.9;

  await card(page).getByRole("button", { name: "big.png" }).click();
  const bigDialog = page.getByRole("dialog", { name: "big.png" });
  const bigImg = bigDialog.getByRole("button", { name: "Zoom image" });
  await expect(bigImg).toHaveJSProperty("complete", true);
  const b = await bigImg.boundingBox();
  if (!b) throw new Error("no image box");
  expect(b.width).toBeLessThanOrEqual(limitW);
  expect(b.height).toBeLessThanOrEqual(limitH);
  expect(
    Math.max(b.width / limitW, b.height / limitH),
    "scaled to fill the window",
  ).toBeGreaterThan(0.75);
  expect(b.width / b.height).toBeCloseTo(1.5, 2);

  await bigImg.click();
  await expect(bigDialog).toBeVisible();
  await page.mouse.click(2, 2);
  await expect(bigDialog).toHaveCount(0);
  await expect(card(page).getByRole("button", { name: "big.png" })).toBeFocused();

  await card(page).getByRole("button", { name: "small.png" }).click();
  const smallImg = page
    .getByRole("dialog", { name: "small.png" })
    .getByRole("button", { name: "Zoom image" });
  await expect(smallImg).toHaveJSProperty("complete", true);
  const s = await smallImg.boundingBox();
  if (!s) throw new Error("no image box");
  expect(s.width).toBeCloseTo(40, 0);
  expect(s.height).toBeCloseTo(30, 0);
});

test("a portrait thumbnail in a thread post is centred in its tile", async ({ page, fake }) => {
  const t = thread({
    posts: [
      post({ id: "po_0000000002", bodyHtml: "<p>Phone shot</p>", images: ["at_0000000021"] }),
    ],
  });
  const shot = attachment({
    id: "at_0000000021",
    name: "phone.png",
    media: "png",
    size: PORTRAIT.length,
    origin: { post: { thread: t.id, post: "po_0000000002" } },
  });
  fake.addAttachment(ID, shot, PORTRAIT);
  await ready(page, fake, view({ threads: [t], attachments: [shot] }));
  await page.goto(`/items/${ID}/threads?thread=${t.id}`);
  const tile = page.locator(".px-post__thumb");
  const img = tile.locator("img");
  await expect(img).toHaveJSProperty("complete", true);
  const [tb, ib] = await Promise.all([tile.boundingBox(), img.boundingBox()]);
  if (!tb || !ib) throw new Error("no tile box");
  expect(ib.x + ib.width / 2).toBeCloseTo(tb.x + tb.width / 2, 0);
});

async function tallInPost(page: Page, fake: Fake, more = false) {
  const t = thread({
    posts: [
      post({
        id: "po_0000000004",
        bodyHtml: "<p>Tall shot</p>",
        images: more ? ["at_0000000041", "at_0000000042"] : ["at_0000000041"],
      }),
    ],
  });
  const tall = attachment({
    id: "at_0000000041",
    name: TALL_NAME,
    media: "png",
    size: TALL.length,
    origin: { post: { thread: t.id, post: "po_0000000004" } },
  });
  fake.addAttachment(ID, tall, TALL);
  const attachments = [tall];
  if (more) {
    const second = attachment({
      id: "at_0000000042",
      name: "second.png",
      media: "png",
      size: SECOND.length,
      origin: { post: { thread: t.id, post: "po_0000000004" } },
    });
    fake.addAttachment(ID, second, SECOND);
    attachments.push(second);
  }
  await ready(page, fake, view({ threads: [t], attachments }));
  await page.goto(`/items/${ID}/threads?thread=${t.id}`);
  const thumb = page.locator(".px-post__thumb").first();
  await expect(thumb.locator("img")).toHaveJSProperty("complete", true);
  return thumb;
}

async function centre(l: Locator) {
  const b = await l.boundingBox();
  if (!b) throw new Error("no box");
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
}

async function spotOf(where: keyof typeof SPOT | "image" | "title", dialog: Locator, img: Locator) {
  if (where === "image") return centre(img);
  if (where === "title") return centre(dialog.getByRole("heading"));
  return SPOT[where];
}

for (const row of CLOSING) {
  test(`closing: press on ${row.from}, release on ${row.to}, zoomed (R4.1-R4.3)`, async ({
    page,
    fake,
  }) => {
    test.skip(phone(page), "desktop only");
    const thumb = await tallInPost(page, fake);
    await thumb.click();
    const dialog = page.getByRole("dialog", { name: TALL_NAME });
    const img = dialog.getByRole("button", { name: "Zoom image" });
    await expect(img).toHaveJSProperty("complete", true);
    await img.click();
    const from = await spotOf(row.from, dialog, img);
    const to = await spotOf(row.to, dialog, img);
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    await page.mouse.move(to.x, to.y, { steps: 10 });
    await page.mouse.up();
    if (row.open) {
      await expect(dialog).toBeVisible();
      await expect(zoomCtl(dialog)).toHaveAttribute("aria-pressed", "true");
    } else {
      await expect(dialog).toHaveCount(0);
    }
  });
}

test("closing: one Escape closes a zoomed image (R4.4)", async ({ page, fake }) => {
  test.skip(phone(page), "desktop only");
  const thumb = await tallInPost(page, fake);
  await thumb.click();
  const dialog = page.getByRole("dialog", { name: TALL_NAME });
  const img = dialog.getByRole("button", { name: "Zoom image" });
  await expect(img).toHaveJSProperty("complete", true);
  await img.click();
  await expect(zoomCtl(dialog)).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
});

test("window 1440 to 320 px: zoomed image, controls and page width hold (R2.9-R2.11, R7.3, R7.4)", async ({
  page,
  fake,
}) => {
  test.skip(phone(page), "desktop only");
  const thumb = await tallInPost(page, fake, true);
  await thumb.click();
  const dialog = page.getByRole("dialog", { name: TALL_NAME });
  const img = dialog.getByRole("button", { name: "Zoom image" });
  await expect(img).toHaveJSProperty("complete", true);
  await img.click();
  const own = await img.evaluate((el) => (el as HTMLImageElement).naturalWidth);
  await page.setViewportSize({ width: 320, height: 700 });
  await expect(dialog).toHaveClass(/px-sheet/);
  await expect(dialog).toBeVisible();
  await expect(zoomCtl(dialog)).toHaveAttribute("aria-pressed", "true");
  await expect.poll(async () => (await img.boundingBox())?.width ?? 0).toBeCloseTo(own, 0);
  const rects: { x: number; y: number; width: number; height: number }[] = [];
  for (const b of await dialog.locator("button").all()) {
    const r = await b.boundingBox();
    if (!r) throw new Error("no control box");
    rects.push(r);
  }
  expect(rects.length).toBeGreaterThanOrEqual(2);
  rects.forEach((r, i) => {
    expect(r.width, `control ${i} width`).toBeGreaterThanOrEqual(44);
    expect(r.height, `control ${i} height`).toBeGreaterThanOrEqual(44);
    expect(r.x, `control ${i} left`).toBeGreaterThanOrEqual(0);
    expect(r.y, `control ${i} top`).toBeGreaterThanOrEqual(0);
    expect(r.x + r.width, `control ${i} right`).toBeLessThanOrEqual(320);
    expect(r.y + r.height, `control ${i} bottom`).toBeLessThanOrEqual(700);
  });
  for (let i = 0; i < rects.length; i++) {
    for (let j = i + 1; j < rects.length; j++) {
      const a = rects[i];
      const c = rects[j];
      expect(
        a.x + a.width <= c.x ||
          c.x + c.width <= a.x ||
          a.y + a.height <= c.y ||
          c.y + c.height <= a.y,
        `controls ${i} and ${j} overlap`,
      ).toBe(true);
    }
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  const modal = page.getByRole("dialog");
  await expect(dialog.getByText("1 of 2", { exact: true })).toBeVisible();
  await modal.getByRole("button", { name: "Next image" }).click();
  await expect(modal.getByText("2 of 2", { exact: true })).toBeVisible();
  await modal.getByRole("button", { name: "Previous image" }).click();
  await expect(modal.getByText("1 of 2", { exact: true })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(thumb).toBeFocused();
});

const phone = (page: Page) => (page.viewportSize()?.width ?? 1440) < 640;

test("zoom: a click or tap keeps the point under the pointer and shows Zoom out (R2.1, R2.3, R2.8)", async ({
  page,
  fake,
}) => {
  const thumb = await tallInPost(page, fake);
  await thumb.click();
  const dialog = page.getByRole("dialog", { name: TALL_NAME });
  const img = dialog.getByRole("button", { name: "Zoom image" });
  await expect(img).toHaveJSProperty("complete", true);
  const b0 = await img.boundingBox();
  if (!b0) throw new Error("no image box");
  const at = { x: b0.x + b0.width * 0.3, y: b0.y + b0.height * 0.2 };
  await expect(img).toHaveCSS("cursor", "zoom-in");
  if (phone(page)) await page.touchscreen.tap(at.x, at.y);
  else await page.mouse.click(at.x, at.y);
  await expect(zoomCtl(dialog)).toHaveAttribute("aria-pressed", "true");
  await expect(img).toHaveCSS("cursor", "zoom-out");
  const own = await img.evaluate((el) => (el as HTMLImageElement).naturalWidth);
  const b1 = await img.boundingBox();
  if (!b1) throw new Error("no image box");
  expect(b1.width).toBeCloseTo(own, 0);
  expect((at.y - b1.y) / b1.height).toBeCloseTo((at.y - b0.y) / b0.height, 2);
  // Desktop fits the width, so only the phone project has a horizontal spot to keep.
  if (phone(page)) expect((at.x - b1.x) / b1.width).toBeCloseTo((at.x - b0.x) / b0.width, 2);
  if (phone(page)) await page.touchscreen.tap(at.x, at.y);
  else await page.mouse.click(at.x, at.y);
  await expect(zoomCtl(dialog)).toHaveAttribute("aria-pressed", "false");
  await expect.poll(async () => (await img.boundingBox())?.width ?? 0).toBeCloseTo(b0.width, 0);
});

test("zoom: drag, wheel and arrow keys move a zoomed image, the page behind stays (R3.1-R3.4)", async ({
  page,
  fake,
}) => {
  test.skip(phone(page), "mouse and keyboard input");
  const thumb = await tallInPost(page, fake);
  await thumb.click();
  const dialog = page.getByRole("dialog", { name: TALL_NAME });
  const img = dialog.getByRole("button", { name: "Zoom image" });
  const area = dialog.locator(".px-imgview");
  await expect(img).toHaveJSProperty("complete", true);
  const ar = await area.boundingBox();
  if (!ar) throw new Error("no area box");
  const c = { x: ar.x + ar.width / 2, y: ar.y + ar.height / 2 };
  const b0 = await img.boundingBox();
  if (!b0) throw new Error("no image box");
  await page.mouse.click(c.x, c.y);
  await expect(zoomCtl(dialog)).toHaveAttribute("aria-pressed", "true");
  const top = async () => (await img.boundingBox())?.y ?? Number.NaN;

  const y1 = await top();
  await page.mouse.move(c.x, c.y);
  await page.mouse.down();
  await page.mouse.move(c.x, c.y - 150, { steps: 5 });
  await page.mouse.up();
  await expect.poll(top).toBeCloseTo(y1 - 150, 0);
  await expect(zoomCtl(dialog)).toHaveAttribute("aria-pressed", "true");

  const y2 = await top();
  await page.mouse.move(c.x, c.y);
  await page.mouse.wheel(0, 300);
  await expect.poll(top).toBeCloseTo(y2 - 300, 0);

  const scrollY = await page.evaluate(() => window.scrollY);
  await page.mouse.wheel(0, 5000);
  // Wheel scrolling is smooth: wait until the image area is at its bottom edge.
  await expect
    .poll(() => area.evaluate((el) => el.scrollHeight - el.clientHeight - el.scrollTop < 1))
    .toBe(true);
  expect(await page.evaluate(() => window.scrollY)).toBe(scrollY);

  // Page must have room to scroll, else the check proves nothing.
  expect(
    await page.evaluate(() => document.documentElement.scrollHeight - innerHeight - window.scrollY),
  ).toBeGreaterThan(0);
  await area.evaluate((el) => {
    el.dataset.wheels = "0";
    el.addEventListener(
      "wheel",
      () => {
        el.dataset.wheels = String(Number(el.dataset.wheels) + 1);
      },
      { passive: true },
    );
  });
  await page.mouse.wheel(0, 5000);
  await expect.poll(() => area.getAttribute("data-wheels")).toBe("1");
  // Two frames give a page scroll time to land.
  await page.evaluate(
    () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))),
  );
  expect(await page.evaluate(() => window.scrollY)).toBe(scrollY);

  const y3 = await top();
  await area.focus();
  await page.keyboard.press("ArrowUp");
  await expect.poll(top).toBeGreaterThan(y3);

  const own = await img.evaluate((el) => (el as HTMLImageElement).naturalWidth);
  const width = async () => (await img.boundingBox())?.width ?? Number.NaN;
  await page.keyboard.down("Control");
  for (let i = 0; i < 40; i++) await page.mouse.wheel(0, -100);
  await expect.poll(width).toBeCloseTo(own * 2, 0);
  for (let i = 0; i < 80; i++) await page.mouse.wheel(0, 100);
  await expect.poll(width).toBeCloseTo(b0.width, 0);
  await page.keyboard.up("Control");
  await expect(zoomCtl(dialog)).toHaveAttribute("aria-pressed", "false");
});

test("zoom: a pinch on a phone grows the image up to 2 x own size, page zoom stays 1 (R2.4, R2.5, R2.6)", async ({
  page,
  fake,
}) => {
  test.skip(!phone(page), "touch pinch");
  const thumb = await tallInPost(page, fake);
  await thumb.click();
  const dialog = page.getByRole("dialog", { name: TALL_NAME });
  const img = dialog.getByRole("button", { name: "Zoom image" });
  await expect(img).toHaveJSProperty("complete", true);
  const own = await img.evaluate((el) => (el as HTMLImageElement).naturalWidth);
  const area = await dialog.locator(".px-imgview").boundingBox();
  if (!area) throw new Error("no area box");
  const cx = area.x + area.width / 2;
  const cy = area.y + area.height / 2;
  const cdp = await page.context().newCDPSession(page);
  const touch = (type: "touchCancel" | "touchEnd" | "touchMove" | "touchStart", d: number) =>
    cdp.send("Input.dispatchTouchEvent", {
      type,
      touchPoints:
        type === "touchEnd"
          ? []
          : [
              { x: cx - d, y: cy, id: 1 },
              { x: cx + d, y: cy, id: 2 },
            ],
    });
  await touch("touchStart", 20);
  for (const d of [60, 100, 140, 180, 220]) await touch("touchMove", d);
  await touch("touchEnd", 0);
  await expect.poll(async () => (await img.boundingBox())?.width ?? 0).toBeCloseTo(own * 2, 0);
  expect(await page.evaluate(() => window.visualViewport?.scale)).toBe(1);
});

test("several images: Previous, Next and position keep zoom and spot for the same width, wrap both ways, announce (R4.5, R5.1-R5.10, R6.2, R6.5, R6.6)", async ({
  page,
  fake,
}) => {
  const t = thread({
    posts: [
      post({
        id: "po_0000000005",
        bodyHtml: "<p>Layouts</p>",
        images: [
          "at_0000000051",
          "at_0000000052",
          "at_0000000053",
          "at_0000000054",
          "at_0000000055",
        ],
      }),
    ],
  });
  const origin = { post: { thread: t.id, post: "po_0000000005" } };
  const A = png(1800, 3000);
  const NOTE = Buffer.from("# Notes");
  const B = png(1800, 1000);
  const C = png(900, 1200);
  const BROKEN = Buffer.from("not a png");
  const attA = attachment({
    id: "at_0000000051",
    name: "direction-A.png",
    media: "png",
    size: A.length,
    origin,
  });
  const note = attachment({
    id: "at_0000000052",
    name: "notes.md",
    media: "markdown",
    size: NOTE.length,
    origin,
  });
  const attB = attachment({
    id: "at_0000000053",
    name: "direction-B.png",
    media: "png",
    size: B.length,
    origin,
  });
  const attC = attachment({
    id: "at_0000000054",
    name: "wide.png",
    media: "png",
    size: C.length,
    origin,
  });
  const broken = attachment({
    id: "at_0000000055",
    name: "broken.png",
    media: "png",
    size: BROKEN.length,
    origin,
  });
  fake.addAttachment(ID, attA, A);
  fake.addAttachment(ID, note, NOTE);
  fake.addAttachment(ID, attB, B);
  fake.addAttachment(ID, attC, C);
  fake.addAttachment(ID, broken, BROKEN);
  await ready(page, fake, view({ threads: [t], attachments: [attA, note, attB, attC, broken] }));
  await page.goto(`/items/${ID}/threads?thread=${t.id}`);

  const thumbs = page.locator(".px-post__thumb");
  await expect(thumbs).toHaveCount(4);
  const modal = page.getByRole("dialog");
  const area = modal.locator(".px-imgview");
  const next = modal.getByRole("button", { name: "Next image" });
  const prev = modal.getByRole("button", { name: "Previous image" });
  const zoom = modal.getByRole("button", { name: "Zoom image" });
  const width = async (l: Locator) => (await l.boundingBox())?.width ?? Number.NaN;
  const bottomGap = async (img: Locator) => {
    const i = await img.boundingBox();
    const r = await area.boundingBox();
    if (!i || !r) throw new Error("no box");
    return Math.abs(r.y + r.height - (i.y + i.height));
  };

  await thumbs.first().click();
  await expect(modal).toHaveAccessibleName("direction-A.png");
  await expect(modal.getByRole("button", { name: "Zoom image" })).toBeVisible();
  await expect(modal.getByText("1 of 4", { exact: true })).toBeVisible();
  await expect(modal.getByRole("status")).toHaveText("");
  await zoom.click();
  await expect(zoom).toHaveAttribute("aria-pressed", "true");
  await area.evaluate((el) => {
    el.scrollLeft = 300;
    el.scrollTop = 1500;
  });
  await expect.poll(() => area.evaluate((el) => el.scrollTop)).toBe(1500);

  await next.click();
  const imgB = modal.getByRole("button", { name: "Zoom image" });
  await expect(modal).toHaveAccessibleName("direction-B.png");
  await expect(imgB).toBeVisible();
  await expect(modal.getByText("2 of 4", { exact: true })).toBeVisible();
  await expect(modal.getByRole("status")).toHaveText("direction-B.png, 2 of 4");
  await expect(next).toBeFocused();
  await expect(zoom).toHaveAttribute("aria-pressed", "true");
  await expect.poll(() => width(imgB)).toBeCloseTo(1800, 0);
  await expect.poll(() => area.evaluate((el) => el.scrollLeft)).toBeCloseTo(300, 0);
  await expect.poll(() => bottomGap(imgB)).toBeLessThan(1);
  const limited = await area.evaluate((el) => el.scrollTop);
  expect(limited).toBeLessThan(1500);

  await expect(area).toHaveAttribute("tabindex", "0");
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Shift+Tab");
  await expect(area).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(next).toBeFocused();

  await prev.click();
  const imgA = modal.getByRole("button", { name: "Zoom image" });
  await expect(modal).toHaveAccessibleName("direction-A.png");
  await expect(modal.getByRole("status")).toHaveText("direction-A.png, 1 of 4");
  await expect.poll(() => width(imgA)).toBeCloseTo(1800, 0);
  await expect.poll(() => area.evaluate((el) => el.scrollLeft)).toBeCloseTo(300, 0);
  await expect.poll(() => area.evaluate((el) => el.scrollTop)).toBeCloseTo(limited, 0);

  await next.click();
  await expect(modal).toHaveAccessibleName("direction-B.png");
  await next.click();
  const imgC = modal.getByRole("button", { name: "Zoom image" });
  await expect(modal).toHaveAccessibleName("wide.png");
  await expect(imgC).toBeVisible();
  await expect(modal.getByRole("status")).toHaveText("wide.png, 3 of 4");
  await expect(zoom).toHaveAttribute("aria-pressed", "false");
  const [c, r] = await Promise.all([imgC.boundingBox(), area.boundingBox()]);
  if (!c || !r) throw new Error("no box");
  expect(c.width).toBeLessThanOrEqual(r.width + 1);
  expect(c.height).toBeLessThanOrEqual(r.height + 1);
  expect(c.width / c.height).toBeCloseTo(0.75, 2);

  await next.click();
  await expect(modal).toHaveAccessibleName("broken.png");
  await expect(modal.getByRole("alert")).toHaveText("Couldn't load this image.");
  await expect(zoom).toHaveCount(0);
  await expect(modal.getByRole("status")).toHaveText("broken.png, 4 of 4");
  await expect(next).toBeFocused();

  await next.click();
  await expect(modal).toHaveAccessibleName("direction-A.png");
  await expect(modal.getByRole("button", { name: "Zoom image" })).toBeVisible();
  await expect(modal.getByRole("status")).toHaveText("direction-A.png, 1 of 4");
  await expect(zoom).toHaveAttribute("aria-pressed", "false");

  await prev.click();
  await expect(modal).toHaveAccessibleName("broken.png");
  await expect(modal.getByRole("status")).toHaveText("broken.png, 4 of 4");
  await expect(prev).toBeFocused();

  await page.keyboard.press("Escape");
  await expect(modal).toHaveCount(0);
  await expect(thumbs.first()).toBeFocused();
});

test("another modal over an open image: the image closes, focus goes into that modal, the page is not inert (R4.5, R6.1)", async ({
  page,
  fake,
  isMobile,
}) => {
  const t = thread({
    posts: [
      post({
        id: "po_0000000004",
        bodyHtml: "<p>Tall shot</p>",
        images: ["at_0000000041"],
      }),
    ],
  });
  const tall = attachment({
    id: "at_0000000041",
    name: TALL_NAME,
    media: "png",
    size: TALL.length,
    origin: { post: { thread: t.id, post: "po_0000000004" } },
  });
  fake.addAttachment(ID, tall, TALL);
  await ready(page, fake, view({ threads: [t], attachments: [tall] }));
  await page.goto(`/items/${ID}/threads?thread=${t.id}`);
  await page.getByRole("link", { name: "Overview" }).click();
  await page.goBack();
  const thumb = page.locator(".px-post__thumb").first();
  await expect(thumb.locator("img")).toHaveJSProperty("complete", true);
  const reply = page.getByLabel("Reply", { exact: true });
  await reply.click();
  await expect(page.locator(".px-ed")).toBeVisible();
  await reply.pressSequentially("Unsent draft");
  const dialog = page.getByRole("dialog", { name: TALL_NAME });
  await thumb.click();
  await expect(dialog).toBeVisible();

  await page.goForward();
  const discard = page.getByRole("dialog", { name: "Discard changes?" });
  await expect(discard).toBeVisible();
  await expect(dialog).toHaveCount(0);
  const keep = discard.getByRole("button", { name: "Keep editing" });
  await expect(keep).toBeFocused();
  if (isMobile) await keep.tap();
  else await keep.click();
  await expect(discard).toHaveCount(0);
  await expect(reply).toHaveValue("Unsent draft");
  await expect(thumb).toBeFocused();
  await expect(page.locator("[inert]")).toHaveCount(0);

  await thumb.click();
  await expect(dialog).toBeVisible();
  fake.endSessions();
  const ended = page.getByRole("dialog", { name: "Your session ended" });
  await expect(ended).toBeVisible();
  await expect(dialog).toHaveCount(0);
  await expect(ended.getByRole("button", { name: "Copy pernix open" })).toBeFocused();
  const close = ended.getByRole("button", { name: "Close" });
  if (isMobile) await close.tap();
  else await close.click();
  await expect(ended).toHaveCount(0);
  await expect(thumb).toBeFocused();
  await expect(page.locator("[inert]")).toHaveCount(0);
});

type Shot = { name: string; bytes: Buffer };
const shot = (name: string, w = 40, h = 30): Shot => ({ name, bytes: png(w, h) });

/** One post with these images; returns the first thumbnail. */
async function postOf(page: Page, fake: Fake, shots: Shot[]) {
  const t = thread({
    posts: [
      post({
        id: "po_0000000006",
        bodyHtml: "<p>Set</p>",
        images: shots.map((_, i) => `at_000000006${i}`),
      }),
    ],
  });
  const origin = { post: { thread: t.id, post: "po_0000000006" } };
  const atts = shots.map((s, i) =>
    attachment({
      id: `at_000000006${i}`,
      name: s.name,
      media: "png",
      size: s.bytes.length,
      origin,
    }),
  );
  shots.forEach((s, i) => {
    fake.addAttachment(ID, atts[i], s.bytes);
  });
  await ready(page, fake, view({ threads: [t], attachments: atts }));
  await page.goto(`/items/${ID}/threads?thread=${t.id}`);
  const thumb = page.locator(".px-post__thumb").first();
  await expect(thumb.locator("img")).toHaveJSProperty("complete", true);
  return thumb;
}

test("arrow keys: Left and Right show the previous and next image, wrap and announce; modifiers do nothing (R1)", async ({
  page,
  fake,
}) => {
  const thumb = await postOf(page, fake, [shot("a.png"), shot("b.png"), shot("c.png")]);
  await thumb.click();
  const modal = page.getByRole("dialog", { name: "a.png" });
  await expect(modal.getByText("1 of 3", { exact: true })).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("dialog")).toHaveAccessibleName("b.png");
  await expect(page.getByRole("dialog").getByRole("status")).toHaveText("b.png, 2 of 3");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("ArrowLeft");
  await expect(page.getByRole("dialog")).toHaveAccessibleName("c.png");
  await expect(page.getByRole("dialog").getByRole("status")).toHaveText("c.png, 3 of 3");
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("dialog")).toHaveAccessibleName("a.png");
  await expect(page.getByRole("dialog").getByRole("status")).toHaveText("a.png, 1 of 3");
  for (const key of ["Shift+ArrowRight", "Alt+ArrowRight", "Control+ArrowLeft", "Meta+ArrowLeft"]) {
    await page.keyboard.press(key);
  }
  await expect(page.getByRole("dialog").getByRole("status")).toHaveText("a.png, 1 of 3");
  await expect(page.getByRole("dialog")).toHaveAccessibleName("a.png");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(thumb).toBeFocused();
});

test("arrow keys work after a click on Next and on the image, without a Tab (R3)", async ({
  page,
  fake,
}) => {
  const thumb = await postOf(page, fake, [shot("a.png"), shot("b.png"), shot("c.png")]);
  await thumb.click();
  const modal = page.getByRole("dialog");
  await modal.getByRole("button", { name: "Next image" }).click();
  await expect(modal.getByRole("status")).toHaveText("b.png, 2 of 3");
  await page.keyboard.press("ArrowRight");
  await expect(modal.getByRole("status")).toHaveText("c.png, 3 of 3");
  await zoomCtl(modal).click();
  await expect(zoomCtl(modal)).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("ArrowLeft");
  await expect(modal.getByRole("status")).toHaveText("b.png, 2 of 3");
});

test("zoomed image larger than its area: arrows scroll it; after zoom out they change the image (R2)", async ({
  page,
  fake,
}) => {
  const thumb = await postOf(page, fake, [shot("tall.png", 600, 1800), shot("b.png")]);
  await thumb.click();
  const modal = page.getByRole("dialog");
  const area = modal.locator(".px-imgview");
  await zoomCtl(modal).click();
  await expect(zoomCtl(modal)).toHaveAttribute("aria-pressed", "true");
  await area.focus();
  await page.keyboard.press("ArrowDown");
  await expect.poll(() => area.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
  await expect(modal.getByText("1 of 2", { exact: true })).toBeVisible();
  await zoomCtl(modal).click();
  await expect(zoomCtl(modal)).toHaveAttribute("aria-pressed", "false");
  await page.keyboard.press("ArrowRight");
  await expect(modal.getByRole("status")).toHaveText("b.png, 2 of 2");
});

test("the image is a zoom control: Enter and Space zoom in and out, focus stays, focus mark shows (R5)", async ({
  page,
  fake,
}) => {
  const thumb = await postOf(page, fake, [shot("a.png", 300, 900), shot("b.png")]);
  await thumb.click();
  const modal = page.getByRole("dialog");
  const zoom = zoomCtl(modal);
  await zoom.focus();
  await page.keyboard.press("Enter");
  await expect(zoom).toHaveAttribute("aria-pressed", "true");
  await expect(zoom).toBeFocused();
  await expect(modal.locator(".px-imgview")).toHaveCSS("outline-style", "solid");
  await page.keyboard.press(" ");
  await expect(zoom).toHaveAttribute("aria-pressed", "false");
  await expect(zoom).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(zoom).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press(" ");
  await expect(zoom).toHaveAttribute("aria-pressed", "false");
  await page.keyboard.press("ArrowRight");
  await expect(modal.getByRole("status")).toHaveText("b.png, 2 of 2");
  await expect(zoomCtl(modal)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(zoomCtl(modal)).toHaveAttribute("aria-pressed", "true");
});

/** Per edge, the pixels within 4 px of it that differ between two PNG screenshots. */
async function edgeDiff(page: Page, a: Buffer, b: Buffer) {
  return page.evaluate(
    async ([x, y]: [number[], number[]]) => {
      // A bitmap from a blob, not an img: the page's img-src policy blocks data: URLs.
      const load = (bytes: number[]) =>
        createImageBitmap(new Blob([new Uint8Array(bytes)], { type: "image/png" }));
      const [ia, ib] = [await load(x), await load(y)];
      const c = document.createElement("canvas");
      c.width = ia.width;
      c.height = ia.height;
      const g = c.getContext("2d", { willReadFrequently: true });
      if (!g) throw new Error("no 2d context");
      const pixels = (i: ImageBitmap) => {
        g.clearRect(0, 0, c.width, c.height);
        g.drawImage(i, 0, 0);
        return g.getImageData(0, 0, c.width, c.height).data;
      };
      const [da, db] = [pixels(ia), pixels(ib)];
      const out = { top: 0, bottom: 0, left: 0, right: 0 };
      for (let py = 0; py < c.height; py++) {
        for (let px = 0; px < c.width; px++) {
          const k = (py * c.width + px) * 4;
          if (da[k] === db[k] && da[k + 1] === db[k + 1] && da[k + 2] === db[k + 2]) continue;
          if (py < 4) out.top++;
          if (py >= c.height - 4) out.bottom++;
          if (px < 4) out.left++;
          if (px >= c.width - 4) out.right++;
        }
      }
      return out;
    },
    [Array.from(a), Array.from(b)] as [number[], number[]],
  );
}

for (const scheme of ["light", "dark"] as const) {
  for (const [label, zoomIn, first] of [
    ["wide image", false, shot("wide.png", 2400, 400)],
    ["zoomed image larger than its area", true, shot("tall.png", 600, 1800)],
  ] as const) {
    test(`focus mark: ${label}, ${scheme}, is drawn on all four edges of the area (R5)`, async ({
      page,
      fake,
    }) => {
      await page.emulateMedia({ colorScheme: scheme });
      const thumb = await postOf(page, fake, [first, shot("b.png")]);
      await thumb.click();
      const modal = page.getByRole("dialog");
      const zoom = zoomCtl(modal);
      const area = modal.locator(".px-imgview");
      // A keypress first: focus-visible follows keyboard use, not a script's focus after a click.
      await zoom.focus();
      await expect(zoom).toBeFocused();
      await page.keyboard.press("Shift");
      if (zoomIn) await page.keyboard.press("Enter");
      await expect(zoom).toHaveAttribute("aria-pressed", String(zoomIn));
      const on = await area.screenshot();
      await zoom.evaluate((el) => (el as HTMLElement).blur());
      await expect(zoom).not.toBeFocused();
      const off = await area.screenshot();
      const diff = await edgeDiff(page, on, off);
      for (const edge of ["top", "bottom", "left", "right"] as const) {
        expect(diff[edge], `focus mark on the ${edge} edge`).toBeGreaterThan(0);
      }
    });
  }
}

test("a failed image shows its message; arrows move on from it (R7)", async ({ page, fake }) => {
  const thumb = await postOf(page, fake, [
    shot("a.png"),
    { name: "broken.png", bytes: Buffer.from("not a png") },
    shot("c.png"),
  ]);
  await thumb.click();
  const modal = page.getByRole("dialog");
  await expect(modal.getByText("1 of 3", { exact: true })).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await expect(modal.getByRole("alert")).toHaveText("Couldn't load this image.");
  await expect(modal.getByRole("status")).toHaveText("broken.png, 2 of 3");
  await expect(zoomCtl(modal)).toHaveCount(0);
  await page.keyboard.press("ArrowRight");
  await expect(modal.getByRole("status")).toHaveText("c.png, 3 of 3");
  await page.keyboard.press("ArrowLeft");
  await expect(modal.getByRole("alert")).toHaveText("Couldn't load this image.");
  await expect(modal.getByRole("status")).toHaveText("broken.png, 2 of 3");
  await page.keyboard.press("ArrowLeft");
  await expect(modal.getByRole("status")).toHaveText("a.png, 1 of 3");
});

/** Focus is inside the open dialog, never on the body. */
const focusIn = (modal: Locator) =>
  expect.poll(() => modal.evaluate((m) => m.contains(document.activeElement))).toBe(true);

test("image focused: a step onto a failed image keeps focus in the dialog, the next image takes it back (R7, R5)", async ({
  page,
  fake,
}) => {
  const thumb = await postOf(page, fake, [
    shot("a.png"),
    { name: "broken.png", bytes: Buffer.from("not a png") },
    { name: "broken2.png", bytes: Buffer.from("not a png either") },
    shot("d.png"),
  ]);
  await thumb.click();
  const modal = page.getByRole("dialog");
  await zoomCtl(modal).focus();
  await expect(zoomCtl(modal)).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(modal.getByRole("status")).toHaveText("broken.png, 2 of 4");
  await expect(modal.getByRole("alert")).toBeVisible();
  await focusIn(modal);
  await page.keyboard.press("ArrowRight");
  await expect(modal.getByRole("status")).toHaveText("broken2.png, 3 of 4");
  await expect(modal.getByRole("alert")).toBeVisible();
  await focusIn(modal);
  await page.keyboard.press("ArrowRight");
  await expect(modal.getByRole("status")).toHaveText("d.png, 4 of 4");
  await expect(zoomCtl(modal)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(zoomCtl(modal)).toHaveAttribute("aria-pressed", "true");
});

test("image focused: an arrow pressed again before the image has loaded keeps focus in the dialog (R5)", async ({
  page,
  fake,
}) => {
  const thumb = await postOf(page, fake, [shot("a.png"), shot("b.png"), shot("c.png")]);
  let release = () => {};
  const held = new Promise<void>((r) => {
    release = r;
  });
  // b.png is held unloaded until the step past it.
  await page.route("**/at_0000000061**", async (r) => {
    await held;
    await r.continue();
  });
  await thumb.click();
  const modal = page.getByRole("dialog");
  await zoomCtl(modal).focus();
  await expect(zoomCtl(modal)).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(modal.getByRole("status")).toHaveText("b.png, 2 of 3");
  await focusIn(modal);
  await page.keyboard.press("ArrowRight");
  await expect(modal.getByRole("status")).toHaveText("c.png, 3 of 3");
  release();
  await expect(zoomCtl(modal)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(zoomCtl(modal)).toHaveAttribute("aria-pressed", "true");
});

test("one image: no footer, no Zoom in or Zoom out button, arrows do nothing (R1, R4, R6)", async ({
  page,
  fake,
}) => {
  const thumb = await postOf(page, fake, [shot("solo.png", 300, 200)]);
  await thumb.click();
  const modal = page.getByRole("dialog", { name: "solo.png" });
  await expect(zoomCtl(modal)).toBeVisible();
  await expect(modal.getByRole("button", { name: "Zoom in" })).toHaveCount(0);
  await expect(modal.getByRole("button", { name: "Zoom out" })).toHaveCount(0);
  await expect(modal.locator(".px-dialog__foot, .px-sheet__foot")).toHaveCount(0);
  await expect(modal.locator(".px-imgview__bar")).toHaveCount(0);
  await page.keyboard.press("ArrowRight");
  await expect(modal).toHaveAccessibleName("solo.png");
  await expect(modal.getByRole("status")).toHaveCount(0);
});

test("several images: the footer is centred with Previous, the count and Next (R6)", async ({
  page,
  fake,
}) => {
  const thumb = await postOf(page, fake, [shot("a.png"), shot("b.png")]);
  await thumb.click();
  const modal = page.getByRole("dialog");
  await expect(modal.getByText("1 of 2", { exact: true })).toBeVisible();
  const [d, p, n] = await Promise.all([
    modal.boundingBox(),
    modal.getByRole("button", { name: "Previous image" }).boundingBox(),
    modal.getByRole("button", { name: "Next image" }).boundingBox(),
  ]);
  if (!d || !p || !n) throw new Error("no box");
  expect(Math.abs((p.x + n.x + n.width) / 2 - (d.x + d.width / 2))).toBeLessThan(2);
});

test("keys do nothing once the dialog closes (R3)", async ({ page, fake }) => {
  const thumb = await postOf(page, fake, [shot("a.png"), shot("b.png")]);
  await thumb.click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(thumb).toBeFocused();
});

for (const scheme of ["light", "dark"] as const) {
  for (const [label, shots] of [
    ["several images", [shot("a.png", 300, 200), shot("b.png", 300, 200)]],
    ["one image", [shot("solo.png", 300, 200)]],
  ] as const) {
    test(`axe: image dialog, ${label}, ${scheme} has no WCAG 2.1 A/AA violations`, async ({
      page,
      fake,
    }) => {
      await page.emulateMedia({ colorScheme: scheme });
      const thumb = await postOf(page, fake, [...shots]);
      await thumb.click();
      await expect(
        page.getByRole("dialog").getByRole("button", { name: "Zoom image" }),
      ).toBeVisible();
      const builder = new AxeBuilder({ page });
      const { violations } = await (scheme === "light"
        ? builder.withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
        : builder.withRules(["color-contrast"])
      ).analyze();
      expect(
        violations.map((v) => ({ id: v.id, nodes: v.nodes.map((n) => n.target.join(" ")) })),
      ).toEqual([]);
    });
  }
}

// One finger, by CDP touch events, from (x, y) by (dx, dy) in ten moves.
async function flick(page: Page, x: number, y: number, dx: number, dy: number) {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Input.dispatchTouchEvent", {
    type: "touchStart",
    touchPoints: [{ x, y, id: 1 }],
  });
  for (let i = 1; i <= 10; i++) {
    await cdp.send("Input.dispatchTouchEvent", {
      type: "touchMove",
      touchPoints: [{ x: x + (dx * i) / 10, y: y + (dy * i) / 10, id: 1 }],
    });
  }
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
}

async function centreOf(l: Locator) {
  const b = await l.boundingBox();
  if (!b) throw new Error("no box");
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
}

test("phone: a finger move on the open picture or its sheet leaves the page behind where it was", async ({
  page,
  fake,
}) => {
  test.skip(!phone(page), "touch scroll");
  const t = thread({
    posts: [
      post({ id: "po_0000000004", bodyHtml: "<p>Tall shot</p>", images: ["at_0000000041"] }),
      ...Array.from({ length: 40 }, (_, i) =>
        post({
          id: `po_00000001${String(i).padStart(2, "0")}`,
          bodyHtml: `<p>Filler paragraph ${i}.</p>`,
          at: T0 + i + 1,
        }),
      ),
    ],
  });
  const tall = attachment({
    id: "at_0000000041",
    name: TALL_NAME,
    media: "png",
    size: TALL.length,
    origin: { post: { thread: t.id, post: "po_0000000004" } },
  });
  fake.addAttachment(ID, tall, TALL);
  await ready(page, fake, view({ threads: [t], attachments: [tall] }));
  await page.goto(`/items/${ID}/threads?thread=${t.id}`);
  const thumb = page.locator(".px-post__thumb").first();
  await expect(thumb.locator("img")).toHaveJSProperty("complete", true);
  await page.evaluate(() => window.scrollTo(0, 100));
  const before = await page.evaluate(() => window.scrollY);

  await thumb.click();
  const dialog = page.getByRole("dialog", { name: TALL_NAME });
  await expect(dialog).toBeVisible();
  const picture = await centreOf(dialog.locator(".px-imgview"));
  const head = await centreOf(dialog.locator(".px-sheet__head"));
  await flick(page, 200, 40, 0, -200);
  await flick(page, picture.x, picture.y, 0, -150);
  await flick(page, head.x, head.y, 0, 150);
  expect(await page.evaluate(() => window.scrollY)).toBe(before);

  // A first move leaning sideways (dx 2, dy 1), then vertical: a short sheet stops it, a long body scrolls.
  // Page events: CDP input drops moves inside Chromium's touch slop, so the 2 px move would never arrive.
  const lean = () =>
    page.evaluate(({ x, y }) => {
      const el = document.elementFromPoint(x, y) as Element;
      const at = (dx: number, dy: number) => [
        new Touch({ identifier: 1, target: el, clientX: x + dx, clientY: y + dy }),
      ];
      const fire = (type: string, dx: number, dy: number) => {
        const touches = type === "touchend" ? [] : at(dx, dy);
        const e = new TouchEvent(type, {
          bubbles: true,
          cancelable: true,
          touches,
          changedTouches: at(dx, dy),
        });
        el.dispatchEvent(e);
        return e.defaultPrevented;
      };
      fire("touchstart", 0, 0);
      const stopped = [fire("touchmove", 2, -1)];
      for (let i = 1; i <= 10; i++) stopped.push(fire("touchmove", 2, -1 - 15 * i));
      fire("touchend", 2, -151);
      return stopped;
    }, picture);
  expect(await lean()).toEqual(Array(11).fill(true));
  const body = dialog.locator(".px-sheet__body");
  await body.evaluate((el) => {
    const tall = document.createElement("div");
    tall.style.minHeight = "3000px";
    el.append(tall);
  });
  expect(await lean()).toEqual(Array(11).fill(false));
  await flick(page, picture.x, picture.y, 0, -150);
  expect(await body.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
  expect(await page.evaluate(() => window.scrollY)).toBe(before);
  await body.evaluate((el) => {
    el.lastElementChild?.remove();
  });

  const cdp = await page.context().newCDPSession(page);
  // Two fingers down, one lifted: the finger left on the picture must not scroll the page behind.
  await cdp.send("Input.dispatchTouchEvent", {
    type: "touchStart",
    touchPoints: [
      { x: picture.x - 20, y: picture.y, id: 1 },
      { x: picture.x + 20, y: picture.y, id: 2 },
    ],
  });
  await cdp.send("Input.dispatchTouchEvent", {
    type: "touchEnd",
    touchPoints: [{ x: picture.x + 20, y: picture.y, id: 2 }],
  });
  for (let i = 1; i <= 10; i++) {
    await cdp.send("Input.dispatchTouchEvent", {
      type: "touchMove",
      touchPoints: [{ x: picture.x - 20, y: picture.y + (150 * i) / 10, id: 1 }],
    });
  }
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  expect(await page.evaluate(() => window.scrollY)).toBe(before);

  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  expect(await page.evaluate(() => window.scrollY)).toBe(before);
});

test("phone: a swipe left or right shows the next or previous picture; a vertical move, a zoomed overflowing picture and a single picture do nothing", async ({
  page,
  fake,
}) => {
  test.skip(!phone(page), "touch swipe");
  const thumb = await tallInPost(page, fake, true);
  await thumb.click();
  const dialog = page.getByRole("dialog", { name: TALL_NAME });
  await expect(dialog).toBeVisible();
  const picture = await centreOf(dialog.locator(".px-imgview"));

  await flick(page, picture.x, picture.y, -150, 0);
  await expect(page.getByRole("dialog", { name: "second.png" })).toBeVisible();
  await expect(page.getByRole("dialog").getByRole("status")).toHaveText("second.png, 2 of 2");
  await flick(page, picture.x, picture.y, 150, 0);
  await expect(page.getByRole("dialog", { name: TALL_NAME })).toBeVisible();
  await expect(page.getByRole("dialog").getByRole("status")).toHaveText("tall.png, 1 of 2");

  await flick(page, picture.x, picture.y, -20, -150);
  await expect(page.getByRole("dialog", { name: TALL_NAME })).toBeVisible();
  await expect(page.getByRole("dialog").getByRole("status")).toHaveText("tall.png, 1 of 2");

  await page.touchscreen.tap(picture.x, picture.y);
  await expect(dialog.getByRole("button", { name: "Zoom image" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await flick(page, picture.x, picture.y, -150, 0);
  await expect(page.getByRole("dialog", { name: TALL_NAME })).toBeVisible();
  await expect(page.getByRole("dialog").getByRole("status")).toHaveText("tall.png, 1 of 2");
});

test("phone: one picture alone: a swipe does nothing", async ({ page, fake }) => {
  test.skip(!phone(page), "touch swipe");
  await tallInPost(page, fake);
  await page.locator(".px-post__thumb").first().click();
  const dialog = page.getByRole("dialog", { name: TALL_NAME });
  await expect(dialog).toBeVisible();
  const picture = await centreOf(dialog.locator(".px-imgview"));
  await flick(page, picture.x, picture.y, -150, 0);
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("status")).toHaveCount(0);
});
