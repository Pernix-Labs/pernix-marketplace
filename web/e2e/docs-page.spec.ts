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

const docsPage = (page: Page) => page.getByRole("region", { name: "Docs" });
const tabs = (page: Page) => page.getByRole("navigation", { name: "Item" });
const tab = (page: Page) => tabs(page).getByRole("link", { name: "Docs", exact: true });
const heading = (page: Page) => page.locator('main h1[tabindex="-1"]');
const body = (page: Page) => page.locator(".px-docs__body");
const len = (page: Page) => page.evaluate(() => history.length);
const inert = (page: Page, sel: string) =>
  page.locator(sel).evaluate((el) => el.closest("[inert]") !== null);

test("deep link opens the Docs page under the tabs; no dialog", async ({ fake, page }) => {
  await signIn(page, fake, `${BASE}?doc=design`);
  await expect(docsPage(page)).toBeVisible();
  await expect(body(page).locator("h1")).toHaveText("design.md");
  await expect(tab(page)).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect(await inert(page, ".px-item__tabs")).toBe(false);
});

test("the Docs tab is a push: focus on the item heading, Back returns to the item page", async ({
  fake,
  page,
}) => {
  await signIn(page, fake, ITEM);
  await expect(heading(page)).toBeVisible();
  const before = await len(page);
  await tab(page).click();
  await expect(page).toHaveURL(BASE);
  await expect(docsPage(page)).toBeVisible();
  await expect(heading(page)).toBeFocused();
  expect(await len(page)).toBe(before + 1);
  await page.goBack();
  await expect(page).toHaveURL(ITEM);
  await expect(docsPage(page)).toHaveCount(0);
});

test("a doc switch replaces the URL: no entry added, Back leaves the Docs page", async ({
  fake,
  page,
}) => {
  await signIn(page, fake, ITEM);
  await expect(heading(page)).toBeVisible();
  await tab(page).click();
  await expect(body(page).locator("h1")).toHaveText("design.md");
  const open = await len(page);
  await docsPage(page)
    .getByRole("navigation", { name: "Spec docs" })
    .getByRole("link", { name: /Tasks/ })
    .click();
  await expect(page).toHaveURL(`${BASE}?doc=tasks`);
  await expect(body(page).locator("h1")).toHaveText("tasks.md");
  expect(await len(page)).toBe(open);
  await page.goBack();
  await expect(page).toHaveURL(ITEM);
});

test("browser Forward returns to the Docs page", async ({ fake, page }) => {
  await signIn(page, fake, ITEM);
  await expect(heading(page)).toBeVisible();
  await tab(page).click();
  await expect(docsPage(page)).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(ITEM);
  await page.goForward();
  await expect(page).toHaveURL(BASE);
  await expect(docsPage(page)).toBeVisible();
});

test("direct load, doc switch, Overview, Back: the switched doc is still the entry", async ({
  fake,
  page,
}) => {
  await signIn(page, fake, `${BASE}?doc=design`);
  await expect(body(page).locator("h1")).toHaveText("design.md");
  await docsPage(page)
    .getByRole("navigation", { name: "Spec docs" })
    .getByRole("link", { name: /Requirements/ })
    .click();
  await expect(page).toHaveURL(`${BASE}?doc=requirements`);
  await tabs(page).getByRole("link", { name: "Overview" }).click();
  await expect(page).toHaveURL(ITEM);
  await page.goBack();
  await expect(page).toHaveURL(`${BASE}?doc=requirements`);
  await expect(body(page).locator("h1")).toHaveText("requirements.md");
});

test("a doc switch keeps focus on the switch link", async ({ fake, page }) => {
  await signIn(page, fake, `${BASE}?doc=design`);
  await expect(body(page).locator("h1")).toHaveText("design.md");
  const link = docsPage(page)
    .getByRole("navigation", { name: "Spec docs" })
    .getByRole("link", { name: /Tasks/ });
  await link.click();
  await expect(page).toHaveURL(`${BASE}?doc=tasks`);
  await expect(link).toBeFocused();
});

test("the doc indicators are pip links beside the Docs tab, not inside it", async ({
  fake,
  page,
  isMobile,
}) => {
  await signIn(page, fake, ITEM);
  await expect(heading(page)).toBeVisible();
  const docsTab = tab(page);
  expect(await docsTab.evaluate((el) => el.querySelector("a"))).toBeNull();
  const req = tabs(page).getByRole("link", { name: "Requirements, approved" });
  await expect(req).toHaveAttribute("href", `${BASE}?doc=requirements`);
  await expect(tabs(page).getByRole("link", { name: /^Design, / })).toHaveAttribute(
    "href",
    `${BASE}?doc=design`,
  );
  await expect(page.locator(".px-ihead__meta .px-pip")).toHaveCount(0);
  await docsTab.focus();
  await page.keyboard.press("Tab");
  await expect(req).toBeFocused();
  expect(await req.evaluate((el) => getComputedStyle(el).outlineStyle)).not.toBe("none");
  if (isMobile) {
    const box = await req.boundingBox();
    expect(box?.width ?? 0).toBeGreaterThanOrEqual(44);
    expect(box?.height ?? 0).toBeGreaterThanOrEqual(44);
    const hits = await Promise.all(
      [docsTab, ...(await tabs(page).locator(".px-tabs__pip").all())].map((l) => l.boundingBox()),
    );
    const apart = (a: (typeof hits)[number], b: (typeof hits)[number]) =>
      !a ||
      !b ||
      a.x + a.width <= b.x ||
      b.x + b.width <= a.x ||
      a.y + a.height <= b.y ||
      b.y + b.height <= a.y;
    for (let i = 0; i < hits.length; i++)
      for (let j = i + 1; j < hits.length; j++)
        expect(apart(hits[i], hits[j]), `touch boxes ${i} and ${j} overlap`).toBe(true);
  }
  await req.click();
  await expect(page).toHaveURL(`${BASE}?doc=requirements`);
  await expect(body(page).locator("h1")).toHaveText("requirements.md");
});

test("the header line: Back, id, type and status; no pips in the header", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "desktop item header (1440x900)");
  await signIn(page, fake, ITEM);
  await expect(heading(page)).toBeVisible();
  const meta = page.locator(".px-ihead__meta");
  const first = meta.locator("> *").first();
  await expect(first).toHaveAccessibleName("Back");
  await expect(meta.locator("> .px-ihead__id")).toHaveCount(1);
  await expect(meta.locator(".px-pips")).toHaveCount(0);
  await expect(page.getByRole("navigation", { name: "Breadcrumb" })).toHaveCount(0);
});

test("Back on a direct load leaves in-app for the project board (desktop)", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "desktop header Back");
  await signIn(page, fake, `${BASE}?doc=design`);
  await expect(body(page).locator("h1")).toHaveText("design.md");
  await page.getByRole("button", { name: "Back" }).click();
  await expect(page).toHaveURL(/\/board/);
  await expect(page.locator(".px-ihead")).toHaveCount(0);
});

test("body click opens the annotate view", async ({ fake, page, isMobile }) => {
  test.skip(isMobile, "the body click is a desktop pointer shortcut");
  await signIn(page, fake, `${BASE}?doc=design`);
  await body(page).locator("h1").click();
  await expect(page).toHaveURL(`${ITEM}/attachments/${AT.design}`);
});

test("Escape in an Approve confirm closes only the confirm; the Docs page stays", async ({
  fake,
  page,
}) => {
  await signIn(page, fake, `${BASE}?doc=design`);
  await expect(body(page).locator("h1")).toHaveText("design.md");
  await page.getByRole("button", { name: "Approve", exact: true }).click();
  const confirm = page.getByRole("dialog", { name: "Approve Design?" });
  await expect(confirm).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(confirm).toHaveCount(0);
  await expect(docsPage(page)).toBeVisible();
  await expect(page).toHaveURL(`${BASE}?doc=design`);
});

test("an in-doc #anchor adds no entry; Back still leaves the Docs page", async ({ fake, page }) => {
  fake.setRendered(SPEC, AT.design, {
    html: '<div data-l="1-1">\n<p><a href="#end">to end</a></p>\n</div>\n<div data-l="2-2">\n<h2 id="end">End</h2>\n</div>\n',
    lines: 2,
  });
  await signIn(page, fake, ITEM);
  await expect(heading(page)).toBeVisible();
  await tab(page).click();
  await expect(body(page).getByRole("link", { name: "to end" })).toBeVisible();
  const open = await len(page);
  await body(page).getByRole("link", { name: "to end" }).click();
  await expect(page).toHaveURL(`${BASE}#end`);
  expect(await len(page)).toBe(open);
  await page.goBack();
  await expect(page).toHaveURL(ITEM);
});

test("an in-doc #anchor scrolls only inside the Docs page, a malformed % falls back to the raw id", async ({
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
  await expect(docsPage(page)).toBeVisible();
  const hits = await page.evaluateHandle(() => {
    const seen: string[] = [];
    const twin = document.createElement("h2");
    twin.id = "end";
    document.querySelector(".px-item__main")?.prepend(twin);
    Element.prototype.scrollIntoView = function () {
      seen.push(`${this.id}:${this.closest(".px-docs") ? "docs" : "page"}`);
    };
    return seen;
  });
  await body(page).getByRole("link", { name: "to end" }).click();
  await expect(page).toHaveURL(`${BASE}#end`);
  await body(page).getByRole("link", { name: "to off" }).click();
  await expect(page).toHaveURL(`${BASE}#50%off`);
  expect(await hits.evaluate((s) => s)).toEqual(["end:docs", "50%off:docs"]);
  expect(errors).toEqual([]);
});

test("a tab switch to Threads still moves focus to the heading", async ({ fake, page }) => {
  await signIn(page, fake, ITEM);
  await expect(heading(page)).toBeVisible();
  await tabs(page)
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
  await expect(docsPage(page).getByText(/status:/)).toHaveCount(0);
});

test("axe: the Docs page is clean", async ({ fake, page }) => {
  await signIn(page, fake, `${BASE}?doc=design`);
  await expect(body(page).locator("h1")).toHaveText("design.md");
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" "))}`)).toEqual([]);
});
