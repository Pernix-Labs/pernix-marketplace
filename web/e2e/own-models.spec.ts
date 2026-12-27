import type { Page } from "@playwright/test";
import type { ItemView } from "../src/api";
import { itemFor, movesFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const ID = "it_0000000001";
const EDIT = `/items/${ID}/edit`;
const NAME = "openai/gpt-6-luna";

const draft = (): ItemView =>
  itemFor("draft", {
    id: ID,
    title: "Own model",
    agent: null,
    model: null,
    effort: null,
    assignee: "none",
    flags: [{ kind: "waiting-human", reason: "proposal", raisedAt: 1_795_000_000_000 }],
    moves: movesFor("draft", "preconditions"),
  });

async function open(page: Page, fake: Fake, path: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

test.use({ noise: /status of 409/ });

const models = (page: Page) => page.getByRole("region", { name: "Models", exact: true });

test("a name typed in New model is used, and Settings lists it under OpenCode (R2.2, R3.1)", async ({
  fake,
  page,
  context,
}) => {
  fake.setItem(draft());
  await open(page, fake, EDIT);
  await expect.poll(() => fake.streams()).toBe(1);
  await page.locator('[data-field="agent"] .px-select').click();
  await page.getByRole("menuitemradio", { name: "OpenCode", exact: true }).click();
  await page.locator('[data-field="model"] .px-select').click();
  await page.getByRole("textbox", { name: "New model", exact: true }).fill(NAME);
  await page.getByRole("button", { name: "Use", exact: true }).click();
  await expect(page.locator('[data-field="model"]')).toContainText("gpt-6-luna");
  const sys = await context.newPage();
  await open(sys, fake, "/settings");
  await expect(models(sys).getByText(NAME, { exact: true })).toBeVisible();
});

test("a name Codex refuses shows its form under the field (K4)", async ({ fake, page }) => {
  await open(page, fake, "/settings");
  const codex = models(page)
    .locator(".px-set__models")
    .filter({ has: page.getByRole("heading", { name: "Codex", exact: true }) });
  await codex.getByRole("textbox", { name: "New Codex model", exact: true }).fill("gemini helium!");
  await codex.getByRole("button", { name: "Add", exact: true }).click();
  await expect(
    codex.getByText("Codex takes A-Z, a-z, 0-9, . _ : / and -", { exact: true }),
  ).toBeVisible();
});
