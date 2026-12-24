import { request } from "node:http";
import { fileURLToPath } from "node:url";
import type { Page } from "@playwright/test";
import { AT, itemFor, NEEDS, needsBoard, post, SPEC, spec, thread } from "./fake/fixtures";
import { startFake } from "./fake/server";
import { expect, test as shared } from "./test";

// The fake is the proxy, so Host, Origin and cookies are the added address's on a loopback socket.
const ADDR = "100.101.102.103";
const dist = fileURLToPath(new URL("../dist", import.meta.url));

const test = shared.extend({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  fake: async ({}, use) => {
    const fake = await startFake({ dist, added: [ADDR] });
    await use(fake);
    await fake.close();
  },
  baseURL: async ({ fake }, use) => use(fake.addedUrl(ADDR)),
  proxy: async ({ fake }, use) => use({ server: fake.proxy }),
});

// Chromium on Windows needs a launch proxy before any context may set its own.
test.use({
  viewport: { width: 390, height: 844 },
  launchOptions: { proxy: { server: "per-context" } },
});
test.skip(({ isMobile }) => !isMobile, "phone only");

async function fits(page: Page) {
  const [scroll, inner] = await page.evaluate(() => [
    document.documentElement.scrollWidth,
    window.innerWidth,
  ]);
  expect(scroll, `scrollWidth of ${new URL(page.url()).pathname}`).toBeLessThanOrEqual(inner);
}

test("open link lands a remote session; main screens fit and work (R8.1, R8.2)", async ({
  fake,
  page,
}) => {
  const base = fake.addedUrl(ADDR);
  await page.goto(`/open#t=${fake.issueToken()}`);
  await expect(page).toHaveURL(`${base}/board`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await expect(page.locator(".px-card").first()).toBeVisible();
  await fits(page);
  const cookies = await page.context().cookies(base);
  expect(cookies.map((c) => c.name)).toEqual(["pernix_session_4417"]);

  await page.locator(".px-card").first().click();
  await expect(page).toHaveURL(/\/items\/[^/]+$/);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await fits(page);

  fake.setBoard(needsBoard);
  await page.goto("/needs-you");
  await expect(page.getByRole("heading", { level: 1, name: "Needs you" })).toBeVisible();
  await fits(page);
  await page.getByRole("button", { name: "Approve 3 merges" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Approve 3 merges" }).click();
  await expect
    .poll(() =>
      fake
        .commands()
        .filter((c) => c.body?.kind === "grant-merge")
        .map((c) => c.item),
    )
    .toEqual(NEEDS.merges);

  await page.goto("/settings");
  const card = page.getByRole("region", { name: "Network access", exact: true });
  await expect(card).toContainText("Change this on the computer running Pernix.");
  await expect(card.getByRole("button")).toHaveCount(0);
  await fits(page);
});

test("a thread reply over the added address sends the reply command from its own Origin (#140 review F3, F4)", async ({
  fake,
  page,
}) => {
  const id = "it_0000000001";
  const th = "th_000000000a";
  fake.setItem(
    itemFor("in-progress", {
      id,
      threads: [thread({ id: th, posts: [post({ body: "Ship it?", needsReply: true })] })],
    }),
  );
  await page.goto(`/open#t=${fake.issueToken()}`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await page.goto(`/items/${id}/threads?thread=${th}`);
  const reply = page.getByLabel("Reply", { exact: true });
  await reply.click();
  await expect(page.locator(".px-ed")).toBeVisible();
  await reply.fill("Yes, ship it.");
  await page.getByRole("button", { name: "Reply", exact: true }).click();
  const sent = () =>
    fake.mutations().filter((m) => (m.body as { kind?: string } | null)?.kind === "reply");
  await expect.poll(() => sent().length).toBe(1);
  const [m] = sent();
  expect(m.path).toBe(`/api/items/${id}/commands`);
  expect(m.body).toMatchObject({ kind: "reply", thread: th, post: { body: "Yes, ship it." } });
  expect(m.origin).toBe(fake.addedUrl(ADDR));

  // Node, not the page: a browser cannot forge Origin, and the fake proxy takes no CONNECT.
  const [c] = await page.context().cookies(fake.addedUrl(ADDR));
  const write = (origin?: string, method = "POST", path = "/commands") =>
    new Promise<number | undefined>((done, fail) => {
      const r = request(`${fake.proxy}/api/items/${id}${path}`, {
        method,
        headers: {
          host: new URL(fake.addedUrl(ADDR)).host,
          ...(origin === undefined ? {} : { origin }),
          cookie: `${c.name}=${c.value}`,
          "idempotency-key": `${method} ${origin}`,
        },
      });
      r.on("response", (x) => done(x.resume().statusCode)).on("error", fail);
      r.end(method === "POST" ? "{}" : undefined);
    });
  expect(await write("http://127.0.0.1:4417")).toBe(403);
  expect(await write(fake.addedUrl(ADDR))).toBe(200);
  // As gate_check: an absent Origin passes, and GET, HEAD and OPTIONS are exempt (#141 review F3).
  expect(await write()).toBe(200);
  expect(await write("http://127.0.0.1:4417", "GET", "")).toBe(200);
  expect(await write("http://127.0.0.1:4417", "HEAD", "")).toBe(404);
  expect(await write("http://127.0.0.1:4417", "OPTIONS", "")).toBe(404);
});

test("a copy inside a dialog works on a page that is not secure (it_111c145e6c)", async ({
  fake,
  page,
}) => {
  const body = "```\nif x:\n    return  1\n```";
  fake.setItem({ ...spec, notes: [{ ...spec.notes[1], body }] });
  await page.goto(`/open#t=${fake.issueToken()}`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await page.goto(`/items/${SPEC}/docs?doc=design`);
  await page.getByRole("button", { name: "Approve", exact: true }).click();
  const copy = page.getByRole("dialog").getByRole("button", { name: /^Copy / });
  const full = ((await copy.getAttribute("aria-label")) ?? "").replace(/^Copy /, "");
  expect(full).toMatch(/^sha256:/);
  expect(await page.evaluate(() => isSecureContext)).toBe(false);
  await copy.click();
  await expect(page.locator("[data-copy-live]")).toHaveText("Copied");
  await expect(copy).toBeFocused();
  await expect(page.locator("body > textarea")).toHaveCount(0);

  // This page may not read the clipboard, so paste it.
  const other = await page.context().newPage();
  await other.setContent("<textarea></textarea>");
  await other.locator("textarea").focus();
  await other.keyboard.press("ControlOrMeta+v");
  await expect(other.locator("textarea")).toHaveValue(full);

  // Indentation, repeated spaces and line breaks stay as they are (PR 217 COR-1).
  await page.bringToFront();
  await page.goto(`/items/${SPEC}/attachments/${AT.design}`);
  await page.getByRole("button", { name: "Copy note" }).click();
  await expect(page.locator("[data-copy-live]")).toHaveText("Copied");
  await other.bringToFront();
  await other.locator("textarea").fill("");
  await other.keyboard.press("ControlOrMeta+v");
  await expect(other.locator("textarea")).toHaveValue(`> one\n\n${body}`);
});

const PAIR = [
  "On the computer that runs Pernix, open Settings, then Network access.",
  `Choose "Pair a device" next to ${ADDR}`,
  "Scan the QR code with this device.",
];

test("session ended on a paired device says how to pair again, not pernix open (it_302a2d6427)", async ({
  fake,
  page,
}) => {
  await page.goto(`/open#t=${fake.issueToken()}`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  fake.endSessions();
  const dialog = page.getByRole("dialog", { name: "Pair this device again" });
  await expect(dialog).toContainText("Your items are safe, and Pernix is still running.");
  for (const step of PAIR) await expect(dialog).toContainText(step);
  await expect(dialog).not.toContainText("pernix open");
  await expect(dialog.getByRole("button", { name: "Copy pernix open" })).toHaveCount(0);
});

test("a used pairing link says how to pair again, not pernix open (it_302a2d6427)", async ({
  page,
}) => {
  await page.goto("/open");
  const main = page.locator(".px-empty");
  await expect(main).toContainText("This link no longer works");
  for (const step of PAIR) await expect(main).toContainText(step);
  await expect(main).not.toContainText("pernix open");
  await expect(page.getByRole("button")).toHaveCount(0);
});

test("the account menu on a paired device has no Copy pernix open (it_302a2d6427)", async ({
  fake,
  page,
}) => {
  await page.goto(`/open#t=${fake.issueToken()}`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await page.getByRole("button", { name: "Account menu" }).click();
  const menu = page.getByRole("menu", { name: "Account menu" });
  await expect(menu.getByRole("menuitemradio", { name: "System" })).toBeVisible();
  await expect(menu.getByRole("menuitem")).toHaveCount(0);
});
