import AxeBuilder from "@axe-core/playwright";
import type { Locator, Page } from "@playwright/test";
import type { CommandKind } from "../src/api";
import { applied, event, itemFor, ruleError } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { agentPicker } from "./picker";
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

const ID = "it_d1a1000005";

async function open(
  page: Page,
  fake: Fake,
  path: string,
  item = itemFor("in-progress", { id: ID }),
) {
  fake.setItem(item);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

const value = (scope: Page | Locator, field: string, text: string) =>
  scope.getByRole("button", { name: `${field}: ${text}`, exact: true });

const sent = (fake: Fake, kind: string) =>
  fake
    .commands()
    .filter((c) => c.body?.kind === kind)
    .map((c) => c.body);

// Dark checks only contrast, as in axe.spec.ts.
async function scan(page: Page, scheme: "light" | "dark") {
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  const axe = new AxeBuilder({ page });
  const { violations } = await (scheme === "light"
    ? axe.withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    : axe.withRules(["color-contrast"])
  ).analyze();
  const found = violations.map((v) => ({
    id: v.id,
    nodes: v.nodes.map((n) => `${n.target.join(" ")} ${n.html} :: ${n.failureSummary ?? ""}`),
  }));
  expect(found, `${scheme} axe`).toEqual([]);
}

test("Priority by mouse, then by keyboard: saved once, focus back on value", async ({
  fake,
  page,
}) => {
  await open(page, fake, `/items/${ID}`);
  await value(page, "Priority", "Not set").click();
  await page
    .getByRole("menu", { name: "Priority" })
    .getByRole("menuitemradio", { name: "High", exact: true })
    .click();
  await expect(value(page, "Priority", "High")).toBeFocused();
  expect(sent(fake, "edit-priority")).toEqual([expect.objectContaining({ priority: "high" })]);

  await page.keyboard.press("Enter");
  const menu = page.getByRole("menu", { name: "Priority" });
  await expect(menu.getByRole("menuitemradio", { name: "High", exact: true })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(menu).toHaveCount(0);
  await expect(value(page, "Priority", "Urgent")).toBeFocused();
  expect(sent(fake, "edit-priority")).toEqual([
    expect.objectContaining({ priority: "high" }),
    expect.objectContaining({ priority: "urgent" }),
  ]);
});

test.describe("board item dialog, desktop", () => {
  test.beforeEach(({ isMobile }) => test.skip(isMobile, "desktop dialog"));

  test("Escape in board item dialog closes the editor, keeps the dialog and old value", async ({
    fake,
    page,
  }) => {
    await open(page, fake, `/board?item=${ID}`);
    const dialog = page.locator(".px-item-dlg");
    await value(dialog, "Priority", "Not set").click();
    await expect(page.getByRole("menu", { name: "Priority" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu", { name: "Priority" })).toHaveCount(0);
    await expect(dialog).toBeVisible();
    await expect(value(dialog, "Priority", "Not set")).toBeVisible();
    expect(fake.commands()).toEqual([]);
  });

  test("Priority open, click Category: Priority closes unsent, Category opens", async ({
    fake,
    page,
  }) => {
    await open(page, fake, `/items/${ID}`);
    const priority = page.getByRole("menu", { name: "Priority" });
    await value(page, "Priority", "Not set").click();
    await expect(priority).toBeVisible();
    await value(page, "Category", "Not set").click();
    await expect(priority).toHaveCount(0);
    await expect(page.getByRole("menu", { name: "Category" })).toBeVisible();
    await expect(value(page, "Priority", "Not set")).toHaveAttribute("aria-expanded", "false");
    expect(fake.commands()).toEqual([]);
  });

  for (const [field, popup, done] of [
    ["Priority", "menu", "High"],
    ["Skips", "dialog", "Cancel"],
  ] as const)
    for (const width of [1280, 640])
      test(`${field} at ${width} px: the dialog body does not scroll, the popup stays inside the panel`, async ({
        fake,
        page,
      }) => {
        await page.setViewportSize({ width, height: 900 });
        await open(page, fake, `/board?item=${ID}`);
        const body = page.locator(".px-dialog__body", { has: page.locator(".px-item-dlg") });
        const trigger = page
          .locator(".px-item-dlg")
          .getByRole("button", { name: new RegExp(`^${field}: `) });
        // A click on a target still scaling in retries, and the retry scrolls it to an edge itself.
        await expect
          .poll(() =>
            page
              .locator(".px-dialog", { has: page.locator(".px-item-dlg") })
              .evaluate((el) => el.getAnimations().length),
          )
          .toBe(0);
        // Start inside the body's view, so no click needs a scroll.
        await trigger.evaluate((el) => el.scrollIntoView({ block: "center" }));
        const top = await body.evaluate((el) => el.scrollTop);
        await trigger.click();
        const pop = page.getByRole(popup, { name: field });
        await expect(pop).toBeVisible();
        await expect
          .poll(() =>
            pop.evaluate((el) => {
              const r = el.getBoundingClientRect();
              const p = el.closest(".px-dialog")?.getBoundingClientRect();
              return !!p && r.left >= p.left && r.right <= p.right;
            }),
          )
          .toBe(true);
        expect(await body.evaluate((el) => el.scrollTop)).toBe(top);
        await pop.getByRole(popup === "menu" ? "menuitemradio" : "button", { name: done }).click();
        await expect(pop).toHaveCount(0);
        expect(await body.evaluate((el) => el.scrollTop)).toBe(top);
      });

  test("Agent and model popover in the board dialog at 640 px: Select menu fully visible, no sideways scroll", async ({
    fake,
    page,
  }) => {
    await page.setViewportSize({ width: 640, height: 900 });
    await open(page, fake, `/board?item=${ID}`);
    await page
      .locator(".px-item-dlg")
      .getByRole("button", { name: /^Agent and model: / })
      .click();
    const pop = page.getByRole("dialog", { name: "Agent and model" });
    await expect(pop).toBeVisible();
    const agent = agentPicker(pop, "Agent");
    await expect(agent).toBeVisible();
    await agent.click();
    const menu = page.getByRole("menu", { name: "Agent" });
    await expect(menu).toBeVisible();
    await expect
      .poll(() =>
        menu.evaluate((el) => {
          const r = el.getBoundingClientRect();
          return r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight;
        }),
      )
      .toBe(true);
    await expect
      .poll(() =>
        page.evaluate(() =>
          Math.max(
            document.documentElement.scrollWidth - document.documentElement.clientWidth,
            ...[...document.querySelectorAll<HTMLElement>(".px-item-dlg, [role='dialog']")].map(
              (el) => el.scrollWidth - el.clientWidth,
            ),
          ),
        ),
      )
      .toBe(0);

    const option = menu.getByRole("menuitemradio").first();
    const name = await option
      .locator(".px-menu__text")
      .evaluate((el) => el.childNodes[0]?.textContent ?? "");
    await option.click();
    await expect(menu).toHaveCount(0);
    await expect(agent).toHaveText(name);
    await pop.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(pop).toHaveCount(0);
    expect(fake.commands()).toEqual([]);
  });
});

test.describe(() => {
  test.use({ allowed: [/status of 422 /] });
  test("refused edit: error at the field, old value kept", async ({ fake, page }) => {
    fake.onCommand(() => ({
      status: 422,
      body: ruleError({ "size-not-allowed": { ty: "spec" } }),
    }));
    await open(page, fake, `/items/${ID}`, itemFor("in-progress", { id: ID, type: "spec" }));
    const size = value(page, "Size", "Not set");
    await size.click();
    await page
      .getByRole("menu", { name: "Size" })
      .getByRole("menuitemradio", { name: "Small", exact: true })
      .click();
    const row = page.locator(".px-kv").filter({ has: size });
    await expect(row.getByRole("alert")).toHaveText("A Spec is Small, Medium or Large.");
    await expect(size).toHaveText("Not set");
    expect(sent(fake, "edit-size")).toHaveLength(1);
  });
});

test("remote change while the Priority menu is open: note shows, menu stays, other rows keep their boxes", async ({
  fake,
  page,
}) => {
  await open(page, fake, `/items/${ID}`);
  const menu = page.getByRole("menu", { name: "Priority" });
  await value(page, "Priority", "Not set").click();
  await expect(menu).toBeVisible();
  const rows = () =>
    page
      .locator(".px-kv")
      .filter({ hasNot: page.getByRole("menu") })
      .evaluateAll((els) =>
        els.map((e) => {
          const r = e.getBoundingClientRect();
          return [r.x, r.y, r.width, r.height];
        }),
      );
  const before = await rows();
  fake.setItem({ ...itemFor("in-progress", { id: ID }), priority: "high" });
  fake.emit({ ...event(ID), id: { item: ID, key: "k-priority-remote", group: 0 } });
  await expect(page.getByText("Changed to High since you opened it.")).toBeVisible();
  await expect(menu).toBeVisible();
  await expect.poll(rows).toEqual(before);
});

test("Type menu of a Spec without a size: only the types, the size group comes after a pick that needs one", async ({
  fake,
  page,
}) => {
  await open(page, fake, `/items/${ID}`, itemFor("planned", { id: ID, type: "spec" }));
  await value(page, "Type", "Spec").click();
  const menu = page.getByRole("menu", { name: "Type" });
  await expect(menu.getByRole("menuitemradio")).toHaveText(["Task", "Spec", "Spike"]);
  await expect(menu.getByRole("group", { name: "Choose a size." })).toHaveCount(0);
});

// Item it_d1a1000005 at 700 px: the dialog's Details column is 200 px, and its body clips what lies outside. "low" is a short window: the value sits near the body's foot, so the menu opens upward.
for (const at of ["top", "card", "low"] as const)
  test(`remote change while the Priority menu is open, board dialog at 700 px, scrolled to ${at}: the note lies inside the dialog body, the options keep their boxes`, async ({
    fake,
    page,
    isMobile,
  }) => {
    test.skip(isMobile, "desktop dialog");
    await page.setViewportSize({ width: 700, height: at === "low" ? 560 : 900 });
    await open(page, fake, `/board?item=${ID}`);
    const body = page.locator(".px-dialog__body", { has: page.locator(".px-item-dlg") });
    await expect
      .poll(() =>
        page
          .locator(".px-dialog", { has: page.locator(".px-item-dlg") })
          .evaluate((el) => el.getAnimations().length),
      )
      .toBe(0);
    const trigger = value(page.locator(".px-item-dlg"), "Priority", "Not set");
    await body.evaluate((el, at) => {
      if (at !== "card") el.scrollTop = 0;
      else if (at === "card") {
        const card = el.querySelector(".px-item__side")?.firstElementChild ?? el;
        el.scrollTop += card.getBoundingClientRect().top - el.getBoundingClientRect().top;
      }
    }, at);
    await trigger.click();
    const menu = page.getByRole("menu", { name: "Priority" });
    await expect(menu).toBeVisible();
    const panel = page.locator(".px-menu", { has: menu });
    expect(await panel.evaluate((el) => el.hasAttribute("data-up"))).toBe(at === "low");
    const options = () =>
      menu
        .getByRole("menuitemradio")
        .evaluateAll((els) =>
          els.map((e) => [e.getBoundingClientRect().x, e.getBoundingClientRect().y]),
        );
    await expect.poll(async () => (await options()).length).toBe(4);
    const before = await options();
    fake.setItem({ ...itemFor("in-progress", { id: ID }), priority: "low" });
    fake.emit({ ...event(ID), id: { item: ID, key: "k-priority-remote", group: 0 } });
    const note = page.getByText("Changed to Low since you opened it.");
    await expect(note).toBeVisible();
    await expect(menu).toBeVisible();
    await expect
      .poll(() =>
        note.evaluate((el) => {
          const r = el.getBoundingClientRect();
          const b = el.closest(".px-dialog__body")?.getBoundingClientRect();
          return (
            !!b && r.left >= b.left && r.right <= b.right && r.top >= b.top && r.bottom <= b.bottom
          );
        }),
      )
      .toBe(true);
    await expect.poll(options).toEqual(before);
  });

test.describe(() => {
  test.beforeEach(({ isMobile }) => test.skip(!isMobile, "phone sheet"));
  test("phone: Skips sheet saves with Reason", async ({ fake, page }) => {
    await open(page, fake, `/items/${ID}`, itemFor("in-progress", { id: ID, type: "spec" }));
    await value(page, "Skips", "None").click();
    const sheet = page.getByRole("dialog", { name: "Skips" });
    await expect(sheet).toBeVisible();
    await sheet.locator("label.px-check", { hasText: "Skip Code Review" }).click();
    await expect(sheet.getByRole("checkbox", { name: "Skip Code Review" })).toBeChecked();
    await sheet.getByRole("textbox", { name: "Reason" }).fill("Done in review");
    await sheet.getByRole("button", { name: "Save", exact: true }).click();
    await expect(sheet).toHaveCount(0);
    await expect(value(page, "Skips", "Code Review")).toBeVisible();
    expect(sent(fake, "set-skips")).toEqual([
      expect.objectContaining({ skips: ["code-review"], reason: "Done in review" }),
    ]);
  });
});

for (const scheme of ["light", "dark"] as const) {
  test(`axe: Priority menu open, ${scheme}`, async ({ fake, page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await open(page, fake, `/items/${ID}`);
    await value(page, "Priority", "Not set").click();
    await expect(page.getByRole("menu", { name: "Priority" })).toBeVisible();
    await scan(page, scheme);
  });

  test(`axe: Skips save editor open, ${scheme}`, async ({ fake, page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await open(page, fake, `/items/${ID}`);
    await value(page, "Skips", "None").click();
    await expect(page.getByRole("dialog", { name: "Skips" })).toBeVisible();
    await scan(page, scheme);
  });
}

test("remote change, then a pick of the value at open: one edit-priority with it, the row shows it", async ({
  fake,
  page,
}) => {
  await open(page, fake, `/items/${ID}`, itemFor("in-progress", { id: ID, priority: "medium" }));
  await value(page, "Priority", "Medium").click();
  const menu = page.getByRole("menu", { name: "Priority" });
  await expect(menu).toBeVisible();
  fake.setItem(itemFor("in-progress", { id: ID, priority: "low" }));
  fake.emit({ ...event(ID), id: { item: ID, key: "k-priority-remote", group: 0 } });
  await expect(page.getByText("Changed to Low since you opened it.")).toBeVisible();
  await expect(menu.getByRole("menuitemradio", { name: "Low", exact: true })).toBeChecked();
  await menu.getByRole("menuitemradio", { name: "Medium", exact: true }).click();
  await expect(value(page, "Priority", "Medium")).toBeVisible();
  expect(sent(fake, "edit-priority")).toEqual([expect.objectContaining({ priority: "medium" })]);
});

test("two saves at once, the older 200 lands last: the newer value stays", async ({
  fake,
  page,
}) => {
  let cur = itemFor("in-progress", { id: ID });
  let n = 0;
  fake.onCommand((_id, body) => {
    const b = body as CommandKind;
    if (b.kind === "edit-priority") cur = { ...cur, priority: b.priority };
    if (b.kind === "edit-category") cur = { ...cur, category: b.category };
    fake.setItem(cur);
    const ev = { ...event(ID), id: { item: ID, key: `k-save-${++n}`, group: 0 } };
    return { status: 200, body: { ...applied(cur), events: [ev] } };
  });
  // The Priority answer waits until the Category save has landed.
  let release = () => {};
  const held = new Promise<void>((r) => {
    release = r;
  });
  let first = true;
  await page.route(`**/api/items/${ID}/commands`, async (route) => {
    const res = await route.fetch();
    if (first) {
      first = false;
      await held;
    }
    await route.fulfill({ response: res });
  });
  await open(page, fake, `/items/${ID}`);
  await value(page, "Priority", "Not set").click();
  await page
    .getByRole("menu", { name: "Priority" })
    .getByRole("menuitemradio", { name: "High" })
    .click();
  await expect.poll(() => sent(fake, "edit-priority").length).toBe(1);
  await value(page, "Category", "Not set").click();
  await page
    .getByRole("menu", { name: "Category" })
    .getByRole("menuitemradio", { name: "Bug" })
    .click();
  await expect(value(page, "Category", "Bug")).toBeVisible();
  release();
  await expect(value(page, "Priority", "High")).toHaveAttribute("aria-busy", "false");
  await expect(value(page, "Category", "Bug")).toBeVisible();
});

test("a press on the remote-change note keeps the menu's keys: arrows move through the options, Tab closes it", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "the phone sheet puts the note above its menu, outside the panel");
  await open(page, fake, `/items/${ID}`);
  await value(page, "Priority", "Not set").click();
  const menu = page.getByRole("menu", { name: "Priority" });
  await expect(menu).toBeVisible();
  fake.setItem({ ...itemFor("in-progress", { id: ID }), priority: "high" });
  fake.emit({ ...event(ID), id: { item: ID, key: "k-priority-remote", group: 0 } });
  const note = page.getByText("Changed to High since you opened it.");
  await note.click();
  await page.keyboard.press("ArrowDown");
  await expect(menu.getByRole("menuitemradio").first()).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(menu.getByRole("menuitemradio").nth(1)).toBeFocused();
  await note.click();
  await page.keyboard.press("Tab");
  await expect(menu).toHaveCount(0);
});

test.describe("in a dialog, a popup flips when its kept side loses its room", () => {
  test.beforeEach(({ isMobile }) => test.skip(isMobile, "desktop dialog"));

  async function settle(page: Page) {
    await expect
      .poll(() => page.locator(".px-dialog").evaluate((el) => el.getAnimations().length))
      .toBe(0);
  }
  async function dialog(page: Page, fake: Fake, height: number) {
    await page.setViewportSize({ width: 700, height });
    await open(page, fake, `/board?item=${ID}`);
    await settle(page);
  }
  const up = (panel: Locator) => panel.evaluate((el) => el.hasAttribute("data-up"));
  /** Inside the window, with every option reachable without a cut: no height cap took the options' room. */
  const whole = (panel: Locator) =>
    panel.evaluate((el) => {
      const r = el.getBoundingClientRect();
      const list = el.querySelector<HTMLElement>(":scope > [role=menu]") ?? el;
      return r.top >= 0 && r.bottom <= innerHeight && list.scrollHeight <= list.clientHeight + 1;
    });
  const opened = async (page: Page, name: string) => {
    await expect(page.getByRole("menu", { name })).toBeVisible();
    // The panel: the menu itself, or the box that holds the menu and its head line.
    const m = `[role="menu"][aria-label="${name}"]`;
    return page.locator(`.px-menu${m}, .px-menu:has(> ${m})`);
  };
  type Target = {
    /** On a page, not in a dialog: no dialog body to scroll. */
    page?: true;
    go(page: Page, fake: Fake, height: number): Promise<void>;
    opener(page: Page): Locator;
    show(page: Page, fake: Fake): Promise<Locator>;
  };
  const targets: Record<string, Target> = {
    "the Priority menu with its remote-change note": {
      go: dialog,
      opener: (page) => value(page.locator(".px-item-dlg"), "Priority", "Not set"),
      async show(page, fake) {
        await this.opener(page).click();
        const panel = await opened(page, "Priority");
        fake.setItem({ ...itemFor("in-progress", { id: ID }), priority: "low" });
        fake.emit({ ...event(ID), id: { item: ID, key: "k-priority-remote", group: 0 } });
        await expect(panel.getByText("Changed to Low since you opened it.")).toBeVisible();
        return panel;
      },
    },
    "a plain Menu (Auto Merge)": {
      go: dialog,
      opener: (page) =>
        page
          .locator(".px-item-dlg .px-kv")
          .filter({ has: page.locator("dt", { hasText: /^Auto Merge$/ }) })
          .getByRole("button"),
      async show(page) {
        await this.opener(page).click();
        return opened(page, "Auto Merge");
      },
    },
    // Select renders this same Menu; no Select sits straight in a dialog body (Agent's is inside a popover that moves itself), so it is checked on the Edit page.
    "a Select (Priority, Edit page)": {
      page: true,
      async go(page, fake, height) {
        await page.setViewportSize({ width: 700, height });
        await open(page, fake, `/items/${ID}/edit`);
      },
      opener: (page) => page.locator('[data-field="priority"] button.px-select'),
      async show(page) {
        await this.opener(page).click();
        return opened(page, "Priority");
      },
    },
  };
  /** Scrolls the dialog body so `opener` sits at its top edge, 8 px inside. */
  const toTop = (opener: Locator) =>
    opener.evaluate((o) => {
      const el = o.closest(".px-dialog__body") as HTMLElement;
      el.scrollTop += o.getBoundingClientRect().top - el.getBoundingClientRect().top - 8;
    });
  const pickLast = async (panel: Locator) => {
    await panel.locator('[role^="menuitem"]:not([aria-disabled="true"])').last().click();
    await expect(panel).toHaveCount(0);
  };

  for (const [name, t] of Object.entries(targets)) {
    if (!t.page)
      test(`${name}: a dialog body scroll that moves its opener towards its side flips it, whole and usable`, async ({
        fake,
        page,
      }) => {
        await t.go(page, fake, 560);
        await toTop(t.opener(page));
        const panel = await t.show(page, fake);
        const was = await up(panel);
        // Step by step, as a person's scroll, until the opener's move leaves the kept side too little room.
        const body = page.locator(".px-dialog__body");
        for (let i = 0; i < 40 && (await up(panel)) === was; i++) {
          const moved = await body.evaluate(
            (el, d) => {
              const at = el.scrollTop;
              el.scrollTop += d;
              return el.scrollTop !== at;
            },
            was ? 20 : -20,
          );
          if (!moved) break;
        }
        await expect.poll(() => up(panel)).toBe(!was);
        await expect.poll(() => whole(panel)).toBe(true);
        await pickLast(panel);
      });

    test(`${name}: a window that gets shorter flips it above, whole and usable`, async ({
      fake,
      page,
    }) => {
      await t.go(page, fake, 900);
      await t.opener(page).evaluate((el) => el.scrollIntoView({ block: "center" }));
      const panel = await t.show(page, fake);
      await expect.poll(() => up(panel)).toBe(false);
      // The shortest window where it still fits below depends on the layout, so the window shrinks until it flips.
      for (let h = 880; h >= 400 && !(await up(panel)); h -= 20)
        await page.setViewportSize({ width: 700, height: h });
      await expect.poll(() => up(panel)).toBe(true);
      await expect.poll(() => whole(panel)).toBe(true);
      await pickLast(panel);
    });
  }

  test("a dialog that gets shorter moves the opener towards the menu's side: the menu flips, whole and usable", async ({
    fake,
    page,
  }) => {
    const t = targets["a plain Menu (Auto Merge)"];
    await t.go(page, fake, 560);
    await t.opener(page).evaluate((el) => el.scrollIntoView({ block: "center" }));
    const panel = await t.show(page, fake);
    await expect.poll(() => up(panel)).toBe(false);
    // Leaves the menu about 10 px of room below it, so a small move of the opener takes that room.
    await panel.evaluate((el) => {
      const body = document.querySelector(".px-dialog__body") as HTMLElement;
      body.scrollTop -= innerHeight - 8 - el.getBoundingClientRect().bottom - 10;
    });
    await expect.poll(() => up(panel)).toBe(false);
    // The panel is centred, so each 10 px it loses moves the opener 5 px down; the body's size changes, not its scroll.
    const dlg = page.locator(".px-dialog");
    for (let i = 0; i < 40 && !(await up(panel)); i++)
      await dlg.evaluate((el) => {
        el.style.height = `${el.getBoundingClientRect().height - 10}px`;
      });
    await expect.poll(() => up(panel)).toBe(true);
    await expect.poll(() => whole(panel)).toBe(true);
    await pickLast(panel);
  });

  test("700x300: the options scroll inside the panel, the note stays whole and in place", async ({
    fake,
    page,
  }) => {
    await dialog(page, fake, 300);
    const trigger = value(page.locator(".px-item-dlg"), "Priority", "Not set");
    // The middle of the window, where the menu fits on neither side: the fixed top may cover it, so by keyboard.
    await trigger.evaluate((el) => {
      const r = el.getBoundingClientRect();
      const body = document.querySelector(".px-dialog__body") as HTMLElement;
      body.scrollTop += r.top + r.height / 2 - innerHeight / 2;
      (el as HTMLElement).focus({ preventScroll: true });
    });
    await page.keyboard.press("Enter");
    const menu = page.getByRole("menu", { name: "Priority" });
    await expect(menu).toBeVisible();
    const options = () =>
      menu
        .getByRole("menuitemradio")
        .evaluateAll((els) =>
          els.map((e) => [e.getBoundingClientRect().x, e.getBoundingClientRect().y]),
        );
    await expect.poll(async () => (await options()).length).toBe(4);
    const before = await options();
    fake.setItem({ ...itemFor("in-progress", { id: ID }), priority: "low" });
    fake.emit({ ...event(ID), id: { item: ID, key: "k-priority-remote", group: 0 } });
    const note = page.getByText("Changed to Low since you opened it.");
    await expect(note).toBeVisible();
    await expect.poll(options).toEqual(before);
    const box = () =>
      note.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const p = el.closest(".px-menu")?.getBoundingClientRect();
        const whole =
          !!p && r.top >= p.top && r.bottom <= p.bottom && r.top >= 0 && r.bottom <= innerHeight;
        return whole ? [r.x, r.y] : null;
      });
    await expect.poll(box).not.toBeNull();
    const at = await box();
    await expect.poll(() => menu.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true);
    await menu.evaluate((el) => {
      el.scrollTop = el.scrollHeight;
    });
    await expect.poll(() => menu.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
    await expect.poll(box).toEqual(at);
  });
});
