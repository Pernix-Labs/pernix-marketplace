import { crc32, deflateSync } from "node:zlib";
import type { Page } from "@playwright/test";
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

const view = (p: Partial<ItemView> = {}): ItemView => ({ ...item(ID), title: "Files", ...p });
const card = (page: Page) => page.getByRole("region", { name: "Attachments" });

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
  const bigImg = bigDialog.getByRole("img", { name: "big.png" });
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
    .getByRole("img", { name: "small.png" });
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
