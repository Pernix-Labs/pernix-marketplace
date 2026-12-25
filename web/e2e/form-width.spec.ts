import type { ItemView } from "../src/api";
import { attachment, itemFor } from "./fake/fixtures";
import { expect, test } from "./test";

const ID = "it_0000000001";
const AT = "at_0000000100";

const base = (): ItemView =>
  itemFor("planned", {
    id: ID,
    title: "Edit me",
    description: `Intro\n\n![shot](/api/items/${ID}/attachments/${AT})`,
    assignee: "none",
    attachments: [attachment({ id: AT, name: "shot.png", media: "png" })],
  });

// 720 px: between the phone layout (below 640 px) and the width where both panels fit side by side.
test("edit form at 720 px with an image: the title field is usable, no sideways scroll", async ({
  page,
  fake,
}) => {
  await page.setViewportSize({ width: 720, height: 900 });
  fake.setItem(base());
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${ID}/edit`);
  await expect.poll(() => fake.streams()).toBe(1);
  await expect(page.locator('[data-field="title"] input')).toBeVisible();
  const m = await page.evaluate(() => {
    const w = (s: string) => document.querySelector(s)?.getBoundingClientRect().width ?? -1;
    return {
      main: w(".px-form__panel"),
      side: w(".px-form__side"),
      sideways: document.documentElement.scrollWidth > document.documentElement.clientWidth,
    };
  });
  expect(m.sideways).toBe(false);
  expect(m.main).toBeGreaterThanOrEqual(300);
  // Stacked, both panels take the same full row.
  expect(m.side).toBeCloseTo(m.main, 0);
});
