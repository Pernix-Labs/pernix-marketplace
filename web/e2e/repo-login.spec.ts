import type { Page } from "@playwright/test";
import type { RepoRow, SystemStatus } from "../src/api";
import { advance } from "./clock";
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

/** Lands `s` by one poll. The page arms its 5 s timer only when a read ends, so a clock step during a read polls nothing: step until a read is answered. */
async function land(page: Page, fake: Fake, s: SystemStatus) {
  fake.setSystem(s);
  const reads = () => fake.replies("GET /api/system");
  const before = reads();
  await expect
    .poll(
      async () => {
        await advance(page, fake, 5_000);
        return reads();
      },
      { intervals: [10] },
    )
    .toBeGreaterThan(before);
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
  await land(page, fake, status(["octo"], { login: "octo", state: "in-sync", items: 3 }));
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

/** One poll that lands while the dialog is open; the row behind it shows the new item count. */
async function poll(page: Page, fake: Fake, ownLogins: string[]) {
  await land(page, fake, status(ownLogins, { items: 77 }));
  await expect(row(page)).toContainText("77");
}

test.describe("a status read while the dialog is open changes neither the accounts nor the choice", () => {
  test("a typed name stays when the daemon learns an account", async ({ fake, page }) => {
    await open(page, fake, status([]));
    await logIn(page).click();
    const name = dialog(page).getByRole("textbox", { name: "GitHub account name" });
    await name.fill("typed-user");
    await poll(page, fake, ["octo"]);
    await expect(dialog(page).getByRole("radio")).toHaveCount(1);
    await expect(account(page, "Another account")).toBeChecked();
    await expect(name).toHaveValue("typed-user");
    await confirm(page).click();
    await expect.poll(() => sent(fake)).toEqual([{ repo: REPO, login: "typed-user" }]);
  });

  test("the preselected account stays when the daemon knows another one", async ({
    fake,
    page,
  }) => {
    await open(page, fake, status(["octo"]));
    await logIn(page).click();
    await poll(page, fake, ["zed"]);
    await expect(account(page, "octo")).toBeChecked();
    await expect(account(page, "zed")).toHaveCount(0);
    await confirm(page).click();
    await expect.poll(() => sent(fake)).toEqual([{ repo: REPO, login: "octo" }]);
  });

  test("the picked account stays shown and is sent when it leaves the list", async ({
    fake,
    page,
  }) => {
    await open(page, fake, status(["octo", "work"]));
    await logIn(page).click();
    await account(page, "work").check();
    await poll(page, fake, ["octo"]);
    await expect(account(page, "work")).toBeChecked();
    await confirm(page).click();
    await expect.poll(() => sent(fake)).toEqual([{ repo: REPO, login: "work" }]);
  });

  test("the next open starts from the new list", async ({ fake, page }) => {
    await open(page, fake, status(["octo", "work"]));
    await logIn(page).click();
    await account(page, "work").check();
    await poll(page, fake, ["octo"]);
    await dialog(page).getByRole("button", { name: "Cancel" }).click();
    await logIn(page).click();
    await expect(account(page, "work")).toHaveCount(0);
    await expect(account(page, "octo")).toBeChecked();
    await confirm(page).click();
    await expect.poll(() => sent(fake)).toEqual([{ repo: REPO, login: "octo" }]);
  });
});

test("a repo that loses its login after a login from this page gets Log in again", async ({
  fake,
  page,
}) => {
  await open(page, fake, status(["octo"]));
  await logIn(page).click();
  await confirm(page).click();
  // The status does not have the login yet, also after one more read.
  await expect(word(page)).toHaveText("Opening…");
  await poll(page, fake, ["octo"]);
  await expect(word(page)).toHaveText("Opening…");
  await expect(logIn(page)).toHaveCount(0);
  await next(page, fake, IN_SYNC);
  await expect(word(page)).toHaveText("In sync");
  await next(page, fake, {});
  await expect(word(page)).toHaveText("Not on the board");
  await expect(logIn(page)).toBeVisible();
});

const UNREADABLE: Partial<RepoRow> = { state: { unreadable: { reason: "corrupt" } } };
const IN_SYNC: Partial<RepoRow> = { login: "octo", state: "in-sync" };
const next = (page: Page, fake: Fake, o: Partial<RepoRow>) => land(page, fake, status(["octo"], o));

test("after a login that worked, a repo that later reads unreadable gets no Log in", async ({
  fake,
  page,
}) => {
  await open(page, fake, status(["octo"]));
  await logIn(page).click();
  await confirm(page).click();
  await expect(word(page)).toHaveText("Opening…");
  await next(page, fake, IN_SYNC);
  await expect(word(page)).toHaveText("In sync");
  await next(page, fake, UNREADABLE);
  await expect(word(page)).toHaveText("Can't read this repo");
  await expect(logIn(page)).toHaveCount(0);
});

test.describe("a status with the login that lands before the login's own answer", () => {
  test.use({ allowed: [/status of 503 /] });
  /** Confirms a login whose answer is held, lands `IN_SYNC`, then holds every later status read. */
  async function early(page: Page, fake: Fake) {
    await open(page, fake, status(["octo"]));
    let release = () => {};
    const released = new Promise<void>((r) => {
      release = r;
    });
    await page.route("**/api/repos/login", async (r) => {
      const response = await r.fetch();
      await released;
      await r.fulfill({ response });
    });
    await logIn(page).click();
    await confirm(page).click();
    await expect.poll(() => sent(fake).length).toBe(1);
    await next(page, fake, IN_SYNC);
    await expect(word(page)).toHaveText("In sync");
    const reads: (() => void)[] = [];
    await page.route("**/api/system", async (r) => {
      const response = await r.fetch();
      await new Promise<void>((go) => reads.push(go));
      await r.fulfill({ response });
    });
    return { release, reads };
  }

  test("the row keeps In sync when the login worked", async ({ fake, page }) => {
    const { release } = await early(page, fake);
    release();
    await expect(dialog(page)).toHaveCount(0);
    await expect(word(page)).toHaveText("In sync");
    await expect(logIn(page)).toHaveCount(0);
  });

  test("the row shows the error when the login failed and left the repo unreadable", async ({
    fake,
    page,
  }) => {
    fake.onLogin(() => ({ status: 503, body: { kind: "store", detail: {}, message: "corrupt" } }));
    const { release, reads } = await early(page, fake);
    fake.setSystem(status(["octo"], UNREADABLE));
    release();
    await expect(dialog(page)).toHaveCount(0);
    await expect.poll(() => reads.length).toBeGreaterThan(0);
    for (const go of reads) go();
    await expect(word(page)).toHaveText("Can't read this repo");
    await expect(row(page).getByRole("alert")).toHaveText("Couldn't log in. Try again.");
    await expect(logIn(page)).toBeVisible();
  });
});

test.describe("a failed login", () => {
  test("is forgotten once the repo has a login: no later Log in on unreadable, no old error", async ({
    fake,
    page,
  }) => {
    await open(page, fake, status(["octo"]));
    fake.onLogin(() => {
      fake.setSystem(status(["octo"], UNREADABLE));
      return { status: 503, body: { kind: "store", detail: {}, message: "corrupt" } };
    });
    await logIn(page).click();
    await confirm(page).click();
    await expect(word(page)).toHaveText("Can't read this repo");
    await expect(logIn(page)).toBeVisible();
    await next(page, fake, IN_SYNC);
    await expect(word(page)).toHaveText("In sync");
    await next(page, fake, UNREADABLE);
    await expect(word(page)).toHaveText("Can't read this repo");
    await expect(logIn(page)).toHaveCount(0);
    await next(page, fake, {});
    await expect(word(page)).toHaveText("Not on the board");
    await expect(logIn(page)).toBeVisible();
    await expect(row(page).getByRole("alert")).toHaveCount(0);
  });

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
    await expect(row(page).getByRole("alert")).toHaveText(
      "Couldn't open this repo. Check it on the computer that runs Pernix, then try to log in again.",
    );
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

  test("a login from an unreadable row reads Opening, without a second Log in, until a newer status", async ({
    fake,
    page,
  }) => {
    const unreadable = status(["octo"], {
      login: null,
      state: { unreadable: { reason: "locked" } },
    });
    await open(page, fake, status(["octo"]));
    await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1_000);
    fake.onLogin(() => {
      fake.setSystem(unreadable);
      return { status: 503, body: { kind: "store", detail: {}, message: "locked" } };
    });
    await logIn(page).click();
    await confirm(page).click();
    await expect(word(page)).toHaveText("Can't read this repo");
    // A poll answered before the login, then the read the login asks for; both held.
    const reads: (() => void)[] = [];
    await page.route("**/api/system", async (r) => {
      const response = await r.fetch();
      await new Promise<void>((go) => reads.push(go));
      await r.fulfill({ response });
    });
    await page.clock.runFor(5_000);
    await expect.poll(() => reads.length).toBe(1);
    fake.onLogin((b) => {
      fake.setSystem(status(["octo"], { login: "octo", state: "in-sync" }));
      return { status: 200, body: { repo: b.repo, login: b.login, ownLogins: ["octo"] } };
    });
    await logIn(page).click();
    await confirm(page).click();
    await expect(dialog(page)).toHaveCount(0);
    await expect(word(page)).toHaveText("Opening…");
    reads[0]();
    await expect.poll(() => reads.length).toBe(2);
    await expect(word(page)).toHaveText("Opening…");
    await expect(logIn(page)).toHaveCount(0);
    reads[1]();
    await expect(word(page)).toHaveText("In sync");
  });
});
