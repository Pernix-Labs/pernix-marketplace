import type { Page } from "@playwright/test";
import { boardOf, system, withProjects } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const ROWS = Array.from({ length: 20 }, (_, i) => {
  const n = String(i).padStart(2, "0");
  return { key: `k-p${n}`, name: `project-${n}` };
});

async function ready(page: Page, fake: Fake) {
  fake.setSystem(withProjects(system, ROWS));
  const b = boardOf(40);
  fake.setBoard({
    ...b,
    entries: b.entries.map((e, i) => ({ ...e, project: ROWS[i % ROWS.length].name })),
  });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

test("desktop: a reconnecting message does not cover Clear of the open Project popover", async ({
  fake,
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await ready(page, fake);
  fake.down(true);
  await expect(
    page.locator(".px-toasts").getByText("Connection dropped. Reconnecting to pernixd…"),
  ).toBeVisible();
  await page.locator(".px-fb-bar .px-fb-chip__main").filter({ hasText: "Project" }).click();
  const menu = page.getByRole("dialog", { name: "Project" });
  await expect(menu).toBeVisible();
  await menu.evaluate((el) => {
    el.scrollTop = el.scrollHeight;
  });
  const clear = menu.getByRole("button", { name: "Clear", exact: true });
  await expect(clear).toBeVisible();
  // The element painted at the centre of Clear is Clear itself: no message is on top of it.
  const top = await clear.evaluate((node) => {
    const r = node.getBoundingClientRect();
    const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return !!hit && node.contains(hit);
  });
  expect(top).toBe(true);
});
