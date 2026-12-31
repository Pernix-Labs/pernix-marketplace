import type { Locator, Page, Route } from "@playwright/test";
import { AT, agentMatrix, boardOf, ONE_OFF, oneOff, SPEC, withProjects } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { choose, more } from "./menu";
import { expect, test } from "./test";

// The page clock is stopped, so what the app defers past a paint runs only in `later`.
const later = (page: Page) => page.clock.runFor(1_000);

async function open(page: Page, fake: Fake, path: string, ready: Locator) {
  await page.clock.install();
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(ready).toBeVisible();
  await expect(page.locator('main [aria-busy="true"]')).toHaveCount(0);
  await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1_000);
}

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

async function editForm(page: Page, fake: Fake, agent: string | null) {
  fake.setSystem(withProjects());
  fake.setItem({ ...oneOff, agent, model: null });
  await open(page, fake, `/items/${ONE_OFF}/edit`, button(page, "Agent"));
}

async function press(page: Page, at: Locator) {
  await at.scrollIntoViewIfNeeded();
  await at.hover();
  await page.mouse.down();
}

test.describe("desktop popups", () => {
  test.skip(({ isMobile }) => isMobile, "phones use sheets");

  test("a closing popover leaves focus in the menu opened after it", async ({ fake, page }) => {
    await editForm(page, fake, "claude");
    await button(page, "Add dependency").click();
    await later(page);
    await press(page, button(page, "Agent"));
    await page.mouse.up();
    const menu = page.getByRole("menu", { name: "Agent" });
    await expect(menu).toBeVisible();
    await later(page);
    await expect(menu.locator(":focus")).toBeAttached();
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
    await expect(button(page, "Agent")).toBeFocused();
  });

  for (const first of ["Add dependency", "Effort"])
    test(`a slow press on a select opens it while ${first} is open`, async ({ fake, page }) => {
      await page.setViewportSize({ width: 1440, height: 420 });
      await editForm(page, fake, "claude");
      await button(page, first).click();
      await later(page);
      await button(page, "Agent").evaluate((e) => e.scrollIntoView({ block: "end" }));
      await press(page, button(page, "Agent"));
      await later(page);
      await page.mouse.up();
      await expect(page.getByRole("menu", { name: "Agent" })).toBeVisible();
    });

  test("Escape closes a popover at once", async ({ fake, page }) => {
    await editForm(page, fake, "claude");
    await button(page, "Add dependency").click();
    await expect(page.locator(".px-popover")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator(".px-popover")).toHaveCount(0);
    await expect(button(page, "Add dependency")).toBeFocused();
  });

  test("a chosen dependency leaves focus in the menu opened after it", async ({ fake, page }) => {
    await editForm(page, fake, "claude");
    await button(page, "Add dependency").click();
    await later(page);
    await page.locator(".px-popover").getByRole("option").first().click();
    await button(page, "Agent").click();
    const menu = page.getByRole("menu", { name: "Agent" });
    await later(page);
    await expect(menu.locator(":focus")).toBeAttached();
  });

  test("a press outside closes a board filter at once", async ({ fake, page }) => {
    const type = page.locator(".px-fb-anchor").getByRole("button", { name: /^Type/ });
    await open(page, fake, "/board", type);
    await type.click();
    await expect(page.locator(".px-popover")).toBeVisible();
    await page.locator(".px-fb-count").click();
    await expect(page.locator(".px-popover")).toHaveCount(0);
  });

  test("Escape closes a menu after a click on its heading", async ({ fake, page }) => {
    await open(page, fake, "/board", button(page, "Account menu"));
    await button(page, "Account menu").click();
    const menu = page.getByRole("menu", { name: "Account menu" });
    await menu.locator(".px-menu__label").click();
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
  });

  test("Escape closes Move to at once", async ({ fake, page }) => {
    fake.setBoard(boardOf(6));
    // The moves stay unread, so no second render runs the deferred work early.
    await page.route("**/api/items/*", () => {});
    const card = page.locator(".px-col .px-card").first();
    await open(page, fake, "/board", card);
    const menu = page.getByRole("menu", { name: "Move to" });
    await card.locator(".px-card__link").press("m");
    await expect(menu).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
    await expect(card.locator(".px-card__link")).toBeFocused();
  });

  const chip = (page: Page, name: string) =>
    page.locator(".px-fb-anchor").getByRole("button", { name: new RegExp(`^${name}`) });

  for (const [name, path, row] of [
    ["Type", "/board?type=spike", "Spike"],
    ["Project", "/board?project=alpha", "Alpha Project"],
  ])
    test(`Escape closes the ${name} filter after its focused row goes`, async ({ fake, page }) => {
      fake.setSystem(withProjects());
      await open(page, fake, path, chip(page, name));
      await chip(page, name).click();
      const popover = page.locator(".px-popover");
      const box = popover.getByRole("checkbox", { name: row, exact: true });
      await box.focus();
      await page.keyboard.press("Space");
      await expect(popover.locator(":focus")).toHaveCount(0);
      await page.keyboard.press("Escape");
      await expect(popover).toHaveCount(0);
      await expect(chip(page, name)).toBeFocused();
    });

  // Holds the page's status read. Its 401 opens the session dialog at once: no dropped stream, no retry timer.
  async function holdSession(page: Page) {
    let hold = (_: Route) => {};
    const held = new Promise<Route>((ok) => {
      hold = ok;
    });
    await page.route("**/api/system", (route) => hold(route));
    const json = { kind: "auth", detail: { auth: "session-ended" }, message: "Session ended." };
    return async () => (await held).fulfill({ status: 401, json });
  }

  test("Escape closes only the dialog over a popover", async ({ fake, page }) => {
    const endSession = await holdSession(page);
    await open(page, fake, "/board", chip(page, "Type"));
    await chip(page, "Type").click();
    const popover = page.locator(".px-popover");
    await expect(popover).toBeVisible();
    await endSession();
    const dialog = page.locator(".px-dialog");
    await expect(dialog).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement).blur());
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(popover).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement).blur());
    await page.keyboard.press("Escape");
    await expect(popover).toHaveCount(0);
  });

  test("Escape closes a popover after a dialog over it left the focus on the heading", async ({
    fake,
    page,
  }) => {
    const endSession = await holdSession(page);
    await open(page, fake, "/board?type=spike", chip(page, "Type"));
    await chip(page, "Type").click();
    const popover = page.locator(".px-popover");
    await popover.getByRole("checkbox", { name: "Spike", exact: true }).focus();
    await page.keyboard.press("Space");
    await expect(popover.locator(":focus")).toHaveCount(0);
    await endSession();
    const dialog = page.locator(".px-dialog");
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(popover).toBeVisible();
    await expect(page.locator("main h1")).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(popover).toHaveCount(0);
    await expect(page.locator("main h1")).toBeFocused();
  });

  test("Escape in the search box closes an open filter", async ({ fake, page }) => {
    await open(page, fake, "/board", chip(page, "Type"));
    await chip(page, "Type").click();
    const popover = page.locator(".px-popover");
    await popover.getByRole("button", { name: "Done" }).focus();
    await page.keyboard.press("/");
    const search = page.locator(".px-fb-bar > .px-fb-search input");
    await expect(search).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(popover).toHaveCount(0);
    await expect(search).toBeFocused();
  });

  for (const name of ["Type", "Account menu"])
    test(`Escape on the ${name} button closes its popup`, async ({ fake, page }) => {
      const opener = name === "Type" ? chip(page, name) : button(page, name);
      await open(page, fake, "/board", opener);
      await opener.click();
      const popup = page.locator(".px-popover, .px-menu");
      await expect(popup).toBeVisible();
      await press(page, opener);
      await page.mouse.move(700, 600);
      await page.mouse.up();
      await expect(opener).toBeFocused();
      await expect(popup).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(popup).toHaveCount(0);
      await expect(opener).toBeFocused();
    });

  test("Escape closes Move to and leaves the filter opened before it", async ({ fake, page }) => {
    fake.setBoard(boardOf(6));
    const card = page.locator(".px-col .px-card").first();
    await open(page, fake, "/board", card);
    await chip(page, "Type").click();
    const popover = page.locator(".px-popover");
    await expect(popover).toBeVisible();
    await card.locator(".px-card__link").press("m");
    const menu = page.getByRole("menu", { name: "Move to" });
    await expect(menu).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
    await expect(popover).toBeVisible();
    await expect(card.locator(".px-card__link")).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(popover).toHaveCount(0);
    await expect(card.locator(".px-card__link")).toBeFocused();
  });

  test("Escape closes a menu and keeps the lines chosen for a note", async ({ fake, page }) => {
    const line = button(page, "Line 3");
    await open(page, fake, `/items/${SPEC}/attachments/${AT.design}`, line);
    await line.click();
    const plus = page.locator('button[aria-label^="Add note on"]');
    await expect(plus).toHaveCount(1);
    await button(page, "Account menu").click();
    const menu = page.getByRole("menu", { name: "Account menu" });
    await expect(menu).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
    await expect(plus).toHaveCount(1);
    await page.keyboard.press("Escape");
    await expect(plus).toHaveCount(0);
  });

  test("an empty board filter says why", async ({ fake, page }) => {
    fake.setSystem(withProjects());
    fake.setBoard({ ...boardOf(0), entries: [] });
    await open(page, fake, "/board?type=spike", chip(page, "Project"));
    const popover = page.locator(".px-popover");
    for (const [name, why] of [
      ["Project", "No projects with items"],
      ["Repo", "No repos with items"],
    ]) {
      await chip(page, name).click();
      await expect(popover.locator(".px-fb-note")).toHaveText(why);
      await page.keyboard.press("Escape");
      await expect(popover).toHaveCount(0);
    }
  });

  test("Move to gives focus back when its click did not focus it", async ({ fake, page }) => {
    await clickLikeSafari(page);
    fake.setItem(oneOff);
    await open(page, fake, `/items/${ONE_OFF}`, more(page));
    await choose(page, "Move to…");
    const menu = page.getByRole("menu", { name: "Move to" });
    await expect(menu).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
    await expect(more(page)).toBeFocused();
  });
});

test("an empty Model menu says why and Escape closes it", async ({ fake, page }) => {
  await editForm(page, fake, null);
  await button(page, "Model").click();
  const menu = page.getByRole("menu", { name: "Model" });
  await expect(menu).toHaveText("Choose an agent first");
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  await expect(button(page, "Model")).toBeFocused();
});

test("an empty Agent menu says why", async ({ fake, page }) => {
  fake.onAgents(() => ({ status: 200, body: agentMatrix("unavailable") }));
  await editForm(page, fake, null);
  await button(page, "Agent").click();
  await expect(page.getByRole("menu", { name: "Agent" })).toHaveText("No agents from Orca yet");
});

test("the Repo menu without a project says why", async ({ fake, page }) => {
  fake.setSystem(withProjects());
  await open(page, fake, "/items/new", button(page, "Repo"));
  await button(page, "Repo").click();
  await expect(page.getByRole("menu", { name: "Repo" })).toHaveText("Choose a project first");
});

test("the Repo menu of a project without repos says so", async ({ fake, page }) => {
  fake.setSystem(withProjects());
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board?project=alpha");
  await button(page, "New item").click();
  await page.getByRole("link", { name: "Create manually" }).click();
  await button(page, "Repo").click();
  await expect(button(page, "Project")).toHaveText("Alpha Project");
  await expect(page.getByRole("menu", { name: "Repo" })).toHaveText("This project has no repos");
});

test("the Model menu of a saved agent does not blame Orca for an unread list", async ({
  fake,
  page,
}) => {
  fake.onAgents(() => ({ status: 200, body: agentMatrix("unavailable") }));
  await editForm(page, fake, "claude");
  await button(page, "Model").click();
  await expect(page.getByRole("menu", { name: "Model" })).toHaveText("No agents from Orca yet");
});

test("the dependency picker says when the items are not read", async ({ fake, page }) => {
  await page.route("**/api/board*", () => {});
  fake.setItem(oneOff);
  await open(page, fake, `/items/${ONE_OFF}/edit`, button(page, "Add dependency"));
  await button(page, "Add dependency").click();
  await expect(page.locator(".px-deps-pick__none")).toHaveText("Not loaded yet");
});

// What WebKit does on a click: a button takes no focus, its nearest focusable ancestor does.
const clickLikeSafari = (page: Page) =>
  page.addInitScript(() =>
    document.addEventListener("mousedown", (e) => {
      const b = (e.target as Element).closest("button");
      if (!b) return;
      e.preventDefault();
      const up = b.parentElement?.closest<HTMLElement>("[tabindex], a[href]");
      if (up) up.focus({ preventScroll: true });
      else (document.activeElement as HTMLElement | null)?.blur();
    }),
  );

for (const name of ["Agent", "Model", "Effort", "Add dependency"])
  test(`${name} gets focus back when its click did not focus it`, async ({ fake, page }) => {
    await clickLikeSafari(page);
    await editForm(page, fake, "claude");
    await button(page, name).click();
    const popup = page.locator(".px-menu, .px-popover, .px-sheet");
    await expect(popup.first()).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(popup).toHaveCount(0);
    await expect(button(page, name)).toBeFocused();
  });
