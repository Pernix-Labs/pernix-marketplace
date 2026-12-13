import type { Page } from "@playwright/test";
import type { RepoRow, SystemStatus } from "../src/api";
import { SYS_NOW, systemAll } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend<{ allowed: RegExp[] }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  allowed: async ({}, use) => use([]),
  page: async ({ context, allowed }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(errors.filter((e) => !allowed.some((x) => x.test(e)))).toEqual([]);
  },
});

const REPO = "acme/nologin";
const PUSHES =
  "If this account owns the repo on GitHub, Pernix may push its data branch, named pernix, to that repo.";

const status = (ownLogins: string[], o: Partial<RepoRow> = {}): SystemStatus => ({
  ...systemAll,
  sync: { ...systemAll.sync, ownLogins },
  repos: systemAll.repos.map((r) =>
    r.repo === REPO ? { ...r, lastPush: null, lastFetch: null, items: 0, ...o } : r,
  ),
});
const row = (page: Page) => page.locator("tbody tr, .px-sys__list li", { hasText: REPO });
const word = (page: Page) => row(page).locator(".px-sys__word");
const logIn = (page: Page) => row(page).getByRole("button", { name: `Log in to ${REPO}` });
const dialog = (page: Page) => page.getByRole("dialog", { name: `Log in to ${REPO}` });
const confirm = (page: Page) => dialog(page).getByRole("button", { name: "Log in", exact: true });
const account = (page: Page, name: string) =>
  dialog(page).getByRole("radio", { name, exact: true });
const sent = (fake: Fake) =>
  fake
    .mutations()
    .filter((m) => m.path === "/api/repos/login")
    .map((m) => m.body);

async function open(page: Page, fake: Fake, s: SystemStatus) {
  fake.setSystem(s);
  await page.clock.install({ time: SYS_NOW });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/system");
  await expect(row(page)).toBeVisible();
}

test("only a repo without a login gets Log in, and it replaces the command text", async ({
  fake,
  page,
}) => {
  await open(page, fake, status(["octo"]));
  await expect(page.getByRole("button", { name: /^Log in to/ })).toHaveCount(1);
  await expect(word(page)).toHaveText("Not on the board");
  await expect(logIn(page)).toBeVisible();
  await expect(page.locator("main")).not.toContainText("pernix repo login");
});

test("the one known account is shown; the row goes Opening, then its new state", async ({
  fake,
  page,
}) => {
  await open(page, fake, status(["octo"]));
  fake.onLogin((b) => {
    fake.setSystem(status(["octo"], { login: b.login, state: "local-commits-only" }));
    return { status: 200, body: { repo: b.repo, login: b.login, ownLogins: ["octo"] } };
  });
  await logIn(page).click();
  await expect(account(page, "octo")).toBeChecked();
  await expect(account(page, "Another account")).toBeVisible();
  await expect(dialog(page)).toContainText(PUSHES);
  expect(sent(fake)).toEqual([]);
  await confirm(page).click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(word(page)).toHaveText("Opening…");
  await expect(logIn(page)).toHaveCount(0);
  expect(sent(fake)).toEqual([{ repo: REPO, login: "octo" }]);
  fake.setSystem(status(["octo"], { login: "octo", state: "in-sync", items: 3 }));
  await page.clock.runFor(5_000);
  await expect(word(page)).toHaveText("In sync");
});

test("several known accounts: none is chosen for the human; another can be typed", async ({
  fake,
  page,
}) => {
  await open(page, fake, status(["octo", "octo-work"]));
  await logIn(page).click();
  await expect(dialog(page).getByRole("radio")).toHaveCount(3);
  await expect(dialog(page).getByRole("radio", { checked: true })).toHaveCount(0);
  await expect(confirm(page)).toBeDisabled();
  await account(page, "Another account").check();
  await expect(confirm(page)).toBeDisabled();
  await dialog(page).getByRole("textbox", { name: "GitHub account name" }).fill(" other-user ");
  await confirm(page).click();
  await expect.poll(() => sent(fake)).toEqual([{ repo: REPO, login: "other-user" }]);
});

test("no known account: the name is typed; Cancel sends nothing", async ({ fake, page }) => {
  await open(page, fake, status([]));
  await logIn(page).click();
  await expect(dialog(page).getByRole("textbox", { name: "GitHub account name" })).toBeVisible();
  await expect(confirm(page)).toBeDisabled();
  await dialog(page).getByRole("button", { name: "Cancel" }).click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(logIn(page)).toBeFocused();
  expect(sent(fake)).toEqual([]);
});

test.describe("a failed login", () => {
  test.use({ allowed: [/status of (400|503) /] });
  test("shows in the row and the action works again, also once the repo reads unreadable", async ({
    fake,
    page,
  }) => {
    await open(page, fake, status(["octo"]));
    fake.onLogin(() => ({
      status: 400,
      body: {
        kind: "bad-request",
        detail: { "bad-request": { field: "login" } },
        message: "invalid login",
      },
    }));
    await logIn(page).click();
    await confirm(page).click();
    await expect(row(page).getByRole("alert")).toHaveText(
      "That is not a valid GitHub account name.",
    );
    fake.onLogin(() => {
      fake.setSystem(status(["octo"], { state: { unreadable: { reason: "locked" } } }));
      return {
        status: 503,
        body: {
          kind: "store",
          detail: { store: { code: "locked", item: null, path: null } },
          message: "locked",
        },
      };
    });
    await logIn(page).click();
    await confirm(page).click();
    await expect(row(page).getByRole("alert")).toContainText("Couldn't open this repo (locked).");
    await expect(word(page)).toHaveText("Can't read this repo");
    fake.onLogin((b) => {
      fake.setSystem(status(["octo"], { login: "octo", state: "in-sync" }));
      return { status: 200, body: { repo: b.repo, login: b.login, ownLogins: ["octo"] } };
    });
    await logIn(page).click();
    await confirm(page).click();
    await expect(word(page)).toHaveText("In sync");
    await expect(row(page).getByRole("alert")).toHaveCount(0);
    await expect(logIn(page)).toHaveCount(0);
  });

  test("a login that ends while a status read is under way is read again at once", async ({
    fake,
    page,
  }) => {
    await open(page, fake, status(["octo"]));
    // Paused, so the 5 s poll cannot bring the new state.
    await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1_000);
    let answer = () => {};
    let release = () => {};
    const answered = new Promise<void>((r) => {
      answer = r;
    });
    const released = new Promise<void>((r) => {
      release = r;
    });
    await page.route(
      "**/api/system",
      async (r) => {
        const before = await r.fetch();
        answer();
        await released;
        await r.fulfill({ response: before });
      },
      { times: 1 },
    );
    fake.onLogin(() => ({ status: 503, body: { kind: "store", detail: {}, message: "locked" } }));
    await logIn(page).click();
    await confirm(page).click();
    await answered;
    fake.onLogin((b) => {
      fake.setSystem(status(["octo"], { login: "octo", state: "in-sync" }));
      return { status: 200, body: { repo: b.repo, login: b.login, ownLogins: ["octo"] } };
    });
    await logIn(page).click();
    await confirm(page).click();
    await expect(word(page)).toHaveText("Opening…");
    release();
    await expect(word(page)).toHaveText("In sync");
  });
});
