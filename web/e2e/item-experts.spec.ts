import type { Page } from "@playwright/test";
import { EXPERTS, event, itemExperts, itemFor, ruleError } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const panel = (page: Page) => page.getByRole("region", { name: "Experts" });

async function open(page: Page, fake: Fake) {
  fake.setItem(itemFor("in-progress", { id: EXPERTS, title: "Cache the board query" }));
  fake.setItemExperts(EXPERTS, itemExperts());
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${EXPERTS}`);
  await expect.poll(() => fake.streams()).toBe(1);
  await expect(panel(page)).toBeVisible();
}

test("panel shows the assigned and the suggested group", async ({ page, fake }) => {
  await open(page, fake);
  const p = panel(page);
  const v = itemExperts();
  await expect(p.locator(".px-ex__head").first()).toContainText("Assigned");
  await expect(p.locator(".px-ex__count").first()).toHaveText("2");
  await expect(p.locator(`[data-expert="${v.assigned[0].expert}"] .px-ex__name`)).toHaveText(
    "PostgreSQL DBA",
  );
  await expect(p.locator(`[data-expert="${v.assigned[1].expert}"]`)).toContainText(
    "Removed from the project",
  );
  await expect(p.locator("[data-suggested]")).toHaveCount(1);
  await expect(p.locator("[data-suggested] .px-ex__meta")).toHaveText(
    "The description mentions MongoDB.",
  );
  await expect(p.locator("[data-suggested] button")).toHaveText(["Assign"]);
});

test("Unassign posts at once and the row goes", async ({ page, fake }) => {
  await open(page, fake);
  const p = panel(page);
  const dba = itemExperts().assigned[0].expert;
  await p.locator(`[data-expert="${dba}"] button`, { hasText: "Unassign" }).click();
  await expect(p.locator(`[data-expert="${dba}"]`)).toHaveCount(0);
  expect(fake.mutations()).toContainEqual(
    expect.objectContaining({
      method: "POST",
      path: `/api/items/${EXPERTS}/experts`,
      body: { op: "unassign", expert: dba },
    }),
  );
});

test("an item-experts event shows the new row", async ({ page, fake }) => {
  await open(page, fake);
  const p = panel(page);
  const v = itemExperts();
  const mongo = v.suggested[0];
  fake.setItemExperts(EXPERTS, {
    ...v,
    suggested: [],
    choices: v.choices.filter((c) => c.expert !== mongo.expert),
    assigned: [
      ...v.assigned,
      {
        expert: mongo.expert,
        name: mongo.name,
        description: "Ask it about MongoDB",
        agent: mongo.agent,
        model: "opus",
        part: "whole",
        by: "human",
        at: 0,
        state: "here",
        asked: { count: 0, lastBy: null, lastRole: null, lastAt: null },
      },
    ],
  });
  fake.emit(event(EXPERTS, "item-experts"));
  await expect(p.locator(`[data-expert="${mongo.expert}"]`)).toContainText("Mongo DBA");
  await expect(p.locator("[data-suggested]")).toHaveCount(0);
});

test("a global expert removed here and one only on another computer", async ({ page, fake }) => {
  const v = itemExperts();
  const row = v.assigned[0];
  const gone = { ...row, expert: "pe_g000000001", name: "Release helper", description: "" };
  const far = {
    ...row,
    expert: "pe_g000000002",
    name: "Mongo DBA",
    description: "",
    part: "whole" as const,
  };
  await open(page, fake);
  fake.setItemExperts(EXPERTS, {
    ...v,
    assigned: [
      { ...gone, state: "removed-computer" },
      { ...far, state: "only-on", computer: "mac-7f3a" },
    ],
  });
  fake.emit(event(EXPERTS, "item-experts"));
  const p = panel(page);
  const removed = p.locator(`[data-expert="${gone.expert}"]`);
  const only = p.locator(`[data-expert="${far.expert}"]`);
  await expect(removed).toContainText("Removed from this computer");
  await expect(removed.getByRole("button")).toHaveText(["Unassign"]);
  await expect(only).toContainText("Only on mac-7f3a");
  await expect(only.getByRole("button")).toHaveText(["Change", "Unassign"]);
});

const dialog = (page: Page, name: string) => page.getByRole("dialog", { name });
const expertPosts = (fake: Fake) =>
  fake.mutations().filter((m) => m.path === `/api/items/${EXPERTS}/experts`);

test("suggested Assign opens the dialog with that expert and Whole item, and saves", async ({
  page,
  fake,
}) => {
  await open(page, fake);
  const mongo = itemExperts().suggested[0];
  await panel(page).locator("[data-suggested] button", { hasText: "Assign" }).click();
  const d = dialog(page, "Assign an expert");
  await expect(d.getByRole("button", { name: "Expert" })).toHaveText("Mongo DBA");
  await expect(d.getByRole("button", { name: "Part" })).toHaveText("Whole item");
  await expect(d.getByText("Required")).toHaveCount(0);
  await d.getByRole("button", { name: "Assign" }).click();
  await expect(d).toHaveCount(0);
  await expect(panel(page).locator(`[data-expert="${mongo.expert}"]`)).toContainText("Whole item");
  expect(expertPosts(fake).map((m) => m.body)).toEqual([
    { op: "assign", expert: mongo.expert, part: "whole" },
  ]);
});

test("Change keeps the expert and saves a new part", async ({ page, fake }) => {
  await open(page, fake);
  const dba = itemExperts().assigned[0].expert;
  await panel(page).locator(`[data-expert="${dba}"] button`, { hasText: "Change" }).click();
  const d = dialog(page, "Change assignment");
  await expect(d.getByRole("button", { name: "Expert" })).toHaveText("PostgreSQL DBA");
  await expect(d.getByRole("button", { name: "Part" })).toHaveText("Design · Architect");
  await d.getByRole("button", { name: "Part" }).click();
  await page.getByRole("menuitemradio", { name: "Tasks · Team lead" }).click();
  await d.getByRole("button", { name: "Save" }).click();
  await expect(d).toHaveCount(0);
  await expect(panel(page).locator(`[data-expert="${dba}"]`)).toContainText("Tasks · Team lead");
  expect(expertPosts(fake).map((m) => m.body)).toEqual([
    { op: "change", from: dba, to: dba, part: "tasks" },
  ]);
});

test.describe(() => {
  test.use({ noise: /status of 409 \(Conflict\)/ });
  test("a refusal shows its text, keeps the input and retries with the same key", async ({
    page,
    fake,
  }) => {
    fake.onItemExperts((_id, method) =>
      method === "POST" ? { status: 409, body: ruleError("expert-removed") } : undefined,
    );
    await open(page, fake);
    await panel(page).locator("[data-suggested] button", { hasText: "Assign" }).click();
    const d = dialog(page, "Assign an expert");
    await d.getByRole("button", { name: "Part" }).click();
    await page.getByRole("menuitemradio", { name: "Design · Architect" }).click();
    await d.getByRole("button", { name: "Assign" }).click();
    await expect(d.getByRole("alert")).toHaveText("This expert was removed. Pick another one.");
    await expect(d.getByRole("button", { name: "Expert" })).toHaveText("Mongo DBA");
    await expect(d.getByRole("button", { name: "Part" })).toHaveText("Design · Architect");
    await d.getByRole("button", { name: "Assign" }).click();
    await expect.poll(() => expertPosts(fake).length).toBe(2);
    const [a, b] = expertPosts(fake);
    expect(a.key).not.toBeNull();
    expect(b.key).toBe(a.key);
  });
});
