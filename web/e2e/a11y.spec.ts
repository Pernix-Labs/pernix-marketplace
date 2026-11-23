import type { Page } from "@playwright/test";
import { createRefused, itemFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test } from "./test";

async function ready(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

test("skip link is the first Tab stop and moves focus to main", async ({ fake, page }) => {
  await ready(page, fake);
  await page.keyboard.press("Tab");
  const skip = page.getByRole("link", { name: "Skip to content" });
  await expect(skip).toBeFocused();
  await expect(skip).toBeInViewport();
  await page.keyboard.press("Enter");
  await expect(page.locator("#main")).toBeFocused();
});

test("Tab order through the header and navigation", async ({ fake, page }, info) => {
  await ready(page, fake);
  const order =
    info.project.name === "mobile"
      ? ["Skip to content", "New item", "Board", "Needs you", "Project", "System"]
      : ["Skip to content", "Board", "Needs you", "Project", "System", "New item", "Account menu"];
  const inMain = () => page.evaluate(() => document.activeElement?.closest("main") != null);
  for (const name of order) {
    await page.keyboard.press("Tab");
    for (let i = 0; i < 100 && (await inMain()); i++) await page.keyboard.press("Tab");
    await expect(page.locator(":focus")).toHaveAccessibleName(new RegExp(`^${name}`));
  }
});

test("account menu: focus inside, arrows, Escape and Tab close it, focus returns", async ({
  fake,
  page,
}, info) => {
  test.skip(info.project.name === "mobile", "the account menu is desktop only");
  await ready(page, fake);
  const button = page.getByRole("button", { name: "Account menu" });
  await button.focus();
  await page.keyboard.press("Enter");
  const menu = page.getByRole("menu", { name: "Account menu" });
  await expect(menu).toBeVisible();
  await expect(button).toHaveAttribute("aria-expanded", "true");
  await expect(menu.getByRole("menuitemradio", { name: "System" })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(menu.getByRole("menuitem", { name: "Copy pernix open" })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(menu.getByRole("menuitemradio", { name: "Light" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  await expect(button).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(menu).toBeVisible();
  await expect(menu.getByRole("menuitemradio", { name: "System" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(menu).toHaveCount(0);
});

test("account menu: clicking the avatar again closes it", async ({ fake, page }, info) => {
  test.skip(info.project.name === "mobile", "the account menu is desktop only");
  await ready(page, fake);
  const button = page.getByRole("button", { name: "Account menu" });
  await button.click();
  await expect(page.getByRole("menu", { name: "Account menu" })).toBeVisible();
  await button.click();
  await expect(page.getByRole("menu", { name: "Account menu" })).toHaveCount(0);
  await expect(button).toHaveAttribute("aria-expanded", "false");
});

test("session dialog traps focus, Escape closes, focus returns", async ({ fake, page }) => {
  await ready(page, fake);
  await page.keyboard.press("Tab");
  const skip = page.getByRole("link", { name: "Skip to content" });
  await expect(skip).toBeFocused();
  fake.endSessions();
  const dialog = page.getByRole("dialog", { name: "Your session ended" });
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveAttribute("aria-modal", "true");
  for (const key of ["Tab", "Tab", "Tab", "Shift+Tab", "Shift+Tab", "Shift+Tab"]) {
    await page.keyboard.press(key);
    expect(await dialog.evaluate((d) => d.contains(document.activeElement))).toBe(true);
  }
  expect(await page.locator(".px-header").evaluate((h) => h.closest("[inert]") !== null)).toBe(
    true,
  );
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(skip).toBeFocused();
});

test("landmarks and named controls", async ({ fake, page }) => {
  await ready(page, fake);
  await expect(page.getByRole("banner")).toHaveCount(1);
  await expect(page.getByRole("main")).toHaveCount(1);
  await expect(page.getByRole("navigation")).toHaveCount(1);
  await expect(page.getByRole("navigation", { name: "Main" })).toHaveCount(1);
  const controls = page.locator("button, a[href]");
  expect(await controls.count()).toBeGreaterThan(0);
  for (const el of await controls.all()) await expect(el).toHaveAccessibleName(/\S/);
});

test("no horizontal scroll at 1440, 960, 800, 640, 393 and 320", async ({ fake, page }) => {
  await ready(page, fake);
  for (const width of [1440, 960, 800, 640, 393, 320]) {
    await page.setViewportSize({ width, height: 900 });
    // useMobile switches layouts at 640 px one effect after the resize.
    await expect(page.locator(width < 640 ? ".px-mhead" : ".px-topbar")).toBeVisible();
    const [scroll, inner] = await page.evaluate(() => [
      document.documentElement.scrollWidth,
      innerWidth,
    ]);
    expect(scroll, `scrollWidth at ${width}`).toBeLessThanOrEqual(inner);
  }
});

test.describe("item form", () => {
  const ID = "it_0000000001";
  const EDIT = `/items/${ID}/edit`;
  const title = (page: Page) => page.getByLabel("Title", { exact: true });
  const select = (page: Page, field: string) =>
    page.locator(`[data-field="${field}"] button.px-select`);
  const formBanner = (page: Page) => page.locator(".px-form__banner");

  async function open(page: Page, fake: Fake, path = "/items/new") {
    fake.setItem(itemFor("planned", { id: ID, title: "Edit me", assignee: "none" }));
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(path);
    await expect(title(page)).toBeVisible();
  }

  test("every control is labelled; helpers are linked by aria-describedby", async ({
    fake,
    page,
  }) => {
    await open(page, fake);
    const controls = page.locator(
      "main :is(input:not([type=hidden]), textarea, button, [role=switch], a[href])",
    );
    expect(await controls.count()).toBeGreaterThan(0);
    for (const el of await controls.all()) await expect(el).toHaveAccessibleName(/\S/);
    for (const el of await page.locator("main [aria-describedby]").all()) {
      for (const id of ((await el.getAttribute("aria-describedby")) ?? "").split(/\s+/))
        await expect(page.locator(`[id="${id}"]`), `described by #${id}`).toHaveCount(1);
    }
  });

  test("refused create: aria-invalid, described error, banner focus and field links", async ({
    fake,
    context,
  }) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    fake.onCreate(() => ({ status: 409, body: createRefused(["title-valid", "model-set"]) }));
    await open(page, fake);
    await page.getByRole("button", { name: "Create item" }).click();
    const alert = formBanner(page).getByRole("alert");
    await expect(formBanner(page)).toBeFocused();
    await expect(alert).toContainText("2 fields need a fix");
    await expect(title(page)).toHaveAttribute("aria-invalid", "true");
    await expect(title(page)).toHaveAccessibleDescription(
      "A title is required. Up to 120 characters.",
    );
    await alert.getByRole("button", { name: "Title" }).click();
    await expect(title(page)).toBeFocused();
    await alert.getByRole("button", { name: "Model" }).click();
    expect(
      await page.evaluate(() => document.activeElement?.closest('[data-field="model"]') != null),
    ).toBe(true);
    expect(errors.filter((e) => !e.includes("status of 409 (Conflict)"))).toEqual([]);
  });

  test("Type radios change with arrow keys", async ({ fake, page }) => {
    await open(page, fake);
    const oneOff = page.getByRole("radio", { name: "One-Off" });
    const spec = page.getByRole("radio", { name: "Spec" });
    await oneOff.focus();
    await page.keyboard.press("ArrowRight");
    await expect(spec).toBeFocused();
    await expect(spec).toBeChecked();
    await page.keyboard.press("ArrowLeft");
    await expect(oneOff).toBeFocused();
    await expect(oneOff).toBeChecked();
  });

  test("Auto Merge is a switch toggled by Space", async ({ fake, page }) => {
    await open(page, fake);
    await page.getByRole("radio", { name: "Spec" }).check();
    const merge = page.getByRole("switch", { name: "Auto Merge" });
    await expect(merge).toHaveAttribute("aria-checked", "false");
    await merge.focus();
    await page.keyboard.press(" ");
    await expect(merge).toHaveAttribute("aria-checked", "true");
  });

  test("Escape closes a Select and the Deps picker, focus returns to the trigger", async ({
    fake,
    page,
  }) => {
    await open(page, fake);
    const project = select(page, "project");
    await project.click();
    await expect(page.getByRole("menuitemradio", { name: "pernix", exact: true })).toBeVisible();
    // The menu (desktop) or sheet (mobile) takes focus one effect after it paints.
    await expect(project).not.toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menuitemradio")).toHaveCount(0);
    await expect(project).toBeFocused();

    const add = page.getByRole("button", { name: "Add dependency" });
    await add.click();
    await expect(page.getByRole("listbox", { name: "Add dependency" })).toBeVisible();
    await expect(add).not.toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("listbox", { name: "Add dependency" })).toHaveCount(0);
    await expect(add).toBeFocused();
  });

  test("Escape closes the Discard dialog, focus returns to Cancel", async ({ fake, page }) => {
    await open(page, fake, EDIT);
    await expect(title(page)).toHaveValue("Edit me");
    await title(page).fill("Changed");
    const cancel = page.getByRole("button", { name: "Cancel" });
    await cancel.click();
    const dialog = page.getByRole("dialog", { name: "Discard changes?" });
    await expect(dialog.getByRole("button", { name: "Keep editing" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(cancel).toBeFocused();
    await expect(page).toHaveURL(EDIT);
    await expect(title(page)).toHaveValue("Changed");
  });

  for (const path of ["/items/new", EDIT]) {
    test(`${path}: no horizontal scroll at 1440, 393 and 320`, async ({ fake, page }) => {
      await open(page, fake, path);
      for (const width of [1440, 393, 320]) {
        await page.setViewportSize({ width, height: 900 });
        await expect(page.locator(width < 640 ? ".px-mhead" : ".px-topbar")).toBeVisible();
        await expect(title(page)).toBeVisible();
        const [scroll, inner] = await page.evaluate(() => [
          document.documentElement.scrollWidth,
          innerWidth,
        ]);
        expect(scroll, `scrollWidth at ${width}`).toBeLessThanOrEqual(inner);
      }
    });
  }
});
