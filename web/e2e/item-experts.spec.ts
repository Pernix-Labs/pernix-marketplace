import type { Page } from "@playwright/test";
import { EXPERTS, event, itemExperts, itemFor } from "./fake/fixtures";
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
