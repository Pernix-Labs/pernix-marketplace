import type { Page } from "@playwright/test";
import type { ItemView } from "../src/api";
import { dagIncomplete, dagSpec, event } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { choose } from "./menu";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend<{ allowed: RegExp[] }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  allowed: async ({}, use) => use([]),
  page: async ({ context, allowed }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => !allowed.some((x) => x.test(e))),
      "console errors, page errors or CSP violations",
    ).toEqual([]);
  },
});

const record = (page: Page) => page.locator(".px-dochead__record");
const banner = (page: Page) => page.locator(".px-item__notice > .px-banner");

async function open(page: Page, fake: Fake, path: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect.poll(() => fake.streams()).toBe(1);
}

test("04: Tasks record shows the DAG count and updates live on a dag event", async ({
  fake,
  page,
}) => {
  await open(page, fake, `/items/${dagSpec.id}/docs?doc=tasks`);
  await expect(record(page)).toHaveText(/ · 2 of 4 done$/);
  const dag = dagSpec.dag as NonNullable<ItemView["dag"]>;
  fake.setItem({
    ...dagSpec,
    dag: {
      ...dag,
      approved: 3,
      coords: dag.coords.map((c) =>
        c.coord === "3" ? { ...c, state: "approved", verdict: "approve" } : c,
      ),
    },
  });
  fake.emit({ ...event(dagSpec.id, "dag"), id: { item: dagSpec.id, key: "dag-1", group: 0 } });
  await expect(record(page)).toHaveText(/ · 3 of 4 done$/);
  await page
    .getByRole("navigation", { name: "Spec docs" })
    .getByRole("link", { name: /Design/ })
    .click();
  await expect(record(page)).not.toContainText(" done");
});

test("dag-cap banner names the escalated coord with the you-or-foreman body", async ({
  fake,
  page,
}) => {
  await open(page, fake, `/items/${dagSpec.id}`);
  await expect(banner(page)).toContainText("DAG task 5 hit its rework cap.");
  await expect(banner(page)).toContainText("You or the foreman can override the limit.");
  await expect(banner(page).getByRole("button")).toHaveCount(0);
});

test("move to Code Review refused with dag-incomplete names the open coords", async ({
  fake,
  page,
  isMobile,
  allowed,
}) => {
  allowed.push(/status of 409 /);
  fake.onCommand(() => dagIncomplete);
  await open(page, fake, `/items/${dagSpec.id}`);
  await choose(page, "Move to…");
  await expect(page.getByRole("dialog", { name: "Move to…" })).toHaveCount(isMobile ? 1 : 0);
  await page.getByRole("menuitemradio", { name: /^Code Review/ }).click();
  const dialog = page.getByRole("dialog", { name: "Can't move to Code Review" });
  await expect(dialog).toContainText("DAG tasks not approved: 3, 5 (2 of 4).");
  await expect(dialog).toContainText("Every DAG task approved");
});
