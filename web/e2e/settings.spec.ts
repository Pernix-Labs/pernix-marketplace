import type { Page } from "@playwright/test";
import {
  autoApproveHumanOnly,
  autoMergeDefault,
  autoMergeHumanOnly,
  listenView,
  PROJECT_KEY,
  projectView,
  qrRows,
  SPEC,
  spec,
  systemHealthy,
  systemSample,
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

type SwitchName = "Auto Merge" | "Auto Approve";
const items = (page: Page) => page.getByRole("region", { name: "Items", exact: true });
const sw = (page: Page, name: SwitchName) => items(page).getByRole("switch", { name, exact: true });
const row = (page: Page, name: SwitchName) =>
  items(page)
    .locator(".px-set__row")
    .filter({ has: page.getByRole("switch", { name, exact: true }) });
const puts = (fake: Fake) => fake.mutations().filter((m) => m.path === "/api/settings/auto-merge");
const MERGE_HELP = "Pull requests the foreman approved merge without waiting for you.";
const APPROVE_HELP = "The foreman approves requirements, design, test cases and tasks for you.";

async function open(page: Page, fake: Fake, path = "/settings") {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}
const putReplies = (fake: Fake, put: () => CommandReply) =>
  fake.onAutoMergeDefault((m) => (m === "GET" ? { status: 200, body: autoMergeDefault } : put()));

test("card: set On sends one PUT and shows the new default (R6.1)", async ({ fake, page }) => {
  await open(page, fake);
  await expect(row(page, "Auto Merge")).toContainText(MERGE_HELP);
  await expect(sw(page, "Auto Merge")).toHaveAttribute("aria-checked", "false");
  await sw(page, "Auto Merge").click();
  await expect(row(page, "Auto Merge")).toContainText("✓ Saved");
  await expect(sw(page, "Auto Merge")).toHaveAttribute("aria-checked", "true");
  expect(puts(fake).map((m) => m.body)).toEqual([{ on: true }]);
});

test("item set to Use default shows the new default after the switch change and a resync (R6.3)", async ({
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
  await sw(sys, "Auto Merge").click();
  await expect(row(sys, "Auto Merge")).toContainText("✓ Saved");
  await sys.close();
  fake.resync();
  await expect(merge).toHaveText("Default (On)");
});

test.describe(() => {
  test.use({ allowed: [/status of 403 /] });
  test("refusal: rule text and the old value kept (R6.2)", async ({ fake, page }) => {
    putReplies(fake, () => autoMergeHumanOnly);
    await open(page, fake);
    await sw(page, "Auto Merge").click();
    await expect(row(page, "Auto Merge").getByRole("alert")).toContainText(
      "Only you may change Auto Merge.",
    );
    await expect(sw(page, "Auto Merge")).toHaveAttribute("aria-checked", "false");
    await expect(row(page, "Auto Merge")).toContainText("Auto Merge is still off.");
  });
});

test("failure: the row says so and the old value kept (R6.2)", async ({ fake, page }) => {
  putReplies(fake, () => "destroy");
  await open(page, fake);
  await sw(page, "Auto Merge").click();
  await expect(row(page, "Auto Merge").getByRole("alert")).toContainText("Couldn't save.");
  await expect(row(page, "Auto Merge")).toContainText("Auto Merge is still off.");
  await expect(sw(page, "Auto Merge")).toHaveAttribute("aria-checked", "false");
});

test.describe(() => {
  test.use({ allowed: [/status of 404 /] });
  test("older daemon: 404 says to update pernixd", async ({ fake, page }) => {
    fake.onAutoMergeDefault(() => ({ status: 404 }));
    await open(page, fake);
    await expect(items(page)).toContainText("Update pernixd to set the Auto Merge default");
    await expect(sw(page, "Auto Merge")).toHaveCount(0);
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
    const sentPuts = () =>
      fake
        .mutations()
        .filter((m) => m.path === "/api/settings/auto-approve")
        .map((m) => m.body);
    await expect(row(sys, "Auto Approve")).toContainText(APPROVE_HELP);
    await expect(sw(sys, "Auto Approve")).toHaveAttribute("aria-checked", "true");
    await sw(sys, "Auto Approve").click();
    await expect(row(sys, "Auto Approve")).toContainText("✓ Saved");
    await expect(sw(sys, "Auto Approve")).toHaveAttribute("aria-checked", "false");
    expect(sentPuts()).toEqual([{ on: false }]);

    fake.resync();
    await expect(approve).toHaveText("Default (Off)");

    await sw(sys, "Auto Approve").click();
    await expect(row(sys, "Auto Approve")).toContainText("✓ Saved");
    expect(sentPuts()).toEqual([{ on: false }, { on: true }]);

    const current = { status: 200, body: { on: true } };
    fake.onAutoApproveDefault((m) => (m === "GET" ? current : autoApproveHumanOnly));
    await sw(sys, "Auto Approve").click();
    await expect(row(sys, "Auto Approve").getByRole("alert")).toContainText(
      "Only you may change Auto Approve.",
    );
    await expect(sw(sys, "Auto Approve")).toHaveAttribute("aria-checked", "true");

    fake.onAutoApproveDefault((m) => (m === "GET" ? current : "destroy"));
    await sw(sys, "Auto Approve").click();
    await expect(row(sys, "Auto Approve").getByRole("alert")).toContainText("Couldn't save.");
    await expect(row(sys, "Auto Approve")).toContainText("Auto Approve is still on.");
    await expect(sw(sys, "Auto Approve")).toHaveAttribute("aria-checked", "true");
    await sys.close();
  });
});

const SETTINGS = ["Items", "Board"];

test("F8: /settings holds the settings and /system none (R6.1, R6.2)", async ({ fake, page }) => {
  fake.setSystem(systemHealthy);
  await open(page, fake);
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  await expect(page).toHaveTitle("Settings · Pernix");
  for (const name of SETTINGS)
    await expect(page.getByRole("region", { name, exact: true })).toBeVisible();
  await expect(
    page.getByRole("navigation", { name: "Main" }).locator('[aria-current="page"]'),
  ).toHaveAccessibleName("Settings");
  await page.goto("/system");
  await expect(page.getByRole("region", { name: "Daemon", exact: true })).toBeVisible();
  for (const name of SETTINGS)
    await expect(page.getByRole("region", { name, exact: true })).toHaveCount(0);
});

test("F8: the main menu opens Settings and marks it current (R5.2, R6.3)", async ({
  fake,
  page,
}) => {
  fake.setSystem(systemHealthy);
  await open(page, fake, "/system");
  const nav = page.getByRole("navigation", { name: "Main" });
  await nav.getByRole("link", { name: "Settings" }).click();
  await expect(page).toHaveURL(/\/settings$/);
  await expect(page.getByRole("region", { name: SETTINGS[0], exact: true })).toBeVisible();
  await expect(nav.locator('[aria-current="page"]')).toHaveAccessibleName("Settings");
});

test("Keyboard shortcuts: hidden on the phone, shown on the desktop (it_64b3da15c9)", async ({
  fake,
  page,
  isMobile,
}) => {
  fake.setSystem(systemHealthy);
  await open(page, fake);
  await expect(page.getByRole("region", { name: "Board", exact: true })).toBeVisible();
  await expect(page.getByRole("region", { name: "Keyboard shortcuts", exact: true })).toHaveCount(
    isMobile ? 0 : 1,
  );
});

const cards = (page: Page) => page.getByRole("region", { name: "Board", exact: true });
const cardsPuts = (fake: Fake) =>
  fake.mutations().filter((m) => m.path === "/api/settings/cards-per-column");

test("cards per column: shows 7, a whole number 1 to 99 sets it in the row (cards-per-column C6)", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  const field = cards(page).getByRole("textbox", { name: "Cards per column" });
  await expect(field).toHaveValue("7");
  await field.fill("100");
  await expect(cards(page)).toContainText("Enter a whole number from 1 to 99.");
  await expect(cards(page).getByRole("button", { name: "Save cards per column" })).toBeDisabled();
  await field.fill("9");
  await cards(page).getByRole("button", { name: "Save cards per column" }).click();
  await expect(cards(page)).toContainText("✓ Saved");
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
  await cards(sys).getByRole("button", { name: "Save cards per column" }).click();
  await expect(cards(sys)).toContainText("✓ Saved");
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
    const alert = page.getByRole("alert").filter({ hasText: "Can't load the in-progress limit." });
    await expect(alert).toBeVisible();
    await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1_000);
    fails = false;
    const retry = page.getByRole("button", { name: "Retry in-progress limit" });
    await retry.click();
    await expect.poll(() => reads.length).toBe(1);
    await retry.click();
    reads[0]();
    await expect(alert).toHaveCount(0);
    expect(reads.length).toBe(1);
  });
});

test.describe("phone", () => {
  test.use({ viewport: { width: 390, height: 844 } });
  test("no sideways scroll and 44 px touch areas with long values open (R8.1, R8.2)", async ({
    fake,
    page,
    isMobile,
  }) => {
    test.skip(!isMobile, "mobile project only");
    const name = "customer-onboarding-and-billing-reconciliation-for-europe";
    const addr = "2001:db8::10";
    const url = `http://[${addr}]:4417`;
    fake.setSystem({
      ...systemSample,
      projects: [...systemSample.projects, { key: `${PROJECT_KEY}-long`, name }],
      repos: [
        ...systemSample.repos,
        { ...systemSample.repos[0], name: "repo-long", project: name },
      ],
    });
    fake.setProject(name, projectView({ project: name }));
    fake.onListen((m, path) => {
      if (path.endsWith("/pair"))
        return {
          status: 200,
          body: { url: `${url}/open#t=abc123`, expiresAt: Date.now() + 60_000, qr: qrRows },
        };
      if (m !== "GET") return undefined;
      const entry = {
        addr,
        url,
        iface: "en0",
        tailscale: false,
        allowUnencrypted: true,
        state: "serving" as const,
      };
      return { status: 200, body: { ...listenView(), addrs: [entry] } };
    });
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    const entry = {
      agent: "claude",
      model: "claude-opus-5-5-extended-context-preview-20261220",
      effort: "high",
    };
    expect(
      (
        await page.request.put("/api/settings/role-agents", {
          data: { role: "coordinator", entry },
        })
      ).ok(),
    ).toBe(true);
    await page.goto("/settings");
    await page
      .getByRole("region", { name: "Default agents" })
      .getByRole("button", { name: "Applies to" })
      .click();
    await page.getByRole("menuitemradio", { name }).click();
    await expect(page.locator("[data-role]").first()).toContainText("From all of Pernix");
    await page.getByRole("button", { name: "Add an address" }).click();
    await page.getByRole("button", { name: `Pair a device with ${addr}` }).click();
    await expect(page.getByRole("img", { name: /QR code/ })).toBeVisible();
    await expect(page.getByRole("button", { name: "Cancel adding an address" })).toBeVisible();

    await expect
      .poll(() =>
        page.evaluate(
          () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
        ),
      )
      .toBeLessThanOrEqual(0);
    const small = () =>
      page.evaluate(() => {
        const out: string[] = [];
        const sel =
          "button, input, select, textarea, a[href], [role=switch], [tabindex]:not([tabindex='-1'])";
        for (const el of document.querySelectorAll<HTMLElement>(`main :is(${sel})`)) {
          el.scrollIntoView({ block: "center" });
          const label = el.matches("input[type=checkbox]") ? el.closest(".px-check") : null;
          const r = (label ?? el).getBoundingClientRect();
          if (el.getAttribute("role") === "switch") {
            const x = r.left + r.width / 2;
            const y = r.top + r.height / 2;
            const hit = (dy: number) => el.contains(document.elementFromPoint(x, y + dy));
            if (r.width < 44 || !hit(-21) || !hit(21))
              out.push(`switch ${el.getAttribute("aria-labelledby")}`);
          } else if (r.width < 44 || r.height < 44)
            out.push(
              `${el.tagName} ${el.getAttribute("aria-label") ?? el.textContent?.trim()} ${r.width}x${r.height}`,
            );
        }
        return out;
      });
    await expect.poll(small).toEqual([]);
  });
});
