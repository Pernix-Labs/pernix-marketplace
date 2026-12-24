import AxeBuilder from "@axe-core/playwright";
import type { Locator, Page } from "@playwright/test";
import { event, itemFor, ruleError } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { agentPicker } from "./picker";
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

const ID = "it_d1a1000005";

async function open(
  page: Page,
  fake: Fake,
  path: string,
  item = itemFor("in-progress", { id: ID }),
) {
  fake.setItem(item);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

const value = (scope: Page | Locator, field: string, text: string) =>
  scope.getByRole("button", { name: `${field}: ${text}`, exact: true });

const sent = (fake: Fake, kind: string) =>
  fake
    .commands()
    .filter((c) => c.body?.kind === kind)
    .map((c) => c.body);

// Dark checks only contrast, as in axe.spec.ts.
async function scan(page: Page, scheme: "light" | "dark") {
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  const axe = new AxeBuilder({ page });
  const { violations } = await (scheme === "light"
    ? axe.withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    : axe.withRules(["color-contrast"])
  ).analyze();
  const found = violations.map((v) => ({
    id: v.id,
    nodes: v.nodes.map((n) => `${n.target.join(" ")} ${n.html} :: ${n.failureSummary ?? ""}`),
  }));
  expect(found, `${scheme} axe`).toEqual([]);
}

test("Priority by mouse, then by keyboard: saved once, focus back on value", async ({
  fake,
  page,
}) => {
  await open(page, fake, `/items/${ID}`);
  await value(page, "Priority", "Not set").click();
  await page
    .getByRole("menu", { name: "Priority" })
    .getByRole("menuitemradio", { name: "High", exact: true })
    .click();
  await expect(value(page, "Priority", "High")).toBeFocused();
  expect(sent(fake, "edit-priority")).toEqual([expect.objectContaining({ priority: "high" })]);

  await page.keyboard.press("Enter");
  const menu = page.getByRole("menu", { name: "Priority" });
  await expect(menu.getByRole("menuitemradio", { name: "High", exact: true })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(menu).toHaveCount(0);
  await expect(value(page, "Priority", "Urgent")).toBeFocused();
  expect(sent(fake, "edit-priority")).toEqual([
    expect.objectContaining({ priority: "high" }),
    expect.objectContaining({ priority: "urgent" }),
  ]);
});

test.describe("board item dialog, desktop", () => {
  test.beforeEach(({ isMobile }) => test.skip(isMobile, "desktop dialog"));

  test("Escape in board item dialog closes the editor, keeps the dialog and old value", async ({
    fake,
    page,
  }) => {
    await open(page, fake, `/board?item=${ID}`);
    const dialog = page.locator(".px-item-dlg");
    await value(dialog, "Priority", "Not set").click();
    await expect(page.getByRole("menu", { name: "Priority" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu", { name: "Priority" })).toHaveCount(0);
    await expect(dialog).toBeVisible();
    await expect(value(dialog, "Priority", "Not set")).toBeVisible();
    expect(fake.commands()).toEqual([]);
  });

  test("Priority open, click Category: Priority closes unsent, Category opens", async ({
    fake,
    page,
  }) => {
    await open(page, fake, `/items/${ID}`);
    const priority = page.getByRole("menu", { name: "Priority" });
    await value(page, "Priority", "Not set").click();
    await expect(priority).toBeVisible();
    await value(page, "Category", "Not set").click();
    await expect(priority).toHaveCount(0);
    await expect(page.getByRole("menu", { name: "Category" })).toBeVisible();
    await expect(value(page, "Priority", "Not set")).toHaveAttribute("aria-expanded", "false");
    expect(fake.commands()).toEqual([]);
  });

  for (const [field, popup, done] of [
    ["Priority", "menu", "High"],
    ["Skips", "dialog", "Cancel"],
  ] as const)
    for (const width of [1280, 640])
      test(`${field} at ${width} px: the dialog body does not scroll, the popup stays inside the panel`, async ({
        fake,
        page,
      }) => {
        await page.setViewportSize({ width, height: 900 });
        await open(page, fake, `/board?item=${ID}`);
        const body = page.locator(".px-dialog__body", { has: page.locator(".px-item-dlg") });
        const trigger = page
          .locator(".px-item-dlg")
          .getByRole("button", { name: new RegExp(`^${field}: `) });
        // A click on a target still scaling in retries, and the retry scrolls it to an edge itself.
        await expect
          .poll(() =>
            page
              .locator(".px-dialog", { has: page.locator(".px-item-dlg") })
              .evaluate((el) => el.getAnimations().length),
          )
          .toBe(0);
        // Start inside the body's view, so no click needs a scroll.
        await trigger.evaluate((el) => el.scrollIntoView({ block: "center" }));
        const top = await body.evaluate((el) => el.scrollTop);
        await trigger.click();
        const pop = page.getByRole(popup, { name: field });
        await expect(pop).toBeVisible();
        await expect
          .poll(() =>
            pop.evaluate((el) => {
              const r = el.getBoundingClientRect();
              const p = el.closest(".px-dialog")?.getBoundingClientRect();
              return !!p && r.left >= p.left && r.right <= p.right;
            }),
          )
          .toBe(true);
        expect(await body.evaluate((el) => el.scrollTop)).toBe(top);
        await pop.getByRole(popup === "menu" ? "menuitemradio" : "button", { name: done }).click();
        await expect(pop).toHaveCount(0);
        expect(await body.evaluate((el) => el.scrollTop)).toBe(top);
      });

  test("Agent and model popover in the board dialog at 640 px: Select menu fully visible, no sideways scroll", async ({
    fake,
    page,
  }) => {
    await page.setViewportSize({ width: 640, height: 900 });
    await open(page, fake, `/board?item=${ID}`);
    await page
      .locator(".px-item-dlg")
      .getByRole("button", { name: /^Agent and model: / })
      .click();
    const pop = page.getByRole("dialog", { name: "Agent and model" });
    await expect(pop).toBeVisible();
    const agent = agentPicker(pop, "Agent");
    await expect(agent).toBeVisible();
    await agent.click();
    const menu = page.getByRole("menu", { name: "Agent" });
    await expect(menu).toBeVisible();
    await expect
      .poll(() =>
        menu.evaluate((el) => {
          const r = el.getBoundingClientRect();
          return r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight;
        }),
      )
      .toBe(true);
    await expect
      .poll(() =>
        page.evaluate(() =>
          Math.max(
            document.documentElement.scrollWidth - document.documentElement.clientWidth,
            ...[...document.querySelectorAll<HTMLElement>(".px-item-dlg, [role='dialog']")].map(
              (el) => el.scrollWidth - el.clientWidth,
            ),
          ),
        ),
      )
      .toBe(0);

    const option = menu.getByRole("menuitemradio").first();
    const name = await option
      .locator(".px-menu__text")
      .evaluate((el) => el.childNodes[0]?.textContent ?? "");
    await option.click();
    await expect(menu).toHaveCount(0);
    await expect(agent).toHaveText(name);
    await pop.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(pop).toHaveCount(0);
    expect(fake.commands()).toEqual([]);
  });
});

test.describe(() => {
  test.use({ allowed: [/status of 422 /] });
  test("refused edit: error at the field, old value kept", async ({ fake, page }) => {
    fake.onCommand(() => ({
      status: 422,
      body: ruleError({ "size-not-allowed": { ty: "spec" } }),
    }));
    await open(page, fake, `/items/${ID}`, itemFor("in-progress", { id: ID, type: "spec" }));
    const size = value(page, "Size", "Not set");
    await size.click();
    await page
      .getByRole("menu", { name: "Size" })
      .getByRole("menuitemradio", { name: "Small", exact: true })
      .click();
    const row = page.locator(".px-kv").filter({ has: size });
    await expect(row.getByRole("alert")).toHaveText("A Spec is Small, Medium or Large.");
    await expect(size).toHaveText("Not set");
    expect(sent(fake, "edit-size")).toHaveLength(1);
  });
});

test("remote change while the Priority menu is open: note shows, menu stays, other rows keep their boxes", async ({
  fake,
  page,
}) => {
  await open(page, fake, `/items/${ID}`);
  const menu = page.getByRole("menu", { name: "Priority" });
  await value(page, "Priority", "Not set").click();
  await expect(menu).toBeVisible();
  const rows = () =>
    page
      .locator(".px-kv")
      .filter({ hasNot: page.getByRole("menu") })
      .evaluateAll((els) =>
        els.map((e) => {
          const r = e.getBoundingClientRect();
          return [r.x, r.y, r.width, r.height];
        }),
      );
  const before = await rows();
  fake.setItem({ ...itemFor("in-progress", { id: ID }), priority: "high" });
  fake.emit({ ...event(ID), id: { item: ID, key: "k-priority-remote", group: 0 } });
  await expect(page.getByText("Changed to High since you opened it.")).toBeVisible();
  await expect(menu).toBeVisible();
  await expect.poll(rows).toEqual(before);
});

test.describe(() => {
  test.beforeEach(({ isMobile }) => test.skip(!isMobile, "phone sheet"));
  test("phone: Skips sheet saves with Reason", async ({ fake, page }) => {
    await open(page, fake, `/items/${ID}`, itemFor("in-progress", { id: ID, type: "spec" }));
    await value(page, "Skips", "None").click();
    const sheet = page.getByRole("dialog", { name: "Skips" });
    await expect(sheet).toBeVisible();
    await sheet.locator("label.px-check", { hasText: "Skip Code Review" }).click();
    await expect(sheet.getByRole("checkbox", { name: "Skip Code Review" })).toBeChecked();
    await sheet.getByRole("textbox", { name: "Reason" }).fill("Done in review");
    await sheet.getByRole("button", { name: "Save", exact: true }).click();
    await expect(sheet).toHaveCount(0);
    await expect(value(page, "Skips", "Code Review")).toBeVisible();
    expect(sent(fake, "set-skips")).toEqual([
      expect.objectContaining({ skips: ["code-review"], reason: "Done in review" }),
    ]);
  });
});

for (const scheme of ["light", "dark"] as const) {
  test(`axe: Priority menu open, ${scheme}`, async ({ fake, page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await open(page, fake, `/items/${ID}`);
    await value(page, "Priority", "Not set").click();
    await expect(page.getByRole("menu", { name: "Priority" })).toBeVisible();
    await scan(page, scheme);
  });

  test(`axe: Skips save editor open, ${scheme}`, async ({ fake, page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await open(page, fake, `/items/${ID}`);
    await value(page, "Skips", "None").click();
    await expect(page.getByRole("dialog", { name: "Skips" })).toBeVisible();
    await scan(page, scheme);
  });
}

test("remote change, then a pick of the value at open: one edit-priority with it, the row shows it", async ({
  fake,
  page,
}) => {
  await open(page, fake, `/items/${ID}`, itemFor("in-progress", { id: ID, priority: "medium" }));
  await value(page, "Priority", "Medium").click();
  const menu = page.getByRole("menu", { name: "Priority" });
  await expect(menu).toBeVisible();
  fake.setItem(itemFor("in-progress", { id: ID, priority: "low" }));
  fake.emit({ ...event(ID), id: { item: ID, key: "k-priority-remote", group: 0 } });
  await expect(page.getByText("Changed to Low since you opened it.")).toBeVisible();
  await expect(menu.getByRole("menuitemradio", { name: "Low", exact: true })).toBeChecked();
  await menu.getByRole("menuitemradio", { name: "Medium", exact: true }).click();
  await expect(value(page, "Priority", "Medium")).toBeVisible();
  expect(sent(fake, "edit-priority")).toEqual([expect.objectContaining({ priority: "medium" })]);
});
