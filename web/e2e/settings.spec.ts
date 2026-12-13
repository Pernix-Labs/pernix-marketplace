import type { Page } from "@playwright/test";
import {
  autoApproveHumanOnly,
  autoMergeDefault,
  autoMergeHumanOnly,
  SPEC,
  spec,
  systemHealthy,
} from "./fake/fixtures";
import type { CommandReply, Fake } from "./fake/server";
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

const card = (page: Page) => page.getByRole("region", { name: "Auto Merge default" });
const radio = (page: Page, name: "On" | "Off") =>
  card(page).getByRole("radio", { name, exact: true });
const puts = (fake: Fake) => fake.mutations().filter((m) => m.path === "/api/settings/auto-merge");
const OFF_TEXT = "Items set to Use default wait for your merge grant.";

async function open(page: Page, fake: Fake, path = "/settings") {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}
const putReplies = (fake: Fake, put: () => CommandReply) =>
  fake.onAutoMergeDefault((m) => (m === "GET" ? { status: 200, body: autoMergeDefault } : put()));

test("card: set On sends one PUT and shows the new default (R6.1)", async ({ fake, page }) => {
  await open(page, fake);
  await expect(card(page)).toContainText(OFF_TEXT);
  await expect(radio(page, "Off")).toBeChecked();
  await radio(page, "On").check();
  await expect(card(page)).toContainText("Items set to Use default merge without waiting for you.");
  await expect(card(page)).toContainText(/Changed .* in the web app/);
  await expect(page.locator(".px-toasts")).toContainText("Auto Merge default set to On.");
  expect(puts(fake).map((m) => m.body)).toEqual([{ on: true }]);
});

test("item set to Use default shows the new default after the card change and a resync (R6.3)", async ({
  fake,
  page,
  context,
}) => {
  await open(page, fake, `/items/${SPEC}`);
  const merge = page
    .locator(".px-kv")
    .filter({ has: page.locator("dt", { hasText: /^Auto Merge$/ }) })
    .getByRole("button");
  await expect(merge).toHaveText("Default (Off)");
  const sys = await context.newPage();
  await sys.goto("/settings");
  await radio(sys, "On").check();
  await expect(card(sys)).toContainText("in the web app");
  await sys.close();
  fake.resync();
  await expect(merge).toHaveText("Default (On)");
});

test.describe(() => {
  test.use({ allowed: [/status of 403 /] });
  test("refusal: rule text and the old value kept (R6.2)", async ({ fake, page }) => {
    putReplies(fake, () => autoMergeHumanOnly);
    await open(page, fake);
    await radio(page, "On").click();
    await expect(card(page).getByRole("alert")).toHaveText("Only you may change Auto Merge.");
    await expect(radio(page, "Off")).toBeChecked();
    await expect(card(page)).toContainText(OFF_TEXT);
  });
});

test("failure: toast and the old value kept (R6.2)", async ({ fake, page }) => {
  putReplies(fake, () => "destroy");
  await open(page, fake);
  await radio(page, "On").click();
  await expect(page.locator(".px-toasts")).toContainText(
    "Couldn't set the Auto Merge default. Try again.",
  );
  await expect(radio(page, "Off")).toBeChecked();
  await expect(card(page)).toContainText(OFF_TEXT);
});

test.describe(() => {
  test.use({ allowed: [/status of 404 /] });
  test("older daemon: 404 says to update pernixd", async ({ fake, page }) => {
    fake.onAutoMergeDefault(() => ({ status: 404 }));
    await open(page, fake);
    await expect(card(page)).toContainText("Update pernixd to set the Auto Merge default");
    await expect(card(page).getByRole("radio")).toHaveCount(0);
  });
});

test.describe(() => {
  test.use({ allowed: [/status of 403 /] });
  test("approve card: set On/Off, refuse, fail, live item update", async ({
    fake,
    page,
    context,
  }) => {
    fake.setItem({ ...spec, autoApproveSetting: { own: null, default: true } });
    await open(page, fake, `/items/${SPEC}`);
    const approve = page
      .locator(".px-kv")
      .filter({ has: page.locator("dt", { hasText: /^Auto Approve$/ }) })
      .getByRole("button");
    await expect(approve).toHaveText("Default (On)");

    const sys = await context.newPage();
    await sys.goto("/settings");
    const box = sys.getByRole("region", { name: "Auto Approve default" });
    const pick = (name: "On" | "Off") => box.getByRole("radio", { name, exact: true });
    const sentPuts = () =>
      fake
        .mutations()
        .filter((m) => m.path === "/api/settings/auto-approve")
        .map((m) => m.body);
    await expect(box).toContainText(
      "Spec items set to Use default let the foreman approve their requirements, design and tasks.",
    );
    await expect(pick("On")).toBeChecked();
    await pick("Off").check();
    await expect(box).toContainText(
      "Spec items set to Use default wait for you to approve each document.",
    );
    await expect(box).toContainText(/Changed .* in the web app/);
    await expect(sys.locator(".px-toasts")).toContainText("Auto Approve default set to Off.");
    expect(sentPuts()).toEqual([{ on: false }]);

    fake.resync();
    await expect(approve).toHaveText("Default (Off)");

    await pick("On").check();
    await expect(sys.locator(".px-toasts")).toContainText("Auto Approve default set to On.");
    expect(sentPuts()).toEqual([{ on: false }, { on: true }]);

    const current = { status: 200, body: { on: true } };
    fake.onAutoApproveDefault((m) => (m === "GET" ? current : autoApproveHumanOnly));
    await pick("Off").click();
    await expect(box.getByRole("alert")).toHaveText("Only you may change Auto Approve.");
    await expect(pick("On")).toBeChecked();

    fake.onAutoApproveDefault((m) => (m === "GET" ? current : "destroy"));
    await pick("Off").click();
    await expect(sys.locator(".px-toasts")).toContainText(
      "Couldn't set the Auto Approve default. Try again.",
    );
    await expect(pick("On")).toBeChecked();
    await sys.close();
  });
});

const SETTINGS = ["In-progress item limit", "Auto Merge default", "Auto Approve default"];

test("F8: /settings holds the three settings and /system none (R6.1, R6.2)", async ({
  fake,
  page,
}) => {
  fake.setSystem(systemHealthy);
  await open(page, fake);
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  await expect(page).toHaveTitle("Settings · Pernix");
  for (const name of SETTINGS) await expect(page.getByRole("region", { name })).toBeVisible();
  await expect(
    page.getByRole("navigation", { name: "Main" }).locator('[aria-current="page"]'),
  ).toHaveCount(0);
  await page.goto("/system");
  await expect(page.getByRole("region", { name: "Daemon", exact: true })).toBeVisible();
  for (const name of SETTINGS) await expect(page.getByRole("region", { name })).toHaveCount(0);
});

test("F8: the account menu opens Settings and marks the avatar current (R5.2, R6.3)", async ({
  fake,
  page,
}) => {
  fake.setSystem(systemHealthy);
  await open(page, fake, "/system");
  const avatar = page.getByRole("button", { name: "Account menu" });
  await expect(avatar).not.toHaveAttribute("aria-current", "page");
  await avatar.click();
  await page
    .getByRole("menu", { name: "Account menu" })
    .getByRole("menuitem", { name: "Settings" })
    .click();
  await expect(page).toHaveURL(/\/settings$/);
  await expect(page.getByRole("region", { name: SETTINGS[0] })).toBeVisible();
  await expect(avatar).toHaveAttribute("aria-current", "page");
  await expect(
    page.getByRole("navigation", { name: "Main" }).locator('[aria-current="page"]'),
  ).toHaveCount(0);
});

const cards = (page: Page) => page.getByRole("region", { name: "Cards per column" });
const cardsPuts = (fake: Fake) =>
  fake.mutations().filter((m) => m.path === "/api/settings/cards-per-column");

test("cards per column: shows 7, a whole number 1 to 99 sets it through the dialog (cards-per-column C6)", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  const field = cards(page).getByRole("textbox", { name: "Cards per column" });
  await expect(field).toHaveValue("7");
  await field.fill("100");
  await expect(cards(page)).toContainText("Enter a whole number from 1 to 99.");
  await expect(cards(page).getByRole("button", { name: "Set cards per column" })).toBeDisabled();
  await field.fill("9");
  await cards(page).getByRole("button", { name: "Set cards per column" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Set", exact: true }).click();
  await expect(page.locator(".px-toasts")).toContainText("Cards per column set to 9.");
  await expect(field).toHaveValue("9");
  expect(cardsPuts(fake).map((m) => m.body)).toEqual([{ cardsPerColumn: 9 }]);
});

test("cards per column: a change made elsewhere reaches the open card without a reload (cards-per-column C4)", async ({
  fake,
  page,
  context,
}) => {
  await open(page, fake);
  const field = cards(page).getByRole("textbox", { name: "Cards per column" });
  await expect(field).toHaveValue("7");
  const sys = await context.newPage();
  await sys.goto("/settings");
  const elsewhere = cards(sys).getByRole("textbox", { name: "Cards per column" });
  await elsewhere.fill("9");
  await cards(sys).getByRole("button", { name: "Set cards per column" }).click();
  await sys.getByRole("dialog").getByRole("button", { name: "Set", exact: true }).click();
  await expect(sys.locator(".px-toasts")).toContainText("Cards per column set to 9.");
  await expect(field).toHaveValue("9");
  await sys.close();
});

test.describe("a failed status read", () => {
  test.use({ allowed: [/status of 500 /] });
  test("Retry pressed again during a slow read still shows its answer", async ({ fake, page }) => {
    await page.clock.install();
    const reads: (() => void)[] = [];
    let fails = true;
    await page.route("**/api/system", async (r) => {
      if (fails) return r.fulfill({ status: 500 });
      const response = await r.fetch();
      await new Promise<void>((go) => reads.push(go));
      await r.fulfill({ response });
    });
    await open(page, fake);
    const alert = page.getByRole("alert").filter({ hasText: "Can't load the settings" });
    await expect(alert).toBeVisible();
    await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1_000);
    fails = false;
    const retry = alert.getByRole("button", { name: "Retry" });
    await retry.click();
    await expect.poll(() => reads.length).toBe(1);
    await retry.click();
    reads[0]();
    await expect(alert).toHaveCount(0);
    expect(reads.length).toBe(1);
  });
});
