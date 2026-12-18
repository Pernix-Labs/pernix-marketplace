import type { Page } from "@playwright/test";
import type { ItemView } from "../src/api";
import { advance } from "./clock";
import { AT, blocksDoc, event, LINES, lines, ONE_OFF, SPEC, spec } from "./fake/fixtures";
import { BREAKS } from "./fake/mix";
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

const DESIGN = `/items/${SPEC}/attachments/${AT.design}`;
const PLAN = `/items/${ONE_OFF}/attachments/${AT.file}`;

async function open(page: Page, fake: Fake, path = DESIGN) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(rows(page)).toHaveCount(4);
}

const rows = (page: Page) => page.locator(".px-annotate__row");
const gutter = (page: Page, from: number, to: number) =>
  page.getByRole("button", { name: `Lines ${from} to ${to}`, exact: true });
const line = (page: Page, n: number) =>
  page.getByRole("button", { name: `Line ${n}`, exact: true });
const cards = (page: Page) => page.locator(".px-note");
const card = (page: Page, n: number) =>
  cards(page).filter({ has: page.locator(".px-note__num", { hasText: new RegExp(`^${n}$`) }) });
const sentList = (page: Page) => page.locator(".px-sentnotes > summary");
const plus = (page: Page) => page.getByRole("button", { name: /^Add note on / });
const reqbar = (page: Page) => page.locator(".px-reqbar");
const requestBtn = (page: Page) =>
  reqbar(page).getByRole("button", { name: /^(Request changes \(\d+\)|Sending…)$/ });
const editor = (page: Page) => page.getByRole("textbox", { name: "Note" });
const save = (page: Page) => page.getByRole("button", { name: "Save", exact: true });
const kinds = (fake: Fake) => fake.commands().map((c) => c.body?.kind);
const canvas = (page: Page) =>
  page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue("--canvas").trim(),
  );

async function addNote(page: Page, text: string) {
  await line(page, 3).click();
  await plus(page).click();
  await editor(page).fill(text);
}

test.describe("14 states", () => {
  test("Empty: tasks.md has no notes and no Request changes bar", async ({ page, fake }) => {
    await open(page, fake, `/items/${SPEC}/attachments/${AT.tasks}`);
    await expect(page.getByRole("heading", { name: "Notes" })).toBeVisible();
    await expect(cards(page)).toHaveCount(0);
    await expect(reqbar(page)).toHaveCount(0);
    await expect(plus(page)).toHaveCount(0);
  });

  test("Selecting a passage: gutter, Shift+Arrow extend, Escape clears", async ({
    page,
    fake,
  }, info) => {
    await open(page, fake);
    await line(page, 3).click();
    await expect(line(page, 3)).toHaveAttribute("aria-pressed", "true");
    await expect(plus(page)).toHaveAccessibleName(`Add note on line 3`);
    await expect(plus(page)).toBeVisible();
    await line(page, 3).press("Shift+ArrowDown");
    await expect(plus(page)).toHaveAccessibleName(`Add note on lines 3–4`);
    await line(page, 3).press("Shift+ArrowDown");
    await expect(plus(page)).toHaveAccessibleName(`Add note on lines 3–8`);
    await expect(gutter(page, 6, 8)).toHaveAttribute("aria-pressed", "true");
    const size = info.project.name === "mobile" ? 44 : 24;
    expect(await plus(page).boundingBox()).toMatchObject({ width: size, height: size });
    await page.keyboard.press("Escape");
    await expect(plus(page)).toHaveCount(0);
    await expect(line(page, 3)).toHaveAttribute("aria-pressed", "false");

    if (info.project.name === "mobile") return;
    const from = await rows(page).nth(1).locator(".px-annotate__block").boundingBox();
    const to = await rows(page).nth(2).locator(".px-annotate__block").boundingBox();
    if (!from || !to) throw new Error("no block boxes");
    await page.mouse.move(from.x + 4, from.y + 6);
    await page.mouse.down();
    await page.mouse.move(to.x + 20, to.y + to.height - 6, { steps: 5 });
    await page.mouse.up();
    await expect(plus(page)).toHaveAccessibleName(`Add note on lines 3–8`);
  });

  test("Adding a note: add-note with target and lines, card numbered", async ({ page, fake }) => {
    await open(page, fake);
    await expect(page.getByRole("link", { name: "Request changes" })).toHaveCount(0);
    await addNote(page, "Third note");
    await save(page).click();
    await expect(card(page, 3)).toContainText("Third note");
    await expect(editor(page)).toHaveCount(0);
    const add = fake.commands().find((c) => c.body?.kind === "add-note");
    expect(add?.body).toEqual({
      kind: "add-note",
      target: AT.design,
      lines: { start: 3, end: 3 },
      body: "Third note",
    });
    expect(add?.key).toBeTruthy();
    await expect(sentList(page)).toHaveText("Sent notes (1)");
    await expect(requestBtn(page)).toHaveText("Request changes (2)");
  });

  test("With notes: sent and draft cards, counts, highlights", async ({ page, fake }) => {
    await open(page, fake);
    await expect(cards(page)).toHaveCount(2);
    await expect(sentList(page)).toHaveText("Sent notes (1)");
    await expect(card(page, 1)).toContainText("Note 1");
    await expect(page.locator(".px-sentnotes").locator(card(page, 1))).toHaveCount(1);
    await expect(card(page, 1).locator("button")).toHaveCount(1);
    await expect(card(page, 2).getByRole("button", { name: "Edit note" })).toBeVisible();
    await expect(card(page, 2).getByRole("button", { name: "Delete note" })).toBeVisible();
    await expect(gutter(page, 6, 8)).toHaveAttribute("aria-describedby", "px-note-nt_0000000002");
    await expect(page.locator(".px-annotate__block--note")).toHaveCount(1);
    await expect(page.locator(".px-annotate__block [data-note]")).toHaveCount(0);
    await expect(requestBtn(page)).toHaveText("Request changes (1)");
  });

  test("Editing a note: edit-note with the new body", async ({ page, fake }) => {
    await open(page, fake);
    await card(page, 2).getByRole("button", { name: "Edit note" }).click();
    await expect(editor(page)).toHaveValue("Note 2");
    await editor(page).fill("Note 2 edited");
    await save(page).click();
    await expect(card(page, 2)).toContainText("Note 2 edited");
    expect(fake.commands().find((c) => c.body?.kind === "edit-note")?.body).toEqual({
      kind: "edit-note",
      note: "nt_0000000002",
      body: "Note 2 edited",
    });
  });

  test("Sending (held), then Sent with copyable CLI line", async ({ page, fake }, info) => {
    await open(page, fake);
    if (info.project.name === "mobile") {
      await expect(reqbar(page)).toHaveClass(/px-reqbar--dock/);
      const notes = page.getByRole("complementary", { name: "Notes" });
      await expect(notes.locator(".px-reqbar")).toHaveCount(1);
      await expect(reqbar(page)).toHaveCSS("position", "sticky");
      await expect(reqbar(page)).toHaveCSS("bottom", "0px");
    }
    const release = fake.hold(`/api/items/${SPEC}/commands`);
    await requestBtn(page).click();
    await expect(requestBtn(page)).toHaveText("Sending…");
    await expect(reqbar(page)).toHaveAttribute("aria-busy", "true");
    await expect(requestBtn(page)).toBeDisabled();
    release();
    const sent = page.locator(".px-reqsent");
    await expect(sent).toContainText(`Changes requested. Agents watching ${SPEC} were notified.`);
    const line = `pernix item notes ${SPEC} design.md`;
    await expect(sent).toContainText(line);
    await sent.getByRole("button", { name: "Copy", exact: true }).click();
    await expect(page.locator(".px-tip")).toHaveText("Copied");
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(line);
    expect(fake.commands().map((c) => c.body)).toEqual([
      { kind: "request-changes", target: AT.design },
    ]);
    await expect(page.locator(".px-sentnotes").locator(card(page, 2))).toHaveCount(1);
    await expect(reqbar(page)).toHaveCount(0);
    await expect(page.locator(".px-docswitch .px-pip--changes-requested")).toHaveCount(1);
  });

  test("Custom markdown file: file header, no doc pip, same notes flow", async ({ page, fake }) => {
    await open(page, fake, PLAN);
    await expect(page.locator(".px-annotate__name")).toHaveText("plan.md");
    await expect(page.locator(".px-annotate__detail")).toContainText("Attachment · added by");
    await expect(page.getByRole("link", { name: "Close" })).toHaveAttribute(
      "href",
      `/items/${ONE_OFF}`,
    );
    await expect(page.getByRole("navigation", { name: "Spec docs" })).toHaveCount(0);
    await expect(page.locator(".px-pip")).toHaveCount(0);
    await expect(card(page, 1)).toContainText("Note 1");
    await expect(requestBtn(page)).toHaveText("Request changes (1)");
    await addNote(page, "Plan note");
    await save(page).click();
    await expect(card(page, 2)).toContainText("Plan note");
    expect(fake.commands().map((c) => c.item)).toEqual([ONE_OFF]);
  });

  test("Done while a note is open: the note editor and its text stay on screen", async ({
    page,
    fake,
  }) => {
    fake.setItem({ ...spec, notes: [] });
    await page.clock.install();
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(DESIGN);
    await addNote(page, "Keep me");
    fake.setItem({ ...spec, status: "done", notes: [] });
    fake.emit(event(SPEC, "status"));
    await advance(page, fake, 10_000);
    await expect(editor(page)).toHaveValue("Keep me");
    await expect(page.locator(".px-annotate__notes")).toBeVisible();
  });

  test("Read-only item Done: notes and highlights show, nothing can be added or sent", async ({
    page,
    fake,
  }) => {
    fake.setItem({ ...spec, status: "done" });
    await open(page, fake);
    await expect(cards(page)).toHaveCount(2);
    await expect(page.locator(".px-annotate__block--note")).toHaveCount(1);
    await expect(page.locator(".px-annotate__block [data-note]")).toHaveCount(0);
    await expect(
      cards(page).getByRole("button", { name: /^(Send|Edit|Delete) note$/ }),
    ).toHaveCount(0);
    await expect(reqbar(page)).toHaveCount(0);
    await expect(line(page, 3)).toBeDisabled();
    await rows(page).nth(1).locator(".px-annotate__block").click();
    await expect(plus(page)).toHaveCount(0);
    expect(fake.commands()).toEqual([]);
  });

  test("With notes · Dark", async ({ page, fake }) => {
    await page.emulateMedia({ colorScheme: "dark" });
    await open(page, fake);
    await expect(cards(page)).toHaveCount(2);
    await expect(requestBtn(page)).toHaveText("Request changes (1)");
    const dark = await canvas(page);
    await page.emulateMedia({ colorScheme: "light" });
    expect(await canvas(page)).not.toBe(dark);
  });
});

test.describe("per-source-line gutter (R6)", () => {
  const doc = (i: number) => `/items/${LINES}/attachments/${lines.attachments[i].id}`;
  const units = (page: Page) => page.locator(".px-annotate__gutter");
  const MIX = [
    "Lines 1 to 1",
    ...[3, 4, 5].map((n) => `Line ${n}`),
    "Lines 7 to 8",
    ...[
      8, 9, 11, 13, 14, 17, 18, 21, 22, 24, 25, 27, 29, 32, 33, 36, 38, 40, 42, 43, 45, 47, 48,
    ].map((n) => `Line ${n}`),
  ];

  async function openDoc(page: Page, fake: Fake, i: number) {
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(doc(i));
    await expect(rows(page).first()).toBeVisible();
  }

  test("gutter numbers each list item and code line; note on one list item", async ({
    page,
    fake,
  }) => {
    await openDoc(page, fake, 0);
    await expect(units(page)).toHaveCount(MIX.length);
    expect(
      await units(page).evaluateAll((bs) => bs.map((b) => b.getAttribute("aria-label"))),
    ).toEqual(MIX);
    await expect
      .poll(() =>
        units(page).evaluateAll(
          (bs) =>
            bs
              .map((b) => b.getBoundingClientRect())
              .sort((a, b) => a.top - b.top)
              .filter((r, i, rs) => i > 0 && r.top < rs[i - 1].bottom - 0.5).length,
        ),
      )
      .toBe(0);
    const qb = page.locator(".px-annotate__block li", { hasText: /^qb$/ });
    await qb.evaluate(async (li) => {
      getSelection()?.setBaseAndExtent(li.firstChild as Node, 0, li.firstChild as Node, 2);
      await new Promise((r) => setTimeout(r, 50));
      li.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
    });
    await expect(plus(page)).toHaveAccessibleName(`Add note on line 25`);
    await expect(line(page, 25)).toHaveAttribute("aria-pressed", "true");
    await expect(qb).toHaveAttribute("data-on", "");
    await plus(page).click();
    await editor(page).fill("Only qb");
    await save(page).click();
    await expect(cards(page).filter({ hasText: "Only qb" })).toBeVisible();
    const add = fake.commands().find((c) => c.body?.kind === "add-note");
    expect(add?.body).toMatchObject({ kind: "add-note", lines: { start: 25, end: 25 } });
    await expect(page.locator(".px-annotate__block [data-note]")).toHaveCount(1);
    await expect(qb).toHaveAttribute("data-note", "");
    await expect(page.locator(".px-annotate__block--note")).toHaveCount(0);
    await expect(line(page, 25)).toHaveAttribute("aria-describedby", /px-note-/);
    await expect(line(page, 24)).not.toHaveAttribute("aria-describedby");
  });

  test("paragraph lines numbered; inline code paragraph keeps its block range", async ({
    page,
    fake,
  }) => {
    for (const [i, name] of Object.keys(BREAKS).entries()) {
      await openDoc(page, fake, i + 1);
      if (name === "codeSpan") {
        await expect(units(page)).toHaveCount(1);
        await expect(gutter(page, 1, 2)).toBeVisible();
        continue;
      }
      await expect(units(page)).toHaveCount(3);
      for (const n of [1, 2, 3]) {
        const text = page.locator(`.px-annotate__block [data-row="${n - 1}"]`).first();
        await expect
          .poll(async () => {
            const [b, t] = [await line(page, n).boundingBox(), await text.boundingBox()];
            return b && t ? Math.abs(b.y - t.y) : 99;
          }, name)
          .toBeLessThan(1);
      }
    }
  });

  test("inline code paragraph renders as today with its block range", async ({ page, fake }) => {
    await openDoc(page, fake, Object.keys(BREAKS).indexOf("codeSpan") + 1);
    const served = BREAKS.codeSpan.html.replace(/^<div data-l="[^"]*">|<\/div>\n$/g, "");
    expect(await page.locator(".px-annotate__block").evaluate((e) => e.innerHTML)).toBe(served);
    await gutter(page, 1, 2).click();
    await expect(plus(page)).toHaveAccessibleName(`Add note on lines 1–2`);
  });
});

test.describe("lazy gutter: buttons only near the viewport (B14 ruling)", () => {
  // One key press per unit: the count must pass the placed area (3 screens, about 60 blocks) and no more.
  const BLOCKS = 100;
  const LAST = 2 * BLOCKS - 1;
  async function openBig(page: Page, fake: Fake, notes = spec.notes) {
    fake.setItem({
      ...spec,
      notes,
      attachments: spec.attachments.map((a) => (a.id === AT.design ? { ...a, lines: LAST } : a)),
    });
    fake.setRendered(SPEC, AT.design, { html: blocksDoc(BLOCKS), lines: LAST });
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(DESIGN);
    await expect(line(page, 1)).toBeVisible();
    await expect(line(page, LAST)).toHaveCount(0);
  }
  const far = (page: Page) => page.locator(".px-annotate__block").last();

  test("keyboard range extension across unplaced units scrolls them in", async ({ page, fake }) => {
    await openBig(page, fake);
    await line(page, 1).focus();
    await page.keyboard.press("Enter");
    for (let i = 1; i < BLOCKS; i++) await page.keyboard.press("Shift+ArrowDown");
    await expect(plus(page)).toHaveAccessibleName(`Add note on lines 1–${LAST}`);
    await expect(line(page, LAST)).toBeInViewport();
    await expect(line(page, LAST)).toHaveAttribute("aria-pressed", "true");
    await expect(line(page, 1)).toBeFocused();
    expect(await page.locator(".px-annotate__unit").count()).toBeLessThan(BLOCKS);
  });

  test("Tab moves unit to unit into blocks not yet placed, without skipping", async ({
    page,
    fake,
  }) => {
    // The observer reports the first layout, then lags forever: keyboard reach must not need it.
    await page.addInitScript(() => {
      const IO = window.IntersectionObserver;
      window.IntersectionObserver = class extends IO {
        constructor(cb: IntersectionObserverCallback, o?: IntersectionObserverInit) {
          let calls = 0;
          super((es, me) => calls++ === 0 && cb(es, me), o);
        }
      };
    });
    await openBig(page, fake);
    await line(page, 1).focus();
    for (let n = 3; n <= LAST; n += 2) await page.keyboard.press("Tab");
    await expect(line(page, LAST)).toBeFocused();
    for (let n = LAST - 2; n >= 1; n -= 2) await page.keyboard.press("Shift+Tab");
    await expect(line(page, 1)).toBeFocused();
    expect(await page.locator(".px-annotate__unit").count()).toBeLessThan(BLOCKS);
  });

  test("a note on an off-screen line shows its marker when scrolled to", async ({ page, fake }) => {
    await openBig(
      page,
      fake,
      spec.notes.map((n) =>
        n.id === "nt_0000000002" ? { ...n, lines: { start: LAST, end: LAST } } : n,
      ),
    );
    await far(page).scrollIntoViewIfNeeded();
    await expect(line(page, LAST).locator(".px-note__num")).toHaveText("2");
    await expect(line(page, LAST)).toHaveAttribute("aria-describedby", "px-note-nt_0000000002");
    await expect(far(page).locator("[data-note]")).toHaveCount(1);
  });

  test("selection in a far block snaps to its line unit", async ({ page, fake }) => {
    await openBig(page, fake);
    await far(page).scrollIntoViewIfNeeded();
    await far(page).evaluate(async (b) => {
      const t = b.querySelector("[data-row]")?.firstChild as Node;
      getSelection()?.setBaseAndExtent(t, 0, t, 5);
      await new Promise((r) => setTimeout(r, 50));
      b.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
    });
    await expect(plus(page)).toHaveAccessibleName(`Add note on line ${LAST}`);
    await expect(line(page, LAST)).toHaveAttribute("aria-pressed", "true");
  });

  test("units in view have screen-reader names", async ({ page, fake }) => {
    await openBig(page, fake);
    await far(page).scrollIntoViewIfNeeded();
    await expect(line(page, LAST)).toBeInViewport();
    const names = await page.locator(".px-annotate__unit").evaluateAll((bs) =>
      bs
        .filter((b) => {
          const r = b.getBoundingClientRect();
          return r.bottom > 0 && r.top < innerHeight;
        })
        .map((b) => [b.getAttribute("aria-label"), b.textContent]),
    );
    expect(names.length).toBeGreaterThan(3);
    for (const [label, text] of names) expect(label).toBe(`Line ${text}`);
  });
});

test.describe("refusals keep text and drafts", () => {
  test.use({ allowed: [/status of (409|422) /] });

  test("add-note line-range-invalid: rule text under the editor, text kept", async ({
    page,
    fake,
  }) => {
    await open(page, fake);
    // The daemon's design.md shrank after render: lines 3-4 are now out of range.
    fake.setItem({
      ...spec,
      attachments: spec.attachments.map((a) => (a.id === AT.design ? { ...a, lines: 2 } : a)),
    });
    await addNote(page, "Keep me");
    await save(page).click();
    await expect(page.locator(".px-noteed").getByRole("alert")).toHaveText(
      "That line range is not valid.",
    );
    await expect(editor(page)).toHaveValue("Keep me");
    await expect(cards(page)).toHaveCount(2);
  });

  test("edit-note note-sent: rule text, text kept", async ({ page, fake }) => {
    await open(page, fake);
    fake.setItem({ ...spec, notes: spec.notes.map((n) => ({ ...n, state: "sent" as const })) });
    await card(page, 2).getByRole("button", { name: "Edit note" }).click();
    await editor(page).fill("Too late");
    await save(page).click();
    await expect(page.locator(".px-noteed").getByRole("alert")).toHaveText(
      "That note was already sent.",
    );
    await expect(editor(page)).toHaveValue("Too late");
  });

  test("request-changes no-notes: error banner, notes stay drafts", async ({ page, fake }) => {
    await open(page, fake);
    const other: ItemView = { ...spec, notes: [spec.notes[0]] };
    fake.setItem(other);
    await requestBtn(page).click();
    await expect(page.getByRole("alert")).toContainText("There are no notes to send.");
    await expect(card(page, 2).getByRole("button", { name: "Edit note" })).toBeVisible();
    await expect(page.locator(".px-sentnotes").locator(card(page, 2))).toHaveCount(0);
    await expect(page.locator(".px-reqsent")).toHaveCount(0);
  });
});

test.describe("entry points", () => {
  test("Attachments card markdown row opens the view", async ({ page, fake }) => {
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(`/items/${ONE_OFF}`);
    await page.getByRole("link", { name: "plan.md" }).click();
    await expect(page).toHaveURL(PLAN);
    await expect(page.locator(".px-annotate__name")).toHaveText("plan.md");
    await expect(rows(page)).toHaveCount(4);
  });

  test("Docs body click opens the view", async ({ page, fake }, info) => {
    test.skip(info.project.name === "mobile", "body click is a desktop pointer shortcut");
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(`/items/${SPEC}/docs?doc=design`);
    await page.locator(".px-docs__body p").first().click();
    await expect(page).toHaveURL(DESIGN);
    await expect(rows(page)).toHaveCount(4);
  });
});

test("leave guard: unsaved note text asks Discard changes?", async ({ page, fake }) => {
  await open(page, fake);
  await addNote(page, "Unsaved");
  const link = page.getByRole("navigation", { name: "Spec docs" }).getByRole("link", {
    name: /Requirements/,
  });
  await link.click();
  const dialog = page.getByRole("dialog", { name: "Discard changes?" });
  await dialog.getByRole("button", { name: "Keep editing" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page).toHaveURL(DESIGN);
  await expect(editor(page)).toHaveValue("Unsaved");
  await link.click();
  await dialog.getByRole("button", { name: "Discard" }).click();
  await expect(page).toHaveURL(`/items/${SPEC}/docs?doc=requirements`);
  expect(kinds(fake)).toEqual([]);
});

test.describe("attachment change", () => {
  const TASKS = `/items/${SPEC}/attachments/${AT.tasks}`;
  /** In-app move, as a record line link or browser back would make it. */
  const go = (page: Page, to: string) =>
    page.evaluate((to) => {
      history.pushState({ px: true }, "", to);
      dispatchEvent(new PopStateEvent("popstate"));
    }, to);

  test("B shows only its own notes; selection and drafts do not carry over", async ({
    page,
    fake,
  }) => {
    await open(page, fake);
    await expect(cards(page)).toHaveCount(2);
    await line(page, 3).click();
    await expect(plus(page)).toBeVisible();
    await go(page, TASKS);
    await expect(page.getByRole("heading", { name: "Notes" })).toBeVisible();
    await expect(cards(page)).toHaveCount(0);
    await expect(reqbar(page)).toHaveCount(0);
    await expect(plus(page)).toHaveCount(0);
    await page.goBack();
    await expect(page).toHaveURL(DESIGN);
    await expect(cards(page)).toHaveCount(2);
  });

  test.describe(() => {
    test.use({ allowed: [/Failed to load resource/] });
    test("B's notes read failing never shows A's cards", async ({ page, fake }) => {
      await open(page, fake);
      await expect(cards(page)).toHaveCount(2);
      await page.route(`**/attachments/${AT.tasks}/notes`, (r) => r.abort());
      await go(page, TASKS);
      await expect(page.getByRole("alert").filter({ hasText: "Retry" })).toBeVisible();
      await expect(cards(page)).toHaveCount(0);
      await expect(reqbar(page)).toHaveCount(0);
    });
  });
});
