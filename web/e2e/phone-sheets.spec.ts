import { itemFor } from "./fake/fixtures";
import { expect, test } from "./test";

const ID = "it_0000000001";
const LONG_ID = "it_0000000002";
const LONG_MODEL = `claude-opus-5-6-${"x".repeat(26)}`;

test("a tap outside a sheet only closes it; the page under the tap does not change", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(!isMobile, "phone sheets only");
  fake.setItem(itemFor("planned", { id: ID, title: "Tap me", type: "spec", size: "medium" }));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${ID}/edit`);
  await expect.poll(() => fake.streams()).toBe(1);

  await page.locator('[data-field="priority"] button.px-select').tap();
  const sheet = page.getByRole("dialog", { name: "Priority" });
  await expect(sheet).toBeVisible();
  const type = page.getByRole("radiogroup", { name: "Type" });
  const sheetBox = await sheet.boundingBox();
  const task = await type.getByText("Task", { exact: true }).boundingBox();
  if (!sheetBox || !task) throw new Error("sheet or Type choice has no box");
  expect(task.y + task.height / 2).toBeLessThan(sheetBox.y);

  await page.touchscreen.tap(task.x + task.width / 2, task.y + task.height / 2);

  await expect(sheet).toHaveCount(0);
  await expect(type.getByRole("radio", { name: "Spec", exact: true })).toBeChecked();
  expect(fake.commands()).toEqual([]);
});

test("a 42-character model name is cut with an ellipsis; the Agent, Model and Effort fields stay inside the editor", async ({
  fake,
  page,
}) => {
  fake.setItem(
    itemFor("planned", {
      id: LONG_ID,
      title: "Long model",
      agent: "claude",
      model: LONG_MODEL,
      effort: "medium",
    }),
  );
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${LONG_ID}`);
  await expect.poll(() => fake.streams()).toBe(1);
  await page.getByRole("button", { name: /^Agent and model: / }).click();
  const editor = page.getByRole("dialog", { name: "Agent and model" });
  await expect(editor).toBeVisible();
  const box = await editor.boundingBox();
  if (!box) throw new Error("editor has no box");
  for (const label of ["Agent", "Model", "Effort"]) {
    const field = editor.getByRole("button", { name: new RegExp(`^${label}`) }).first();
    await expect(field).toBeVisible();
    const r = await field.boundingBox();
    if (!r) throw new Error(`${label} has no box`);
    expect(r.x + r.width, label).toBeLessThanOrEqual(box.x + box.width + 0.5);
    expect(r.x, label).toBeGreaterThanOrEqual(box.x - 0.5);
  }
  await expect(editor.locator(".px-select__value").filter({ hasText: LONG_MODEL })).toHaveCSS(
    "text-overflow",
    "ellipsis",
  );
});
