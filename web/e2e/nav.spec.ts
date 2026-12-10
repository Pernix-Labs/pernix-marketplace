import type { Page } from "@playwright/test";
import { board, item, withProjects } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

// web-nav F1: the item's project crumb opens the project by its Orca key, never the first by name.
test("F1: the project crumb of a pernix-e2e-sandbox item opens pernix-e2e-sandbox", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "the breadcrumb is desktop only (1440x900)");
  fake.setSystem(withProjects());
  fake.setItem({ ...item("it_00000000f1"), title: "Sandbox item", project: "pernix-e2e-sandbox" });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/items/it_00000000f1");
  await expect(page.getByRole("heading", { level: 1, name: "Sandbox item" })).toBeVisible();
  await page
    .getByRole("navigation", { name: "Breadcrumb" })
    .getByRole("link", { name: "pernix-e2e-sandbox" })
    .click();
  await expect(page).toHaveURL(/\/projects\/orca-1$/);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("pernix-e2e-sandbox");
  await expect(page.getByRole("heading", { name: "Claude-Forvox-PA" })).toHaveCount(0);
});

const SANDBOX = "pernix-e2e-sandbox";
const FORVOX = "Claude-Forvox-PA";

async function open(page: Page, fake: Fake, path: string) {
  fake.setSystem(withProjects());
  fake.setBoard({ ...board, entries: [{ ...board.entries[0], project: SANDBOX }] });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}
const h1 = (page: Page) => page.getByRole("heading", { level: 1 });
const picker = (page: Page) => page.getByRole("button", { name: "Project" });

test("F4: Open on the board links to /board?project=<key>", async ({ fake, page }) => {
  await open(page, fake, "/projects/orca-1");
  await expect(h1(page)).toHaveText(SANDBOX);
  const link = page.getByRole("link", { name: "Open on the board" });
  await expect(link).toHaveAttribute("href", "/board?project=orca-1");
  await link.click();
  await expect(page).toHaveURL(/\/board\?project=orca-1$/);
  expect(await page.evaluate(() => localStorage.getItem("pernix.board.filters"))).toBeNull();
});

test("F6: /projects/nope is not found and renders no other project", async ({ fake, page }) => {
  await open(page, fake, "/projects/nope");
  await expect(page.getByRole("heading", { level: 2, name: "Project not found" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Go to projects" })).toHaveAttribute(
    "href",
    "/projects",
  );
  await expect(picker(page)).toHaveCount(0);
  for (const name of [SANDBOX, FORVOX, "Core Platform", "Alpha Project"])
    await expect(page.getByText(name)).toHaveCount(0);
});

test("F6: /project redirects to /projects; /project?p= by key, then name, else not found", async ({
  fake,
  page,
}) => {
  for (const [from, to] of [
    ["/project", /\/projects$/],
    ["/project?p=orca-1", /\/projects\/orca-1$/],
    [`/project?p=${FORVOX}`, /\/projects\/orca-2$/],
    ["/project?p=orca-1&t=history", /\/projects\/orca-1\?t=history$/],
    ["/project?p=orca-1&t=bogus", /\/projects\/orca-1$/],
    ["/project?p=nope", /\/projects\/nope$/],
  ] as const) {
    await open(page, fake, from);
    await expect(page).toHaveURL(to);
  }
  await expect(page.getByRole("heading", { level: 2, name: "Project not found" })).toBeVisible();
  await page.goto("/project");
  await expect(h1(page)).toHaveText("Projects");
  await expect(page.getByRole("link", { name: SANDBOX })).toHaveAttribute(
    "href",
    "/projects/orca-1",
  );
});

test("F6: the picker pushes, so Back returns to the previous project", async ({ fake, page }) => {
  await open(page, fake, "/projects/orca-1");
  await expect(h1(page)).toHaveText(SANDBOX);
  await picker(page).click();
  await page.getByRole("menuitemradio", { name: new RegExp(FORVOX) }).click();
  await expect(page).toHaveURL(/\/projects\/orca-2$/);
  await expect(h1(page)).toHaveText(FORVOX);
  await page.goBack();
  await expect(page).toHaveURL(/\/projects\/orca-1$/);
  await expect(h1(page)).toHaveText(SANDBOX);
});

test("F7: orca-2 shows why writes are disabled; zeta-empty says it has no items", async ({
  fake,
  page,
}) => {
  const NO_REPO = "No repo of this project is open on this machine.";
  await open(page, fake, "/projects/orca-2");
  await expect(h1(page)).toHaveText(FORVOX);
  await expect(page.getByRole("button", { name: /charter/ })).toBeDisabled();
  await expect(page.getByText(NO_REPO, { exact: true })).toHaveCount(1);
  await expect(page.getByText(NO_REPO, { exact: true })).toBeVisible();
  await page.goto("/projects/orca-3");
  await expect(h1(page)).toHaveText("zeta-empty");
  await expect(page.getByText("No items in this project yet")).toBeVisible();
  await expect(page.getByRole("link", { name: "Open on the board" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Open on the board" })).toHaveCount(0);
});

test("F11: the Project page title is <name> · Pernix", async ({ fake, page }) => {
  await open(page, fake, "/projects/orca-1");
  await expect(page).toHaveTitle(`${SANDBOX} · Pernix`);
  await picker(page).click();
  await page.getByRole("menuitemradio", { name: new RegExp(FORVOX) }).click();
  await expect(page).toHaveTitle(`${FORVOX} · Pernix`);
  await page.goBack();
  await expect(page).toHaveTitle(`${SANDBOX} · Pernix`);
});
