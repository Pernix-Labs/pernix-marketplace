import { board, entry, event, needsBoard } from "./fake/fixtures";
import { expect, test } from "./test";

test("Needs you badge shows the fixture count and updates after an event", async ({
  fake,
  page,
}) => {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  const link = page.getByRole("navigation", { name: "Main" }).getByRole("link", {
    name: /^Needs you/,
  });
  await expect(link).toHaveAccessibleName("Needs you, 7 waiting");
  await expect(link).toContainText("7");
  const reads = () => fake.requests.filter((r) => r === "GET /api/board").length;
  const before = reads();
  fake.setBoard({ ...board, entries: [...board.entries.slice(0, 3), entry(8), entry(9)] });
  fake.emit(event("item-4"));
  await expect(link).toHaveAccessibleName("Needs you, 3 waiting");
  expect(reads()).toBe(before + 1);
});

test("badge count equals the Needs you listed count, agent-blocked included", async ({
  fake,
  page,
}) => {
  fake.setBoard(needsBoard);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/needs-you");
  const link = page.getByRole("navigation", { name: "Main" }).getByRole("link", {
    name: /^Needs you/,
  });
  await expect(link).toHaveAccessibleName("Needs you, 8 waiting");
  await expect(page.locator(".px-needs__item")).toHaveCount(8);
  await expect(page.locator(".px-needs__head .px-badge")).toHaveText("8");
  await expect(
    page.getByRole("region", { name: /^Agent blocked on you/ }).locator(".px-needs__item"),
  ).toHaveCount(1);
});
