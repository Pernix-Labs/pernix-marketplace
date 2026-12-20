import type { Page } from "@playwright/test";
import { board, message, question } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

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

test("a question raises the count without reload and an answer lowers it", async ({
  fake,
  page,
}) => {
  // Without moveBefore, as in Safari, a row that moves in the list loses focus.
  await page.addInitScript(() => {
    delete (Element.prototype as { moveBefore?: unknown }).moveBefore;
  });
  // Newer than the question, so the answered row moves below them.
  const newer = [2, 1].map((n) =>
    message({ id: `ms_000000000${n}`, at: message().at + n, text: `Newer ${n}` }),
  );
  fake.setBoard({ ...board, entries: [] });
  fake.setMessages({ messages: [...newer, message()] });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/needs-you");
  await expect(page.getByRole("heading", { level: 1, name: "Needs you" })).toBeVisible();
  await page.evaluate(() => {
    (window as unknown as { __qa: number }).__qa = 1;
  });
  const count = page.locator(".px-needs__titlebar .px-badge");
  // Only a question that comes after the first list is announced.
  await expect(page.getByText("Waiting for the foreman")).toHaveCount(3);
  await expect(count).toHaveCount(0);
  fake.setMessages({ messages: [message(question()), ...newer] });
  await expect(count).toHaveText("1");
  await expect(page.getByText("The foreman asks you")).toBeVisible();
  const live = (t: string) => page.getByRole("status").filter({ hasText: t });
  await expect(live("New question from the foreman.")).toHaveCount(1);
  await page.getByRole("textbox", { name: "Answer" }).fill("Only on the phone.");
  fake.dropNext(`POST /api/messages/${message().id}/answer`);
  await page.getByRole("button", { name: "Answer", exact: true }).click();
  const retry = page.getByRole("button", { name: "Retry" });
  await expect(retry).toBeVisible();
  await expect(retry).toBeFocused();
  await retry.click();
  await expect(count).toHaveCount(0);
  const last = page.locator(".px-needs__msg").last().getByRole("button");
  await expect(last).toHaveText(/^The board jumps when I drag\s*Waiting for the foreman/);
  await expect(last).toBeFocused();
  await expect(live("Answer sent.")).toHaveCount(1);
  const qa = await page.evaluate(() => (window as unknown as { __qa: number }).__qa);
  expect(qa).toBe(1);
  // A long list puts the section far down: the sent toast's link must scroll to it on this page.
  fake.setMessages({
    messages: Array.from({ length: 26 }, (_, i) =>
      message({ id: `ms_${String(i).padStart(10, "0")}`, state: "done" }),
    ),
  });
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
  await page.getByRole("link", { name: "Messages", exact: true }).click();
  // The heading lies fully in the viewport, below the sticky app header.
  const visible = () =>
    page.evaluate(() => {
      const head = document.querySelector("#px-needs-messages")?.getBoundingClientRect();
      const bar = document.querySelector(".px-header")?.getBoundingClientRect();
      return (
        head !== undefined &&
        bar !== undefined &&
        head.top >= bar.bottom &&
        head.bottom <= innerHeight
      );
    });
  await expect.poll(visible).toBe(true);
});
