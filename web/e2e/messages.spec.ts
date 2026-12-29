import type { Page } from "@playwright/test";
import { board, message, question } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { boxes, expect, test } from "./test";

const dialog = (page: Page) => page.getByRole("dialog", { name: "New item" });
const text = (page: Page) => dialog(page).getByRole("textbox", { name: "Message" });

async function open(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  const button = page.getByRole("banner").getByRole("button", { name: "New item" });
  await button.click();
  await expect(dialog(page)).toBeVisible();
}

test("New item opens the dialog over the page with focus in the text", async ({ fake, page }) => {
  await open(page, fake);
  await expect(page).toHaveURL(/\/board(\?.*)?$/);
  await expect(text(page)).toBeFocused();
});

test("the text survives closing and a change of width", async ({ fake, page, isMobile }) => {
  await open(page, fake);
  await text(page).fill("The board jumps");
  await page.keyboard.press("Escape");
  await expect(dialog(page)).toHaveCount(0);
  const opener = page.getByRole("banner").getByRole("button", { name: "New item" });
  await expect(opener).toBeFocused();
  await opener.click();
  await expect(text(page)).toHaveValue("The board jumps");
  await page.setViewportSize(isMobile ? { width: 852, height: 393 } : { width: 393, height: 852 });
  await expect(dialog(page)).toHaveClass(isMobile ? /px-dialog/ : /px-sheet/);
  await expect(text(page)).toHaveValue("The board jumps");
  await expect(text(page)).toBeFocused();
});

const sends = (fake: Fake) => fake.requests.filter((r) => r === "POST /api/messages").length;
const lines = (n: number) => Array.from({ length: n }, (_, i) => `Line ${i + 1}`).join("\n");

test("Cmd+Enter (Ctrl+Enter off macOS) sends once like Submit; disabled, held or composing sends nothing", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  const mac = await page.evaluate(() => /Mac|iPhone|iPad/.test(navigator.platform));
  const key = (init: KeyboardEventInit) =>
    text(page).dispatchEvent("keydown", {
      key: "Enter",
      bubbles: true,
      cancelable: true,
      ...(mac ? { metaKey: true } : { ctrlKey: true }),
      ...init,
    });
  await page.keyboard.press("ControlOrMeta+Enter");
  await text(page).fill("Ship it");
  // Submit enabled first, so the checks below prove the key guards and not a disabled button.
  await expect(dialog(page).getByRole("button", { name: "Submit" })).toBeEnabled();
  await key({ repeat: true });
  await key({ isComposing: true });
  // A send would make the text read-only: typing still lands, so none of the above sent.
  await page.keyboard.type("!");
  await page.keyboard.press("Enter");
  await expect(text(page)).toHaveValue("Ship it!\n");
  const release = fake.hold("/api/messages");
  await page.keyboard.press("ControlOrMeta+Enter");
  await expect(dialog(page).getByRole("button", { name: "Sending…" })).toBeDisabled();
  await page.keyboard.press("ControlOrMeta+Enter");
  release();
  await expect(dialog(page)).toHaveCount(0);
  expect(sends(fake)).toBe(1);
});

test("the message grows with its text, also set by code or a new width, up to the dialog's limit", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake);
  const t = text(page);
  const height = () => t.evaluate((e: HTMLTextAreaElement) => e.clientHeight);
  const fits = () => t.evaluate((e: HTMLTextAreaElement) => e.scrollHeight <= e.clientHeight);
  const min = await height();
  await t.fill(lines(200));
  // The field grows in the next frame: measure the dialog once it has.
  await expect.poll(height).toBeGreaterThan(min);
  const box = await dialog(page).boundingBox();
  expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual(page.viewportSize()?.height ?? 0);
  expect(await fits()).toBe(false);
  await t.fill("");
  expect(await height()).toBe(min);
  // Measured, since line breaks depend on fonts: one paragraph half again as tall as the empty field.
  const words = await t.evaluate((e: HTMLTextAreaElement) => {
    let s = "";
    while (e.scrollHeight <= e.clientHeight * 1.5) e.value = s += "word ";
    e.value = "";
    return s;
  });
  await t.fill(words);
  expect(await fits()).toBe(true);
  const grown = await height();
  expect(grown).toBeGreaterThan(min);
  await page.keyboard.press("Escape");
  await page.getByRole("banner").getByRole("button", { name: "New item" }).click();
  await expect(t).toHaveValue(words);
  expect(await height()).toBe(grown);
  const size = page.viewportSize() ?? { width: 0, height: 0 };
  await page.setViewportSize({ width: isMobile ? 320 : 700, height: size.height });
  await expect.poll(height).toBeGreaterThan(grown);
  expect(await fits()).toBe(true);
});

test("Create manually sits left of Submit in one row, touch-sized on a phone also at 320 px and offline", async ({
  fake,
  page,
  isMobile,
}) => {
  if (isMobile) await page.setViewportSize({ width: 320, height: 852 });
  await open(page, fake);
  if (isMobile) {
    await page.setViewportSize({ width: 320, height: 426 });
    await expect(text(page)).toBeInViewport();
    await expect(dialog(page).getByRole("button", { name: "Submit" })).toBeInViewport({ ratio: 1 });
    await page.setViewportSize({ width: 320, height: 852 });
  }
  fake.down(true);
  await expect(dialog(page).getByText("Reconnect to send.")).toBeVisible();
  // The dialog follows the window height a moment after it changes: compare both boxes of one moment.
  await expect
    .poll(async () => {
      const [link, submit] = await boxes(
        dialog(page).getByRole("link", { name: "Create manually" }),
        dialog(page).getByRole("button", { name: "Submit" }),
      );
      return {
        leftOfSubmit: link.x + link.width < submit.x,
        oneRow: Math.abs(link.y + link.height / 2 - (submit.y + submit.height / 2)) < 0.5,
        touchSized: !isMobile || Math.min(link.height, submit.height) >= 44,
        inside320: !isMobile || submit.x + submit.width <= 320,
      };
    })
    .toEqual({ leftOfSubmit: true, oneRow: true, touchSized: true, inside320: true });
});

test("only a message with a question shows: its section comes with the question and goes with the answer", async ({
  fake,
  page,
}) => {
  const waiting = [2, 1].map((n) =>
    message({ id: `ms_000000000${n}`, at: message().at + n, text: `Newer ${n}` }),
  );
  fake.setBoard({ ...board, entries: [] });
  fake.setMessages({ messages: waiting });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/needs-you");
  await expect(page.getByRole("heading", { level: 1, name: "Needs you" })).toBeVisible();
  await page.evaluate(() => {
    (window as unknown as { __qa: number }).__qa = 1;
  });
  const count = page.locator(".px-needs__titlebar .px-badge");
  const section = page.getByRole("heading", { name: /^Messages to the foreman/ });
  await expect(page.getByRole("heading", { name: "Nothing needs you" })).toBeVisible();
  await expect(section).toHaveCount(0);
  await expect(count).toHaveCount(0);
  fake.setMessages({ messages: [message(question()), ...waiting] });
  await expect(count).toHaveText("1");
  await expect(section).toHaveText("Messages to the foreman 1");
  await expect(page.locator(".px-needs__msg")).toHaveCount(1);
  await expect(page.getByText("The foreman asks you")).toBeVisible();
  // Only a question that comes after the first list is announced.
  const live = (t: string) => page.getByRole("status").filter({ hasText: t });
  await expect(live("New question from the foreman.")).toHaveCount(1);
  // A plain text area grows with its text and shrinks back when it is removed.
  const answer = page.getByRole("textbox", { name: "Answer" });
  const height = () => answer.evaluate((e) => e.clientHeight);
  const empty = await height();
  await answer.fill(lines(10));
  expect(await height()).toBeGreaterThan(empty);
  await answer.fill("");
  expect(await height()).toBe(empty);
  await answer.fill("Only on the phone.");
  fake.dropNext(`POST /api/messages/${message().id}/answer`);
  await page.getByRole("button", { name: "Answer", exact: true }).click();
  const retry = page.getByRole("button", { name: "Retry" });
  await expect(retry).toBeVisible();
  await expect(retry).toBeFocused();
  await retry.click();
  // Answered, the message waits again: it leaves with its section, focus goes to the heading.
  await expect(count).toHaveCount(0);
  await expect(section).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 1, name: "Needs you" })).toBeFocused();
  await expect(live("Answer sent.")).toHaveCount(1);
  const qa = await page.evaluate(() => (window as unknown as { __qa: number }).__qa);
  expect(qa).toBe(1);
  await page.getByRole("banner").getByRole("button", { name: "New item" }).click();
  await text(page).fill("A second message");
  // Held until the disabled button has lost focus, then failed: focus comes back to the button.
  const release = fake.hold("/api/messages");
  fake.dropNext("POST /api/messages");
  await dialog(page).getByRole("button", { name: "Submit" }).click();
  await expect(dialog(page).getByRole("button", { name: "Sending…" })).toBeDisabled();
  await expect(page.locator("body")).toBeFocused();
  release();
  const again = dialog(page).getByRole("button", { name: "Retry" });
  await expect(again).toBeVisible();
  await expect(again).toBeFocused();
  await again.click();
  await expect(page.locator(".px-toast")).toContainText("Sent to the foreman.");
  await expect(section).toHaveCount(0);
});
