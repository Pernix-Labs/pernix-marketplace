import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import { AT, SPEC } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const ITEM = `/items/${SPEC}`;
const BASE = `${ITEM}/docs`;

async function signIn(page: Page, fake: Fake, path: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

const docsDialog = (page: Page) =>
  page.getByRole("dialog", { name: /^(Requirements|Design|Tasks)$/ });
const tab = (page: Page) =>
  page.getByRole("navigation", { name: "Item" }).getByRole("link", { name: "Docs", exact: true });
const heading = (page: Page) => page.locator('main h1[tabindex="-1"]');
const body = (page: Page) => page.locator(".px-docs__body");
const len = (page: Page) => page.evaluate(() => history.length);
const inert = (page: Page, sel: string) =>
  page.locator(sel).evaluate((el) => el.closest("[inert]") !== null);

test("deep link opens the dialog over the item page; Escape goes to the item, focus on its heading", async ({
  fake,
  page,
}) => {
  await signIn(page, fake, `${BASE}?doc=design`);
  await expect(docsDialog(page)).toHaveAccessibleName("Design");
  await expect(body(page).locator("h1")).toHaveText("design.md");
  await expect(tab(page)).toHaveAttribute("aria-current", "page");
  expect(await inert(page, ".px-item__tabs")).toBe(true);
  expect(await inert(page, ".px-item__main")).toBe(true);
  await page.keyboard.press("Escape");
  await expect(docsDialog(page)).toHaveCount(0);
  await expect(page).toHaveURL(ITEM);
  await expect(heading(page)).toBeFocused();
  expect(await inert(page, ".px-item__tabs")).toBe(false);
});

test("opened from the tab: Close is Back, focus returns to the tab", async ({ fake, page }) => {
  await signIn(page, fake, ITEM);
  await expect(heading(page)).toBeVisible();
  const before = await len(page);
  await tab(page).focus();
  await page.keyboard.press("Enter");
  await expect(docsDialog(page)).toBeVisible();
  await expect(page).toHaveURL(BASE);
  expect(await len(page)).toBe(before + 1);
  await docsDialog(page).getByRole("button", { name: "Close" }).click();
  await expect(docsDialog(page)).toHaveCount(0);
  await expect(page).toHaveURL(ITEM);
  await expect(tab(page)).toBeFocused();
  expect(await len(page)).toBe(before + 1);
  await page.goForward();
  await expect(docsDialog(page)).toBeVisible();
});

test("opened from the tab, doc switch keeps the dialog and replaces the URL; Close goes Back", async ({
  fake,
  page,
}) => {
  await signIn(page, fake, ITEM);
  await expect(heading(page)).toBeVisible();
  await tab(page).click();
  await expect(docsDialog(page)).toHaveAccessibleName("Design");
  const open = await len(page);
  await docsDialog(page)
    .getByRole("navigation", { name: "Spec docs" })
    .getByRole("link", { name: /Tasks/ })
    .click();
  await expect(page).toHaveURL(`${BASE}?doc=tasks`);
  await expect(docsDialog(page)).toHaveAccessibleName("Tasks");
  await expect(body(page).locator("h1")).toHaveText("tasks.md");
  expect(await len(page)).toBe(open);
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL(ITEM);
  await expect(docsDialog(page)).toHaveCount(0);
  expect(await len(page)).toBe(open);
});

test("direct load, doc switch, close: replaced by the item page and the page stays in Pernix", async ({
  fake,
  page,
}) => {
  await signIn(page, fake, `${BASE}?doc=requirements`);
  await expect(docsDialog(page)).toHaveAccessibleName("Requirements");
  const open = await len(page);
  await docsDialog(page)
    .getByRole("navigation", { name: "Spec docs" })
    .getByRole("link", { name: /Design/ })
    .click();
  await expect(page).toHaveURL(`${BASE}?doc=design`);
  await docsDialog(page).getByRole("button", { name: "Close" }).click();
  await expect(page).toHaveURL(ITEM);
  await expect(docsDialog(page)).toHaveCount(0);
  await expect(heading(page)).toBeFocused();
  expect(await len(page)).toBe(open);
});

test("body click opens the annotate view and closes the dialog (D5)", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "the body click is a desktop pointer shortcut");
  await signIn(page, fake, `${BASE}?doc=design`);
  await body(page).locator("h1").click();
  await expect(page).toHaveURL(`${ITEM}/attachments/${AT.design}`);
  await expect(docsDialog(page)).toHaveCount(0);
});

test("backdrop click closes the dialog (R4.3)", async ({ fake, page, isMobile }) => {
  test.skip(isMobile, "the full-height sheet has no backdrop");
  await signIn(page, fake, `${BASE}?doc=design`);
  await expect(body(page).locator("h1")).toHaveText("design.md");
  await page.mouse.click(4, 4);
  await expect(docsDialog(page)).toHaveCount(0);
  await expect(page).toHaveURL(ITEM);
});

test("Escape in an Approve confirm closes only the confirm (R4.8)", async ({ fake, page }) => {
  await signIn(page, fake, `${BASE}?doc=design`);
  await expect(body(page).locator("h1")).toHaveText("design.md");
  await page.getByRole("button", { name: "Approve", exact: true }).click();
  const confirm = page.getByRole("dialog", { name: "Approve Design?" });
  await expect(confirm).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(confirm).toHaveCount(0);
  await expect(docsDialog(page)).toBeVisible();
  await expect(page).toHaveURL(`${BASE}?doc=design`);
  // The confirm left the modal stack: the dialog answers Escape again.
  await page.keyboard.press("Escape");
  await expect(docsDialog(page)).toHaveCount(0);
  await expect(page).toHaveURL(ITEM);
});

test("browser Back while the dialog is open shows the item page", async ({ fake, page }) => {
  await signIn(page, fake, ITEM);
  await expect(heading(page)).toBeVisible();
  await tab(page).click();
  await expect(docsDialog(page)).toBeVisible();
  await page.goBack();
  await expect(docsDialog(page)).toHaveCount(0);
  await expect(page).toHaveURL(ITEM);
  expect(await inert(page, ".px-item__tabs")).toBe(false);
});

test("an in-doc #anchor adds no entry, so Close still goes Back to the item page", async ({
  fake,
  page,
}) => {
  fake.setRendered(SPEC, AT.design, {
    html: '<div data-l="1-1">\n<p><a href="#end">to end</a></p>\n</div>\n<div data-l="2-2">\n<h2 id="end">End</h2>\n</div>\n',
    lines: 2,
  });
  await signIn(page, fake, ITEM);
  await expect(heading(page)).toBeVisible();
  const before = await len(page);
  await tab(page).click();
  await body(page).getByRole("link", { name: "to end" }).click();
  await expect(page).toHaveURL(`${BASE}#end`);
  expect(await len(page)).toBe(before + 1);
  await docsDialog(page).getByRole("button", { name: "Close" }).click();
  await expect(docsDialog(page)).toHaveCount(0);
  await expect(page).toHaveURL(ITEM);
});

test("an in-doc #anchor scrolls only inside the dialog, a malformed % falls back to the raw id", async ({
  fake,
  page,
}) => {
  fake.setRendered(SPEC, AT.design, {
    html: '<div data-l="1-1">\n<p><a href="#end">to end</a> <a href="#50%off">to off</a></p>\n</div>\n<div data-l="2-2">\n<h2 id="end">End</h2>\n<h2 id="50%off">Off</h2>\n</div>\n',
    lines: 2,
  });
  const errors: Error[] = [];
  page.on("pageerror", (e) => errors.push(e));
  await signIn(page, fake, BASE);
  await expect(docsDialog(page)).toBeVisible();
  const hits = await page.evaluateHandle(() => {
    const seen: string[] = [];
    const twin = document.createElement("h2");
    twin.id = "end";
    document.querySelector(".px-item__main")?.prepend(twin);
    Element.prototype.scrollIntoView = function () {
      seen.push(`${this.id}:${this.closest(".px-docs-dialog") ? "dialog" : "page"}`);
    };
    return seen;
  });
  await body(page).getByRole("link", { name: "to end" }).click();
  await expect(page).toHaveURL(`${BASE}#end`);
  await body(page).getByRole("link", { name: "to off" }).click();
  await expect(page).toHaveURL(`${BASE}#50%off`);
  expect(await hits.evaluate((s) => s)).toEqual(["end:dialog", "50%off:dialog"]);
  expect(errors).toEqual([]);
});

test("a tab switch outside the dialog still moves focus to the heading", async ({ fake, page }) => {
  await signIn(page, fake, ITEM);
  await expect(heading(page)).toBeVisible();
  await page
    .getByRole("navigation", { name: "Item" })
    .getByRole("link", { name: /^Threads/ })
    .click();
  await expect(page).toHaveURL(`${ITEM}/threads`);
  await expect(heading(page)).toBeFocused();
});

test("a spec doc with frontmatter shows no status: text (R3.4 over F2)", async ({ fake, page }) => {
  // The daemon drops the leading YAML block of a markdown attachment: the body starts after it.
  fake.setRendered(SPEC, AT.design, {
    html: '<div data-l="7-7">\n<h1>design.md</h1>\n</div>\n<div data-l="9-9">\n<p>Body</p>\n</div>\n',
    lines: 9,
  });
  await signIn(page, fake, `${BASE}?doc=design`);
  await expect(body(page).getByText("Body")).toBeVisible();
  await expect(docsDialog(page).getByText(/status:/)).toHaveCount(0);
});

test("dialog sizes: at most 960 px on desktop, full-height bottom sheet at 375 px (R4.5, R4.9)", async ({
  fake,
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signIn(page, fake, `${BASE}?doc=design`);
  const box = await docsDialog(page).boundingBox();
  expect(box?.width).toBeLessThanOrEqual(960);
  await expect(page.locator(".px-dialog--lg")).toBeVisible();
  await page.setViewportSize({ width: 375, height: 800 });
  const sheet = page.locator(".px-sheet.px-sheet--full");
  await expect(sheet).toBeVisible();
  await expect(sheet).toHaveAccessibleName("Design");
  const s = await sheet.boundingBox();
  expect(Math.round(s?.height ?? 0)).toBe(800);
});

test("axe: the open dialog is clean", async ({ fake, page }) => {
  await signIn(page, fake, `${BASE}?doc=design`);
  await expect(body(page).locator("h1")).toHaveText("design.md");
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" "))}`)).toEqual([]);
});
