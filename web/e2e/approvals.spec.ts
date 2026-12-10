import type { Locator, Page } from "@playwright/test";
import { ONE_OFF, ruleError, SPEC, spec } from "./fake/fixtures";
import type { Fake } from "./fake/server";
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

async function signIn(page: Page, fake: Fake, path = `/items/${SPEC}`) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

const trigger = (page: Page) =>
  page
    .locator(".px-kv")
    .filter({ has: page.locator("dt", { hasText: /^Auto Approve$/ }) })
    .getByRole("button");
// The styled checkbox input is hidden; the human taps its label.
const pick = async (scope: Page | Locator, name: string) => {
  await scope.locator("label.px-check", { hasText: name }).click();
  await expect(scope.getByRole("checkbox", { name })).toBeChecked();
};
const autoMerge = (page: Page) =>
  page
    .locator(".px-kv")
    .filter({ has: page.locator("dt", { hasText: /^Auto Merge$/ }) })
    .getByRole("button");
const chooseMerge = async (page: Page, mobile: boolean, name: string) => {
  await autoMerge(page).click();
  if (!mobile)
    return page
      .getByRole("menu", { name: "Auto Merge" })
      .getByRole("menuitemradio", { name, exact: true })
      .click();
  const sheet = page.getByRole("dialog", { name: "Auto Merge" });
  await sheet.getByRole("radio", { name, exact: true }).check();
  await sheet.getByRole("button", { name: "Save" }).click();
};
const sent = (fake: Fake, kind: string) =>
  fake
    .commands()
    .filter((c) => c.body?.kind === kind)
    .map((c) => c.body);

test.describe("04 Editing Auto Approve · desktop Menu", () => {
  test.beforeEach(({ isMobile }) => test.skip(isMobile, "desktop Menu"));

  test("Escape closes the Menu and sends the changed set once, in doc order", async ({
    fake,
    page,
  }) => {
    await signIn(page, fake);
    await expect(trigger(page)).toHaveText("None");
    await expect(trigger(page)).toHaveAttribute("aria-haspopup", "menu");
    await trigger(page).click();
    const menu = page.getByRole("menu", { name: "Auto Approve" });
    await menu.getByRole("menuitemcheckbox", { name: "Design" }).click();
    await menu.getByRole("menuitemcheckbox", { name: "Requirements" }).click();
    await expect(menu.getByRole("menuitemcheckbox", { name: "Design" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    expect(fake.commands()).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
    await expect(trigger(page)).toHaveText("Requirements, Design");
    await expect(trigger(page)).toBeFocused();
    expect(sent(fake, "set-auto-approve")).toEqual([
      { kind: "set-auto-approve", set: ["requirements", "design"] },
    ]);
  });

  test("clicking the trigger with a changed set closes and sends once", async ({ fake, page }) => {
    await signIn(page, fake);
    await trigger(page).click();
    await page.getByRole("menuitemcheckbox", { name: "Tasks" }).click();
    await trigger(page).click();
    await expect(page.getByRole("menu")).toHaveCount(0);
    await expect(trigger(page)).toHaveText("Tasks");
    expect(sent(fake, "set-auto-approve")).toEqual([{ kind: "set-auto-approve", set: ["tasks"] }]);
  });

  test("closing with an unchanged set sends nothing", async ({ fake, page }) => {
    await signIn(page, fake);
    await trigger(page).click();
    await page.getByRole("menuitemcheckbox", { name: "Tasks" }).click();
    await page.getByRole("menuitemcheckbox", { name: "Tasks" }).click();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
    expect(fake.commands()).toEqual([]);
  });

  test("busy after close: focus on the trigger, value from the daemon on 200", async ({
    fake,
    page,
  }) => {
    await signIn(page, fake);
    const release = fake.hold(`/api/items/${SPEC}/commands`);
    await trigger(page).click();
    await page.getByRole("menuitemcheckbox", { name: "Design" }).click();
    await page.keyboard.press("Escape");
    await expect(trigger(page)).toHaveAttribute("aria-busy", "true");
    await expect(trigger(page)).toBeFocused();
    await expect(trigger(page)).toHaveText("None");
    release();
    await expect(trigger(page)).toHaveAttribute("aria-busy", "false");
    await expect(trigger(page)).toHaveText("Design");
    await expect(trigger(page)).toBeFocused();
  });
});

test.describe("04 Editing Auto Approve · mobile sheet", () => {
  test.beforeEach(({ isMobile }) => test.skip(!isMobile, "mobile sheet"));

  test("Cancel sends nothing; Save sends the set once", async ({ fake, page }) => {
    await signIn(page, fake);
    await expect(trigger(page)).toHaveAttribute("aria-haspopup", "dialog");
    await trigger(page).click();
    const sheet = page.getByRole("dialog", { name: "Auto Approve" });
    await pick(sheet, "Design");
    await sheet.getByRole("button", { name: "Cancel" }).click();
    await expect(sheet).toHaveCount(0);
    expect(fake.commands()).toEqual([]);

    await trigger(page).click();
    await expect(sheet.getByRole("checkbox", { name: "Design" })).not.toBeChecked();
    await pick(sheet, "Tasks");
    await pick(sheet, "Requirements");
    await sheet.getByRole("button", { name: "Save" }).click();
    await expect(sheet).toHaveCount(0);
    await expect(trigger(page)).toHaveText("Requirements, Tasks");
    expect(sent(fake, "set-auto-approve")).toEqual([
      { kind: "set-auto-approve", set: ["requirements", "tasks"] },
    ]);
  });

  test("Save while busy: focus back on the trigger", async ({ fake, page }) => {
    await signIn(page, fake);
    const release = fake.hold(`/api/items/${SPEC}/commands`);
    await trigger(page).click();
    await pick(page, "Design");
    await page.getByRole("button", { name: "Save" }).click();
    await expect(trigger(page)).toHaveAttribute("aria-busy", "true");
    await expect(trigger(page)).toBeFocused();
    release();
    await expect(trigger(page)).toHaveText("Design");
  });
});

test.describe("Auto Approve Use default (D15)", () => {
  const unset = { ...spec, autoApproveSetting: { own: null, default: true } };

  test("desktop: picking a doc while on Use default starts from the resolved set", async ({
    fake,
    page,
    isMobile,
  }) => {
    test.skip(isMobile, "desktop Menu");
    fake.setItem(unset);
    await signIn(page, fake);
    await expect(trigger(page)).toHaveText("Default (On)");
    await trigger(page).click();
    const menu = page.getByRole("menu", { name: "Auto Approve" });
    await expect(
      menu.getByRole("menuitemradio", { name: "Use default (currently On)" }),
    ).toHaveAttribute("aria-checked", "true");
    await menu.getByRole("menuitemcheckbox", { name: "Design" }).click();
    await page.keyboard.press("Escape");
    await expect(trigger(page)).toHaveText("Requirements, Test cases, Tasks");
    expect(sent(fake, "set-auto-approve")).toEqual([
      { kind: "set-auto-approve", set: ["requirements", "test-cases", "tasks"] },
    ]);
  });

  test("desktop: Use default sends set null and shows what the default gives", async ({
    fake,
    page,
    isMobile,
  }) => {
    test.skip(isMobile, "desktop Menu");
    await signIn(page, fake);
    await expect(trigger(page)).toHaveText("None");
    await trigger(page).click();
    await page.getByRole("menuitemradio", { name: "Use default (currently On)" }).click();
    await expect(page.getByRole("menu")).toHaveCount(0);
    await expect(trigger(page)).toHaveText("Default (On)");
    expect(sent(fake, "set-auto-approve")).toEqual([{ kind: "set-auto-approve", set: null }]);
  });

  test("mobile: Use default and Choose documents in the sheet", async ({
    fake,
    page,
    isMobile,
  }) => {
    test.skip(!isMobile, "mobile sheet");
    await signIn(page, fake);
    await trigger(page).click();
    const sheet = page.getByRole("dialog", { name: "Auto Approve" });
    await expect(sheet.getByRole("radio", { name: "Choose documents" })).toBeChecked();
    await sheet.locator("label.px-radio", { hasText: "Use default (currently On)" }).click();
    await sheet.getByRole("button", { name: "Save" }).click();
    await expect(sheet).toHaveCount(0);
    await expect(trigger(page)).toHaveText("Default (On)");
    expect(sent(fake, "set-auto-approve")).toEqual([{ kind: "set-auto-approve", set: null }]);
  });

  test("read-only Spec item: Auto Approve as text with the resolved default", async ({
    fake,
    page,
  }) => {
    fake.setItem({ ...unset, writable: false });
    await signIn(page, fake);
    const row = page
      .locator(".px-kv")
      .filter({ has: page.locator("dt", { hasText: /^Auto Approve$/ }) });
    await expect(row).toContainText("Use default (currently On)");
    await expect(row.getByRole("button")).toHaveCount(0);
  });
});

test("Approvals triggers fit their value on one line, centred, at normal and narrow widths", async ({
  fake,
  page,
  isMobile,
}) => {
  fake.setItem({
    ...spec,
    autoApproveSetting: { own: null, default: true },
    autoMergeSetting: { own: null, default: true },
  });
  await signIn(page, fake);
  for (const width of isMobile ? [393, 320] : [1440, 1024, 768]) {
    await page.setViewportSize({ width, height: 900 });
    for (const b of [trigger(page), autoMerge(page)]) {
      const m = await b.evaluate((el) => {
        // The text node's line boxes: one per line it wraps onto.
        const text = document.createTreeWalker(el, NodeFilter.SHOW_TEXT).nextNode();
        const r = document.createRange();
        r.selectNodeContents(text ?? el);
        const lines = new Set([...r.getClientRects()].map((x) => Math.round(x.top))).size;
        const t = r.getBoundingClientRect();
        const box = el.getBoundingClientRect();
        return {
          lines,
          overflowY: el.scrollHeight - el.clientHeight,
          overflowX: el.scrollWidth - el.clientWidth,
          offCentre: Math.abs(t.top + t.height / 2 - (box.top + box.height / 2)),
        };
      });
      expect(m, `${width}px`).toEqual({
        lines: 1,
        overflowY: 0,
        overflowX: 0,
        offCentre: m.offCentre,
      });
      expect(m.offCentre, `${width}px centred`).toBeLessThanOrEqual(2);
    }
  }
  await expect(trigger(page)).toHaveText("Default (On)");
  await expect(trigger(page)).toHaveAttribute("title", "Use default (currently On)");
  await expect(autoMerge(page)).toHaveText("Default (Off)");
});

test("Auto Merge menu sends On, Off and Use default and shows the daemon value", async ({
  fake,
  page,
  isMobile,
}) => {
  await signIn(page, fake);
  await expect(autoMerge(page)).toHaveText("Default (Off)");
  await expect(autoMerge(page)).toHaveAttribute("aria-haspopup", isMobile ? "dialog" : "menu");
  await chooseMerge(page, isMobile, "On");
  await expect(autoMerge(page)).toHaveText("On");
  await chooseMerge(page, isMobile, "Off");
  await expect(autoMerge(page)).toHaveText("Off");
  await chooseMerge(page, isMobile, "Use default (currently Off)");
  await expect(autoMerge(page)).toHaveText("Default (Off)");
  await expect(autoMerge(page)).toBeFocused();
  expect(sent(fake, "set-auto-merge")).toEqual([
    { kind: "set-auto-merge", on: true },
    { kind: "set-auto-merge", on: false },
    { kind: "set-auto-merge", on: null },
  ]);
});

test("Auto Merge: choosing the current value sends nothing", async ({ fake, page, isMobile }) => {
  await signIn(page, fake);
  await chooseMerge(page, isMobile, "Use default (currently Off)");
  await expect(autoMerge(page)).toHaveText("Default (Off)");
  expect(sent(fake, "set-auto-merge")).toEqual([]);
});

test.describe(() => {
  test.use({ allowed: [/status of 409 /] });
  test("refusal keeps the daemon value and shows an Error toast", async ({
    fake,
    page,
    isMobile,
  }) => {
    fake.onCommand(() => ({ status: 409, body: ruleError("nothing-held") }));
    await signIn(page, fake);
    await chooseMerge(page, isMobile, "On");
    await expect(page.locator(".px-toasts")).toContainText("Nothing is held.");
    await expect(autoMerge(page)).toHaveText("Default (Off)");
    expect(sent(fake, "set-auto-merge")).toHaveLength(1);
  });
});

test("read-only Spec item: Auto Merge as text with the resolved default", async ({
  fake,
  page,
}) => {
  fake.setItem({ ...spec, writable: false });
  await signIn(page, fake);
  await expect(page.locator(".px-approvals__anchor")).toHaveCount(0);
  await expect(page.getByText("Use default (currently Off)")).toBeVisible();
});

test("Task item: sets Auto Merge through the control, shows Auto Approve (R9.8, R3.6)", async ({
  fake,
  page,
  isMobile,
}) => {
  await signIn(page, fake, `/items/${ONE_OFF}`);
  await expect(autoMerge(page)).toHaveText("Off");
  await expect(trigger(page)).toBeVisible();
  await chooseMerge(page, isMobile, "On");
  await expect(autoMerge(page)).toHaveText("On");
  expect(sent(fake, "set-auto-merge")).toEqual([{ kind: "set-auto-merge", on: true }]);
});
