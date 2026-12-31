import type { Locator, Page } from "@playwright/test";
import type { ItemView } from "../src/api";
import {
  chats,
  event,
  flag,
  itemFor,
  post,
  refusedPlanned,
  SYS_NOW,
  spec,
  thread,
  WAIT_SETS,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { choose, more } from "./menu";
import { expect, test } from "./test";

const ID = spec.id;
const last = "th_00000000ff";
const paras = (n: number, word: string) =>
  Array.from({ length: n }, (_, i) => `<p>${word} ${i + 1}</p>`).join("");
const long = {
  ...spec,
  title: "Long item",
  description: "long",
  descriptionHtml: paras(80, "Line"),
  threads: Array.from({ length: 25 }, (_, i) =>
    thread({
      id: i === 24 ? last : `th_00000001${String(i).padStart(2, "0")}`,
      posts: [post({ body: `Thread ${i + 1}`, bodyHtml: `<p>Thread ${i + 1}</p>` })],
    }),
  ),
};

const AGENT = { agent: { handle: "term_1", agent: "claude", model: "opus", foreman: false } };
const full = {
  ...long,
  title:
    "Export the monthly report as a spreadsheet, keep the chosen filters and columns, and tell people when their file is ready",
  status: "in-progress",
  threads: long.threads.map((t, i) =>
    i
      ? t
      : {
          ...t,
          title: "Which columns?",
          posts: [post({ author: AGENT, needsReply: true, at: 1 })],
        },
  ),
  docs: long.docs?.map((d, i) =>
    i === 1 ? { ...d, gate: "pending-review", submittedAt: 2 } : d,
  ) as typeof long.docs,
  autoApprove: [],
  flags: [
    { kind: "attention", reason: "dispatch-failed", raisedAt: 1 },
    { kind: "waiting-human", reason: { "thread-turn": "th_0000000100" }, raisedAt: 1 },
    { kind: "waiting-foreman", reason: "asked", raisedAt: 1 },
    {
      kind: "blocked",
      reason: { dependency: { target: "it_4c1a90be27", until: "merge", abandoned: false } },
      raisedAt: 1,
    },
    { kind: "paused", reason: "paused", raisedAt: 1 },
  ],
  standing: {
    red: { kind: "attention", reason: { "agent-stopped": { woken: 1 } }, raisedAt: 1 },
    wait: { what: "load test on the test server", at: 1, until: 2 },
  },
} as ItemView;

const top = (page: Page) => page.locator(".px-item__top");
const tabs = (page: Page) => page.getByRole("navigation", { name: "Item" });
const y = (l: Locator) => l.evaluate((el) => Math.round(el.getBoundingClientRect().top));
const end = (l: Locator) => l.evaluate((el) => Math.round(el.getBoundingClientRect().bottom));
const line = (page: Page, n: number) => page.getByText(`Line ${n}`, { exact: true });

const noAnchoring = (page: Page) =>
  page.addInitScript(() => {
    const real = CSS.supports.bind(CSS);
    CSS.supports = ((p: string, v?: string) =>
      p === "overflow-anchor"
        ? false
        : v === undefined
          ? real(p)
          : real(p, v)) as typeof CSS.supports;
    addEventListener("DOMContentLoaded", () => {
      const s = new CSSStyleSheet();
      s.replaceSync("* { overflow-anchor: none !important }");
      document.adoptedStyleSheets = [s];
    });
  });
/** A dialog that closes stays visible while it fades out, so wait for that before you look for it. */
const itemStays = async (page: Page, url: string) => {
  await page.evaluate(() =>
    Promise.all(document.getAnimations().map((a) => a.finished.catch(() => 0))),
  );
  await expect(page.locator(".px-ihead")).toBeVisible();
  expect(page.url()).toBe(url);
};
/** Whether the last scrim is the uppermost thing at the edges of the window and in the app bar. */
const scrimOnTop = (page: Page) =>
  page.evaluate(() => {
    const scrim = [...document.querySelectorAll(".px-scrim")].at(-1);
    // A hit test skips what is inert, so it would not see the app bar over the scrim.
    const inert = [...document.querySelectorAll<HTMLElement>("[inert]")];
    for (const el of inert) el.inert = false;
    const hit = [
      [innerWidth / 2, 26],
      [4, 4],
      [innerWidth - 4, 26],
      [4, innerHeight / 2],
    ].every(([x, y]) => scrim?.contains(document.elementFromPoint(x, y)));
    for (const el of inert) el.inert = true;
    return hit;
  });

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true };
for (const [name, place, phone] of [
  ["page", "page", false],
  ["dialog", "dialog", false],
  ["page on a phone", "page", true],
  ["dialog on a phone", "dialog", true],
] as const) {
  const path = (tab = "", query = "") =>
    place === "page"
      ? `/items/${ID}${tab && `/${tab}`}${query && `?${query}`}`
      : `/board?item=${ID}${tab && `&tab=${tab}`}${query && `&${query}`}`;
  const at = (page: Page) =>
    page.evaluate(() =>
      Math.round(
        (document.querySelector(".px-dialog__body, .px-sheet__body") ?? document.documentElement)
          .scrollTop,
      ),
    );
  const scroll = async (page: Page, n: number) => {
    await page.evaluate(
      (v) =>
        (
          document.querySelector(".px-dialog__body, .px-sheet__body") ?? document.documentElement
        ).scrollTo({
          top: v,
          behavior: "instant",
        }),
      n,
    );
    await expect.poll(() => at(page)).toBe(n);
  };
  const open = async (page: Page, fake: Fake, to = path()) => {
    fake.setItem(long);
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(to);
    await expect(tabs(page)).toBeVisible();
    await expect
      .poll(() =>
        page.evaluate(
          () => document.querySelector(".px-dialog, .px-sheet")?.getAnimations().length ?? 0,
        ),
      )
      .toBe(0);
  };

  test.describe(name, () => {
    if (phone) test.use(PHONE);
    for (const scheme of ["light", "dark"] as const)
      test(`the top stays where it is and covers the content, ${scheme}`, async ({
        fake,
        page,
      }) => {
        await page.emulateMedia({ colorScheme: scheme });
        await open(page, fake);
        const h1 = page.locator('.px-item h1[tabindex="-1"]');
        const rest = [await y(h1), await end(tabs(page))];
        await scroll(page, 900);
        expect([await y(h1), await end(tabs(page))]).toEqual(rest);
        // Every point of the box, its side edges too, belongs to the top; its colour is solid.
        const seen = await top(page).evaluate((el) => {
          const r = el.getBoundingClientRect();
          const hit = [0.05, 0.5, 0.95].flatMap((fx) =>
            [2, r.height / 2, r.height - 2].map((dy) =>
              el.contains(document.elementFromPoint(r.left + r.width * fx, r.top + dy)),
            ),
          );
          const s = getComputedStyle(el);
          return { hit: hit.every(Boolean), bg: s.backgroundColor, sides: s.boxShadow };
        });
        expect(seen.hit).toBe(true);
        expect(seen.bg).toMatch(/^rgb\(/);
        expect(seen.sides).toContain(seen.bg);
        expect(
          await page.evaluate(() => document.documentElement.scrollWidth - innerWidth),
        ).toBeLessThanOrEqual(0);
      });

    for (const [width, height, most] of (phone
      ? place === "page"
        ? [[390, 844, 396]]
        : []
      : place === "page"
        ? [
            [1280, 600, 274],
            [640, 400, 174],
          ]
        : [
            [1280, 600, 270],
            [640, 400, 180],
          ]) as [number, number, number][])
      test(`the content keeps half the height at ${width} x ${height}`, async ({ fake, page }) => {
        await page.setViewportSize({ width, height });
        await open(page, fake);
        fake.setItem(full);
        fake.emit(event(ID));
        await expect(top(page).getByText("Run failed")).toBeAttached();
        const from = page.locator(place === "page" ? ".px-header" : ".px-dialog");
        const room = async () =>
          (await end(tabs(page))) - (place === "page" ? await end(from) : await y(from));
        expect(await room()).toBeLessThanOrEqual(most);
        await scroll(page, 900);
        expect(await room()).toBeLessThanOrEqual(most);
        expect(
          await page.evaluate(() => document.documentElement.scrollWidth - innerWidth),
        ).toBeLessThanOrEqual(0);
        const last = top(page).locator(".px-ihead__meta .px-info").last();
        await last.focus();
        await expect
          .poll(() =>
            last.evaluate((el) => {
              const r = el.getBoundingClientRect();
              return el.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
            }),
          )
          .toBe(true);
      });

    test("one main button, the number opens the list, oldest first; both popups lie over the app bar", async ({
      fake,
      page,
    }) => {
      await open(page, fake);
      fake.setItem(full);
      fake.emit(event(ID));
      const actions = page.locator(".px-ihead__actions");
      const number = actions.getByRole("button", { name: "2 things wait for you" });
      await expect(number).toBeVisible();
      await expect(actions.locator(".px-btn--primary").first()).toHaveText("Open thread");
      await number.click();
      const list = page.getByRole("dialog", { name: "2 things wait for you" });
      await expect(list.locator("strong")).toHaveText(["Open thread", "Review design"]);
      await expect(list).toContainText("Which columns?");
      await page.keyboard.press("Escape");
      await expect(list).toHaveCount(0);
      await expect(number).toBeFocused();
      await more(page).click();
      const menu = page.getByRole("menu", { name: "More", exact: true });
      await expect(menu.getByRole("menuitem").first()).toHaveText("Request restart");
      const seen = await menu.evaluate((el) => {
        const r = el.getBoundingClientRect();
        return {
          whole: r.top >= 0 && r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight,
          hit: el.contains(document.elementFromPoint(r.left + r.width / 2, r.bottom - 10)),
          layer: Number(getComputedStyle(el.parentElement as Element).zIndex),
        };
      });
      expect(seen).toMatchObject({ whole: true, hit: true });
      expect(seen.layer).toBeGreaterThan(20);
      const url = page.url();
      await page.keyboard.press("Escape");
      await expect(menu).toHaveCount(0);
      await itemStays(page, url);
      await expect(more(page)).toBeFocused();
      await number.click();
      await list.getByRole("button", { name: /^Review design/ }).click();
      await expect(page).toHaveURL(/doc=design/);
    });

    test("a cut title opens by press and by Enter", async ({ fake, page }) => {
      if (!phone) await page.setViewportSize({ width: 700, height: 600 });
      await open(page, fake);
      const h1 = page.locator('.px-item h1[tabindex="-1"]');
      await expect(h1.getByRole("button")).toHaveCount(0);
      fake.setItem({ ...full, title: `${full.title} and ${full.title}` });
      fake.emit(event(ID));
      const title = h1.getByRole("button");
      await expect(title).toHaveAttribute("aria-expanded", "false");
      const cut = (await h1.boundingBox())?.height ?? 0;
      await title.click();
      await expect(title).toHaveAttribute("aria-expanded", "true");
      expect((await h1.boundingBox())?.height).toBeGreaterThan(cut);
      await page.keyboard.press("Enter");
      await expect(title).toHaveAttribute("aria-expanded", "false");
      expect((await h1.boundingBox())?.height).toBe(cut);
    });

    test("Enter opens a cut title while other text is selected, a click after selecting the title does not", async ({
      fake,
      page,
    }) => {
      if (!phone) await page.setViewportSize({ width: 700, height: 600 });
      await open(page, fake);
      fake.setItem({ ...full, title: `${full.title} and ${full.title}` });
      fake.emit(event(ID));
      const title = page.locator('.px-item h1[tabindex="-1"]').getByRole("button");
      await expect(title).toHaveAttribute("aria-expanded", "false");
      const select = (l: Locator) =>
        l.evaluate((el) => {
          getSelection()?.selectAllChildren(el);
          return getSelection()?.toString();
        });
      expect(await select(line(page, 2))).toBe("Line 2");
      await title.focus();
      await page.keyboard.press("Enter");
      await expect(title).toHaveAttribute("aria-expanded", "true");
      await page.keyboard.press("Space");
      await expect(title).toHaveAttribute("aria-expanded", "false");
      expect(await select(title)).toContain(full.title);
      // The click that ends a selection by mouse; a real press would clear this one first.
      await title.dispatchEvent("click");
      await expect(title).toHaveAttribute("aria-expanded", "false");
    });

    test("the list of waiting things names the expert, as the chip does", async ({
      fake,
      page,
    }) => {
      const wait = { ...chats.a, item: ID, expertName: "Dana" };
      fake.setConsults(ID, [wait]);
      await open(page, fake);
      const raised = { raisedAt: 1, kind: "waiting-human" } as const;
      fake.setItem({
        ...full,
        flags: [{ ...raised, reason: { "expert-waiting": wait.id } }],
        waits: [],
        standing: undefined,
      } as ItemView);
      fake.emit(event(ID));
      await expect(
        page.getByRole("button", { name: "Reason: Dana waits for your answer." }),
      ).toBeAttached();
      await page.getByRole("button", { name: "3 things wait for you" }).click();
      const list = page.getByRole("dialog", { name: "3 things wait for you" });
      await expect(list.getByText("Dana waits for your answer")).toBeVisible();
    });

    test("Shift+Tab to a text taller than the content shows its start, a link in it stays in view", async ({
      fake,
      page,
    }) => {
      if (!phone) await page.setViewportSize({ width: 700, height: 600 });
      await open(page, fake);
      const text = page.locator(".px-dnotes__text");
      const start = async () => (await y(text)) - (await end(top(page)));
      const blocks = [
        '<p><a href="#a">Start link</a></p>',
        ...Array.from({ length: 60 }, (_, i) => `<p>Line ${i + 1}</p>`),
        '<p><a href="#b">End link</a></p>',
        paras(20, "Rest"),
      ];
      fake.setItem({ ...long, descriptionHtml: blocks.join("") });
      // The notes part draws the text anew once the text has the focus.
      fake.setRendered(ID, "description", {
        html: blocks.map((b, i) => `<div data-l="${i + 1}-${i + 1}">${b}</div>`).join(""),
        lines: blocks.length,
      });
      fake.emit(event(ID));
      const link = text.getByRole("link", { name: "End link" });
      await expect(link).toBeAttached();
      // Focus that the page sets moves nothing.
      await scroll(page, 900);
      await text.evaluate((el) => (el as HTMLElement).focus({ preventScroll: true }));
      await expect(text.locator("[data-l]").first()).toBeAttached();
      expect(await at(page)).toBe(900);
      // From a link in the text, over the first link, to the text itself.
      await link.focus();
      await page.keyboard.press("Shift+Tab");
      await expect(text.getByRole("link", { name: "Start link" })).toBeFocused();
      await scroll(page, 900);
      await page.keyboard.press("Shift+Tab");
      await expect(text).toBeFocused();
      await expect.poll(start).toBe(0);
      // Forward to a link far down: the link is in view, the text does not jump back to its start.
      await page.keyboard.press("Tab");
      await page.keyboard.press("Tab");
      await expect(link).toBeFocused();
      await expect
        .poll(() =>
          link.evaluate((el) =>
            el.contains(
              document.elementFromPoint(
                el.getBoundingClientRect().left + 5,
                el.getBoundingClientRect().top + 5,
              ),
            ),
          ),
        )
        .toBe(true);
      expect(await start()).toBeLessThan(-100);
      // Forward from the top: the start stays in view.
      await scroll(page, 5);
      await page.locator('.px-item h1[tabindex="-1"]').focus();
      while (!(await text.evaluate((el) => el === document.activeElement)))
        await page.keyboard.press("Tab");
      await expect.poll(start).toBeGreaterThanOrEqual(0);
      expect(await start()).toBeLessThan(100);
    });

    test("Page Down scrolls without a click", async ({ fake, page }) => {
      await open(page, fake);
      await page.keyboard.press("PageDown");
      await expect.poll(() => at(page)).toBeGreaterThan(100);
    });

    test("focus in the top scrolls nothing", async ({ fake, page }) => {
      await open(page, fake);
      await scroll(page, 900);
      await tabs(page).getByRole("link", { name: "History" }).focus();
      await page.locator('.px-item h1[tabindex="-1"]').focus();
      expect(await at(page)).toBe(900);
    });

    test("a tab starts at its beginning", async ({ fake, page }) => {
      await open(page, fake);
      await scroll(page, 900);
      await tabs(page).getByRole("link", { name: "Threads" }).click();
      await expect(page.locator(".px-threads__list")).toBeVisible();
      await expect.poll(() => at(page)).toBe(0);
    });

    test("a doc part starts under the tabs", async ({ fake, page }) => {
      await page.route("**/api/**", async (r) => {
        if (!/attachments\/[^/]+/.test(r.request().url())) return r.fallback();
        const res = await r.fetch();
        const json = await res.json().catch(() => null);
        if (typeof json?.html !== "string") return r.fulfill({ response: res });
        json.html = `<div data-l="1-1"><p><a href="#part">Go to part</a></p></div><div data-l="3-90">${paras(40, "Before")}<h2 id="part">The part</h2>${paras(60, "After")}</div>`;
        await r.fulfill({ response: res, json });
      });
      await open(page, fake, path("docs", "doc=design"));
      await page.getByRole("link", { name: "Go to part" }).click();
      const part = page.getByRole("heading", { name: "The part" });
      await expect.poll(async () => (await y(part)) - (await end(top(page)))).toBeLessThan(40);
      expect(await y(part)).toBeGreaterThanOrEqual(await end(top(page)));
    });

    test("an open thread shows its start, by link and from the list", async ({ fake, page }) => {
      if (!phone) await page.setViewportSize({ width: 700, height: 800 });
      const height = phone ? 844 : 800;
      await open(page, fake, path("threads", `thread=${last}`));
      const shown = async () => {
        const t = await y(page.locator(phone ? ".px-threads" : ".px-threads__open"));
        const from = await end(top(page));
        return t >= from && t <= from + (height - from) / 2;
      };
      await expect.poll(shown).toBe(true);
      if (phone) await page.getByRole("link", { name: "Threads", exact: true }).last().click();
      await scroll(page, phone ? 300 : 0);
      await page
        .locator(".px-threads__list")
        .getByRole("link", { name: /Thread 3\b/ })
        .click();
      await expect(page.getByRole("region", { name: "Thread 3", exact: true })).toBeVisible();
      await expect.poll(shown).toBe(true);
    });

    test("Shift+Tab from the end never lands behind the top", async ({ fake, page }) => {
      await open(page, fake, path("threads"));
      const links = page.locator(".px-threads__list a");
      await links.last().focus();
      for (let i = 0; i < 24; i++) {
        await page.keyboard.press("Shift+Tab");
        const hidden = await page.evaluate(() => {
          const el = document.activeElement as HTMLElement;
          const box = document.querySelector(".px-item__top") as HTMLElement;
          return (
            !box.contains(el) && el.getBoundingClientRect().top < box.getBoundingClientRect().bottom
          );
        });
        expect(hidden, `focus ${i + 1}`).toBe(false);
      }
    });

    for (const anchoring of [true, false])
      test(`a growing top keeps the line in place, ${anchoring ? "with" : "without"} scroll anchoring`, async ({
        fake,
        page,
      }) => {
        if (!anchoring) await noAnchoring(page);
        await open(page, fake);
        await scroll(page, 900);
        const was = await y(line(page, 45));
        const height = await top(page).evaluate((el) => el.clientHeight);
        const wide = "A title that needs more than one line ".repeat(12);
        fake.setItem({ ...long, title: wide });
        fake.emit(event(ID));
        await expect
          .poll(() => top(page).evaluate((el) => el.clientHeight))
          .toBeGreaterThan(height + 15);
        await expect.poll(() => y(line(page, 45))).toBe(was);
      });

    for (const anchoring of [true, false])
      test(`a wait that comes and goes keeps the line in place, ${anchoring ? "with" : "without"} scroll anchoring`, async ({
        fake,
        page,
      }) => {
        if (!anchoring) await noAnchoring(page);
        await open(page, fake);
        await expect(page.locator(".px-item__notice")).toHaveCount(0);
        await scroll(page, 900);
        const was = await y(line(page, 45));
        fake.setItem({ ...long, ...WAIT_SETS.one });
        fake.emit(event(ID));
        await expect(page.locator(".px-item__notice .px-wait")).toHaveCount(1);
        await expect.poll(() => y(line(page, 45))).toBe(was);
        fake.setItem(long);
        fake.emit(event(ID));
        await expect(page.locator(".px-item__notice")).toHaveCount(0);
        await expect.poll(() => y(line(page, 45))).toBe(was);
      });

    test("a dialog from the top covers the app bar and gives focus back", async ({
      fake,
      page,
    }) => {
      await open(page, fake);
      fake.setItem({
        ...long,
        status: "code-review",
        flags: [flag.roundCap()],
        review: { ...long.review, rejections: 3, heldSince: flag.roundCap().raisedAt },
      });
      fake.emit(event(ID));
      await expect(top(page).getByText("Review limit reached")).toBeVisible();
      await scroll(page, 900);
      await choose(page, "Override");
      const reason = page.getByRole("dialog").last().getByRole("textbox").first();
      await reason.fill("Because");
      expect(await scrimOnTop(page)).toBe(true);
      // Typing in the dialog is not typing in the content: the top stays.
      await expect(page.locator(".px-item[data-typing]")).toHaveCount(0);
      const url = page.url();
      await page.keyboard.press("Escape");
      await expect(reason).toHaveCount(0);
      await itemStays(page, url);
      await expect(more(page)).toBeFocused();
      expect(await at(page)).toBe(900);
    });

    test("Move to… lies over the app bar and gives focus back", async ({ fake, page }) => {
      // Too low for the menu below its button, so on desktop it reaches up to the app bar.
      if (!phone) await page.setViewportSize({ width: 1280, height: 240 });
      await open(page, fake);
      const { status, moves } = itemFor("in-progress");
      fake.setItem({ ...long, status, moves });
      fake.emit(event(ID));
      await expect(top(page).getByText("In Progress", { exact: true })).toBeVisible();
      await choose(page, "Move to…");
      const menu = page.getByRole("menu", { name: "Move to" });
      await expect(menu.getByRole("menuitemradio").first()).toBeVisible();
      if (phone) expect(await scrimOnTop(page)).toBe(true);
      else {
        const seen = await page.locator(".px-mv-menu").evaluate((el) => {
          const r = el.getBoundingClientRect();
          return {
            top: r.top,
            hit: el.contains(document.elementFromPoint(r.left + r.width / 2, r.top + 10)),
          };
        });
        expect(seen.top).toBeLessThan(40);
        expect(seen.hit).toBe(true);
      }
      const url = page.url();
      await page.keyboard.press("Escape");
      await expect(menu).toHaveCount(0);
      await itemStays(page, url);
      await expect(more(page)).toBeFocused();
    });

    if (place === "page")
      for (const anchoring of [true, false])
        test(`the top follows the offline banner, ${anchoring ? "with" : "without"} scroll anchoring`, async ({
          fake,
          page,
        }) => {
          if (!anchoring) await noAnchoring(page);
          await page.clock.install();
          await open(page, fake);
          const header = page.locator(".px-header");
          const banner = header.locator(".px-banner");
          const gap = async () => (await y(top(page))) - (await end(header));
          expect(await gap()).toBe(0);
          const bar = await end(header);
          await scroll(page, 900);
          const was = await y(line(page, 45));
          fake.down(true);
          await expect(page.getByText(/Reconnecting to pernixd…$/)).toBeVisible();
          await page.clock.fastForward(10_000);
          await expect(banner).toHaveCount(1);
          expect(await end(header)).toBeGreaterThan(bar + 20);
          await expect.poll(gap).toBe(0);
          await expect.poll(() => y(line(page, 45))).toBe(was);
          const now = await at(page);
          await page.locator('.px-item h1[tabindex="-1"]').focus();
          await tabs(page).getByRole("link", { name: "History" }).focus();
          expect(await at(page)).toBe(now);
          await scroll(page, 0);
          await expect.poll(gap).toBe(0);
          await scroll(page, 900);
          fake.down(false);
          await page.clock.fastForward(5_000);
          await expect(banner).toHaveCount(0);
          await expect.poll(gap).toBe(0);
          expect(await end(header)).toBe(bar);
        });
  });
}

const OTHER = "it_4c1a90be27";
const blocked = itemFor("specifying", {
  id: ID,
  flags: [
    {
      kind: "blocked",
      reason: { dependency: { target: OTHER, until: "implement", abandoned: false } },
      raisedAt: 0,
    },
  ],
});
const reason = (page: Page) => page.getByRole("button", { name: `Reason: ${OTHER}: In Progress` });
const linkBox = (page: Page) => page.locator(".px-linktip__box");
const otherLink = (page: Page) => linkBox(page).getByRole("link", { name: OTHER });
for (const place of ["page", "dialog"] as const) {
  test.describe(`"Blocked by" on the ${place}`, () => {
    test.beforeEach(async ({ fake, page }) => {
      fake.setItem(blocked);
      fake.setItem(itemFor("in-progress", { id: OTHER, title: "Shared column picker" }));
      await page.request.post("/api/session", { data: { token: fake.issueToken() } });
      await page.goto(place === "page" ? `/items/${ID}` : `/board?item=${ID}`);
      await expect(reason(page)).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
    });
    const opened = (page: Page) => expect(page).toHaveURL(new RegExp(`/items/${OTHER}$`));

    test("the mouse goes from the i to the id, and the tooltip closes when it leaves", async ({
      page,
      isMobile,
    }) => {
      test.skip(isMobile, "mouse");
      await reason(page).hover();
      await expect(linkBox(page)).toHaveText(`${OTHER}: In Progress waits until it is Done.`);
      expect(await y(linkBox(page))).toBeGreaterThan(await end(reason(page)));
      const b = await otherLink(page).boundingBox();
      if (!b) throw new Error("no link");
      await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2, { steps: 20 });
      await expect(linkBox(page)).toBeVisible();
      await page.mouse.move(5, 5, { steps: 5 });
      await expect(linkBox(page)).toHaveCount(0);
      await reason(page).hover();
      await otherLink(page).click();
      await opened(page);
    });

    test("Tab opens it and reaches the id, Escape closes only the tooltip, Enter opens the item", async ({
      page,
      isMobile,
    }) => {
      test.skip(isMobile, "keyboard");
      await page.locator(".px-ihead h1").focus();
      await page.keyboard.press("Shift+Tab");
      await expect(reason(page)).toBeFocused();
      await expect(linkBox(page)).toBeVisible();
      await page.keyboard.press("Tab");
      await expect(otherLink(page)).toBeFocused();
      const url = page.url();
      await page.keyboard.press("Escape");
      await expect(linkBox(page)).toHaveCount(0);
      await itemStays(page, url);
      await expect(reason(page)).toBeFocused();
      await page.keyboard.press("Enter");
      await page.keyboard.press("Tab");
      await page.keyboard.press("Enter");
      await opened(page);
    });

    test.describe("on touch", () => {
      test.use(PHONE);
      test("a tap opens it whole on screen, a tap outside closes it, a tap on the id opens the item", async ({
        page,
      }) => {
        await reason(page).tap();
        await expect(linkBox(page)).toBeVisible();
        const b = await linkBox(page).boundingBox();
        if (!b) throw new Error("no tooltip");
        expect(b.x).toBeGreaterThanOrEqual(8);
        expect(b.x + b.width).toBeLessThanOrEqual(390 - 8);
        await page.locator(".px-ihead .px-status").tap();
        await expect(linkBox(page)).toHaveCount(0);
        await reason(page).tap();
        await otherLink(page).tap();
        await opened(page);
      });
    });
  });
}

const moreChips = (page: Page) => page.getByRole("button", { name: /^\d+ More chips?$/ });
const popup = (page: Page) => page.getByRole("dialog", { name: "More chips" });
const CHIPS = ".px-status, .px-flag";
const rowChips = (page: Page) => page.locator(".px-ihead__meta").locator(CHIPS);
const popChips = (page: Page) => popup(page).locator(CHIPS);
const names = (l: Locator) =>
  l.evaluateAll((els) =>
    els.map((el) => [...el.childNodes].find((n) => n.nodeType === Node.TEXT_NODE)?.textContent),
  );
const FULL = [
  "In Progress",
  "Run failed",
  "Agent stopped",
  "Waiting on you",
  "Waiting on foreman",
  "Blocked by",
  "Paused",
  "Waits until",
];
const HOUR = 3_600_000;
const MIN = 60_000;
const NOW = SYS_NOW;
const FOREMAN = { kind: "waiting-foreman", reason: "asked", raisedAt: NOW - 5 * MIN } as const;
const FAILED = { kind: "attention", reason: "dispatch-failed", raisedAt: NOW - 12 * MIN } as const;
const PAUSED = { kind: "paused", reason: "paused", raisedAt: NOW - HOUR } as const;
const BLOCKED = {
  kind: "blocked",
  reason: { dependency: { target: "it_4c1a90be27", until: "merge", abandoned: false } },
  raisedAt: NOW - 2 * HOUR,
} as const;
const chipped = (flags: ItemView["flags"], status: "in-progress" | "code-review" = "in-progress") =>
  itemFor(status, { id: ID, title: "Chips", flags });
const most = { ...full, flags: full.flags.map((f) => ({ ...f, raisedAt: NOW - 12 * MIN })) };

for (const place of ["page", "dialog"] as const)
  for (const width of [390, 320])
    test.describe(`chips on a phone, ${place}, ${width} px`, () => {
      test.use({ viewport: { width, height: 844 }, hasTouch: true });
      const show = async (page: Page, fake: Fake, v: ItemView) => {
        await page.clock.setFixedTime(NOW);
        fake.setItem(v);
        await page.request.post("/api/session", { data: { token: fake.issueToken() } });
        await page.goto(place === "page" ? `/items/${ID}` : `/board?item=${ID}`);
        await expect(tabs(page)).toBeVisible();
        await page.evaluate(async () => {
          await document.fonts.ready;
          await Promise.all(document.getAnimations().map((a) => a.finished.catch(() => 0)));
        });
      };
      const push = (fake: Fake, v: ItemView) => {
        fake.setItem(v);
        fake.emit(event(ID));
      };
      const rowWhole = (page: Page) =>
        page.evaluate(() => {
          const row = document.querySelector(".px-ihead__meta") as HTMLElement;
          const box = row.getBoundingClientRect();
          const parts = [...row.querySelectorAll(".px-status, .px-flag, .px-chips__more")].map(
            (el) => el.getBoundingClientRect(),
          );
          const mid = parts.map((r) => Math.round(r.top + r.height / 2));
          return (
            parts.every((r) => r.left >= box.left - 0.5 && r.right <= box.right + 0.5) &&
            Math.max(...mid) - Math.min(...mid) <= 1
          );
        });
      const whole = async (page: Page) =>
        (await rowWhole(page)) &&
        (await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      const onScreen = (l: Locator) =>
        l.evaluate((el) => {
          const r = el.getBoundingClientRect();
          const mid = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
          return (
            r.left >= 0 &&
            r.right <= innerWidth &&
            r.bottom <= innerHeight &&
            (getComputedStyle(el).pointerEvents === "none" || el.contains(mid))
          );
        });
      const tip = (page: Page) => page.getByRole("tooltip");
      /** With the popup open: what stands where, and the room the status needs beside the first chip and "x More". */
      const split = (page: Page) =>
        page.evaluate((sel) => {
          const row = document.querySelector(".px-ihead__meta") as HTMLElement;
          const list = document.querySelector(".px-chips__list") as HTMLElement;
          const width = (el: Element | null | undefined) => el?.getBoundingClientRect().width ?? 0;
          const chips = (box: Element) =>
            [...box.querySelectorAll(sel)].map(
              (el) => [...el.childNodes].find((n) => n.nodeType === Node.TEXT_NODE)?.textContent,
            );
          const status = document.querySelector(".px-chips .px-status, .px-chips__list .px-status");
          const more = Math.max(66, width(row.querySelector(".px-chips__more")));
          return {
            row: chips(row),
            rest: chips(list),
            more: row.querySelector(".px-chips__more")?.textContent,
            room: row.clientWidth,
            need:
              width(status?.closest("[data-chip]")) +
              width(row.querySelector(".px-flag")?.closest("[data-chip]")) +
              more +
              12,
          };
        }, CHIPS);
      /** `order`: the status, then the chips from the most urgent on. Returns whether the status is in the row. */
      const follows = async (page: Page, order: string[]) => {
        const { row, rest, more, room, need } = await split(page);
        const [status = "", ...chips] = order;
        const lead = row[0] === status;
        const n = row.length - (lead ? 1 : 0);
        expect(n).toBeGreaterThan(0);
        expect(row).toEqual([...(lead ? [status] : []), ...chips.slice(0, n)]);
        expect(rest).toEqual([...(lead ? [] : [status]), ...chips.slice(n)]);
        expect(more).toBe(`${rest.length} More`);
        expect(lead).toBe(need <= room);
        // Only the row: bothWays can go below the narrowest phone.
        expect(await rowWhole(page)).toBe(true);
        return lead;
      };
      /** Just wide enough for the status, then just too narrow: both states on every font. */
      const bothWays = async (page: Page, order: string[]) => {
        const { room, need } = await split(page);
        for (const [spare, lead] of [
          [1, true],
          [-1, false],
        ] as const) {
          await page.setViewportSize({
            width: width - room + Math.ceil(need) + spare,
            height: 844,
          });
          await expect
            .poll(async () => [(await split(page)).row[0] === order[0], await rowWhole(page)])
            .toEqual([lead, true]);
          expect(await follows(page, order)).toBe(lead);
        }
        await page.setViewportSize({ width, height: 844 });
      };

      test("the number in x More is the number of chips in the popup, and no chip is cut", async ({
        fake,
        page,
      }) => {
        await show(page, fake, most);
        await expect(moreChips(page)).toBeVisible();
        expect(await whole(page)).toBe(true);
        await moreChips(page).tap();
        await expect(moreChips(page)).toHaveAttribute("aria-expanded", "true");
        await follows(page, FULL);
        await bothWays(page, FULL);
        expect(await onScreen(popup(page))).toBe(true);
        await moreChips(page).tap();
        await expect(popup(page)).toHaveCount(0);
        await expect(moreChips(page)).toBeFocused();
        await moreChips(page).tap();
        const url = page.url();
        await page.getByRole("heading", { name: most.title }).tap({ position: { x: 5, y: 5 } });
        await expect(popup(page)).toHaveCount(0);
        await itemStays(page, url);
      });

      test("the first chip stays whole: the type icon goes first, then the status", async ({
        fake,
        page,
      }) => {
        const icon = page.locator(".px-ihead__meta").getByRole("img", { name: "Spec" });
        await show(page, fake, { ...chipped([PAUSED]), type: "spec" });
        await expect(rowChips(page)).toHaveCount(2);
        await expect(moreChips(page)).toHaveCount(0);
        await expect(icon).toBeVisible();
        expect(await whole(page)).toBe(true);

        push(fake, { ...chipped([FAILED, PAUSED]), type: "spec" });
        await expect(rowChips(page).filter({ hasText: "Run failed" })).toBeVisible();
        expect(await whole(page)).toBe(true);

        const auth = { ...FAILED, reason: "ci-auth" } as const;
        push(fake, { ...chipped([auth, FOREMAN, BLOCKED, PAUSED], "code-review"), type: "spec" });
        await expect(rowChips(page).filter({ hasText: "GitHub sign-in fails" })).toBeVisible();
        expect(await whole(page)).toBe(true);
        await moreChips(page).tap();
        const order = [
          "Code Review",
          "GitHub sign-in fails",
          "Waiting on foreman",
          "Blocked by",
          "Paused",
        ];
        await follows(page, order);
        const rest = await popChips(page).count();
        await expect(moreChips(page)).toHaveAccessibleName(
          rest === 1 ? "1 More chip" : `${rest} More chips`,
        );
        await expect(page.locator(".px-ihead__meta .px-sr-only")).toHaveCount(
          (await icon.count()) ? 0 : 1,
        );
        await bothWays(page, order);
      });

      for (const by of ["tap", "Enter"] as const)
        test(`the thread chip in the popup opens the thread and closes the popup, by ${by}`, async ({
          context,
          fake,
          page,
        }) => {
          await show(page, fake, most);
          await moreChips(page).tap();
          const chip = popup(page).getByRole("link", { name: /^Waiting on you/ });
          const url = page.url();
          const tab = context.waitForEvent("page");
          await chip.click({ modifiers: ["ControlOrMeta"] });
          await (await tab).close();
          await expect(popup(page)).toBeVisible();
          await itemStays(page, url);
          if (by === "tap") await chip.tap();
          else await chip.press("Enter");
          await expect(page).toHaveURL(/[?&]thread=th_0000000100(&|$)/);
          await expect(popup(page)).toHaveCount(0);
          await expect(
            place === "page" ? page.locator(".px-ihead h1") : moreChips(page),
          ).toBeFocused();
        });

      test("a tap on an i opens its tooltip in the row and in the popup, which stays open", async ({
        fake,
        page,
      }) => {
        fake.setItem(itemFor("in-progress", { id: OTHER, title: "Shared column picker" }));
        await show(page, fake, chipped([FAILED, FOREMAN, BLOCKED, PAUSED]));
        const url = page.url();
        await moreChips(page).tap();
        const i = popup(page).getByRole("button", { name: /^Reason: Ask the foreman/ });
        await i.tap();
        await expect(tip(page)).toContainText("Ask the foreman to resume it.");
        expect(await y(tip(page))).toBeGreaterThanOrEqual(await end(i));
        expect(await onScreen(tip(page))).toBe(true);
        await expect(popup(page)).toBeVisible();
        const by = popup(page).getByRole("button", { name: `Reason: ${OTHER}` });
        await by.tap();
        await expect(tip(page)).toHaveCount(0);
        await expect(linkBox(page)).toBeVisible();
        expect(await y(linkBox(page))).toBeGreaterThan(await end(by));
        expect(await onScreen(linkBox(page))).toBe(true);
        await page.keyboard.press("Escape");
        await expect(linkBox(page)).toHaveCount(0);
        await expect(popup(page)).toBeVisible();
        await page.keyboard.press("Escape");
        await expect(popup(page)).toHaveCount(0);
        await expect(moreChips(page)).toBeFocused();
        await itemStays(page, url);
        await moreChips(page).tap();
        await by.tap();
        await otherLink(page).tap();
        await expect(page).toHaveURL(new RegExp(`/items/${OTHER}$`));
      });

      test("by keyboard: Enter opens it, Tab stays inside, Escape closes the tooltip, then the popup", async ({
        fake,
        page,
      }) => {
        await show(page, fake, chipped([FAILED, FOREMAN, BLOCKED, PAUSED]));
        const url = page.url();
        await moreChips(page).focus();
        await page.keyboard.press("Enter");
        const inside = popup(page).locator(".px-info");
        await expect(inside).toHaveCount(3);
        await expect(inside.nth(0)).toBeFocused();
        await expect(tip(page)).toBeVisible();
        await page.keyboard.press("Tab");
        await expect(inside.nth(1)).toBeFocused();
        await expect(linkBox(page)).toBeVisible();
        await page.keyboard.press("Tab");
        await expect(otherLink(page)).toBeFocused();
        await page.keyboard.press("Tab");
        await expect(inside.nth(2)).toBeFocused();
        await expect(linkBox(page)).toHaveCount(0);
        await page.keyboard.press("Tab");
        await expect(inside.nth(0)).toBeFocused();
        await page.keyboard.press("Shift+Tab");
        await expect(inside.nth(2)).toBeFocused();
        await expect(tip(page)).toBeVisible();
        await page.keyboard.press("Escape");
        await expect(tip(page)).toBeHidden();
        await expect(popup(page)).toBeVisible();
        await page.keyboard.press("Escape");
        await expect(popup(page)).toHaveCount(0);
        await expect(moreChips(page)).toBeFocused();
        await itemStays(page, url);
        await page.keyboard.press("Space");
        await expect(popup(page)).toBeVisible();
      });

      test("row, number and open popup follow the chips", async ({ fake, page }) => {
        await show(page, fake, chipped([FAILED, FOREMAN, PAUSED]));
        await moreChips(page).focus();
        await page.keyboard.press("Enter");
        const node = await popup(page).elementHandle();
        const same = () => popup(page).evaluate((el, was) => el === was, node);
        push(fake, chipped([FAILED, { ...FOREMAN, raisedAt: NOW - 47 * MIN }, PAUSED]));
        await expect(popup(page).getByText("47m")).toBeVisible();
        expect(await same()).toBe(true);
        push(fake, chipped([FAILED, FOREMAN, BLOCKED, PAUSED]));
        await expect(popChips(page)).toHaveCount(3);
        await expect(moreChips(page)).toHaveText("3 More");
        expect(await same()).toBe(true);
        await popup(page).locator(".px-info").last().focus();
        push(fake, chipped([FAILED, FOREMAN, BLOCKED]));
        await expect(moreChips(page)).toHaveText("2 More");
        await expect(moreChips(page)).toBeFocused();
        expect(await same()).toBe(true);
        expect(await whole(page)).toBe(true);
        await popup(page).locator(".px-info").first().focus();
        push(fake, chipped([PAUSED]));
        await expect(moreChips(page)).toHaveCount(0);
        await expect(popup(page)).toHaveCount(0);
        await expect(page.locator(".px-ihead h1")).toBeFocused();
        expect(await names(rowChips(page))).toEqual(["In Progress", "Paused"]);
      });

      test("a turned screen shows all chips, turned back the row is as before", async ({
        fake,
        page,
      }) => {
        await show(page, fake, chipped([FAILED, FOREMAN, BLOCKED, PAUSED]));
        await moreChips(page).tap();
        const row = await names(rowChips(page));
        await page.setViewportSize({ width: 844, height: width });
        await expect(moreChips(page)).toHaveCount(0);
        await expect(popup(page)).toHaveCount(0);
        await expect(rowChips(page)).toHaveCount(5);
        await page.setViewportSize({ width, height: 844 });
        await expect(moreChips(page)).toBeVisible();
        expect(await names(rowChips(page))).toEqual(row);
        expect(await whole(page)).toBe(true);
      });

      /**
       * The targets a tap hits on less than 44 px, in whole and in half pixels. A hit test looks at a square of 1 px
       * from its point on, so half steps are taken in their middle: on a shared edge the neighbour would win.
       */
      const small = (page: Page, sel: string) =>
        page.evaluate(async (sel) => {
          await Promise.all(document.getAnimations().map((a) => a.finished.catch(() => 0)));
          const all = [...document.querySelectorAll<HTMLElement>(sel)];
          const found = all.flatMap((el) => {
            const bar = el.closest(".px-tabs");
            const mid = () => {
              const r = el.getBoundingClientRect();
              return [Math.floor(r.left + r.width / 2), Math.floor(r.top + r.height / 2)];
            };
            if (bar) bar.scrollLeft += mid()[0] - innerWidth / 2;
            const [x, y] = mid();
            const size = (step: number, dx: number, dy: number) => {
              const on = (i: number) => {
                const d = i * step + (step < 1 ? step / 2 : 0);
                const at = document.elementFromPoint(x + dx * d, y + dy * d);
                return at?.closest("a, button") === el;
              };
              if (!on(0)) return 0;
              let [from, to] = [0, 1];
              while (on(from - 1)) from--;
              while (on(to)) to++;
              return (to - from) * step;
            };
            const sizes = [size(1, 1, 0), size(1, 0, 1), size(0.5, 1, 0), size(0.5, 0, 1)];
            return Math.min(...sizes) >= 44 ? [] : [`${el.className} ${el.textContent} ${sizes}`];
          });
          return all.length ? found : [`nothing at ${sel}`];
        }, sel);
      const HEAD = ":is(.px-item__top, .px-mhead--back, .px-sheet__head) :is(a, button)";
      const scrollTo = (page: Page, top: number) =>
        page.evaluate(
          (top) =>
            (document.querySelector(".px-sheet__body") ?? document.documentElement).scrollTo({
              top,
              behavior: "instant",
            }),
          top,
        );
      const text = { descriptionHtml: long.descriptionHtml };

      test("a tap hits every target of the top on 44 px, at rest and scrolled", async ({
        fake,
        page,
      }) => {
        const one = (flags: ItemView["flags"]) => ({ ...chipped(flags), ...text });
        const draft = itemFor("draft", {
          id: ID,
          title: "Draft",
          moves: refusedPlanned(["agent-set"]),
        });
        const you = { ...full.flags[1], raisedAt: NOW - 12 * MIN };
        const views: [ItemView, string][] = [
          [one([FAILED, FOREMAN, BLOCKED, PAUSED]), ".px-chips__more"],
          [one([BLOCKED]), ".px-ihead__meta .px-linktip .px-info"],
          [{ ...most, title: `${full.title} ${full.title}`, flags: [you] }, ".px-ihead__cut"],
          [{ ...most, title: "Short", standing: undefined, flags: [you] }, ".px-flag--link"],
          [{ ...draft, ...text }, ".px-ihead__state .px-info"],
        ];
        await show(page, fake, views[0][0]);
        for (const [v, shown] of views) {
          push(fake, v);
          await expect(page.getByRole("heading", { level: 1, name: v.title })).toBeAttached();
          await expect(page.locator(shown).first()).toBeVisible();
          for (const top of [0, 600]) {
            await scrollTo(page, top);
            expect(await small(page, HEAD), `${shown} at ${top}`).toEqual([]);
            if (shown !== ".px-ihead__cut") continue;
            const title = page.locator(shown);
            await title.tap();
            await expect(title).toHaveAttribute("aria-expanded", "true");
            expect(await small(page, HEAD), `open title at ${top}`).toEqual([]);
            await title.tap();
            await expect(title).toHaveAttribute("aria-expanded", "false");
          }
        }
      });

      test("a tap hits every target in the popups of the top on 44 px, at rest and scrolled", async ({
        fake,
        page,
      }) => {
        const over = ".px-over :is(a, button)";
        await show(page, fake, { ...most, ...text, title: "Short" });
        for (const top of [0, 600]) {
          await scrollTo(page, top);
          await moreChips(page).tap();
          await expect(popup(page)).toBeVisible();
          expect(await small(page, over)).toEqual([]);
          await popup(page)
            .getByRole("button", { name: `Reason: ${OTHER}` })
            .tap();
          await expect(linkBox(page)).toBeVisible();
          expect(await small(page, ".px-linktip__box a")).toEqual([]);
          await page.keyboard.press("Escape");
          await page.keyboard.press("Escape");
          await more(page).tap();
          expect(await small(page, over)).toEqual([]);
          await page.keyboard.press("Escape");
          await page.getByRole("button", { name: "2 things wait for you" }).tap();
          expect(await small(page, over)).toEqual([]);
          await page.keyboard.press("Escape");
        }
        push(fake, { ...long, ...WAIT_SETS.two });
        await expect(page.getByRole("heading", { level: 1, name: long.title })).toBeAttached();
        for (const top of [0, 600]) {
          await scrollTo(page, top);
          await page.getByRole("button", { name: /things wait for you$/ }).tap();
          await expect(page.locator(".px-over .px-copy").first()).toBeVisible();
          expect(await small(page, over)).toEqual([]);
          await page.keyboard.press("Escape");
        }
      });

      test("the targets at the id are 44 px and end where the next one starts", async ({
        fake,
        page,
      }) => {
        await show(page, fake, chipped([]));
        const areas = await page.evaluate(() => {
          const head =
            document.querySelector(".px-sheet__head") ?? document.querySelector(".px-mhead");
          const all = [...(head?.querySelectorAll("a, button") ?? [])];
          const name = (el?: Element | null) =>
            !el ? "" : el.matches(".px-copy") ? "copy" : el.matches("a") ? "id" : "button";
          const at = (x: number, y: number) =>
            document.elementFromPoint(x, y)?.closest("a, button") ?? null;
          return all.map((el) => {
            const r = el.getBoundingClientRect();
            const x = r.left + r.width / 2;
            const y = r.top + r.height / 2;
            const reach = (dx: number, dy: number) => {
              let n = 0;
              while (at(x + dx * (n + 0.5), y + dy * (n + 0.5)) === el) n += 0.5;
              return n;
            };
            const [left, right, up, down] = [reach(-1, 0), reach(1, 0), reach(0, -1), reach(0, 1)];
            const corners = [-left, right].every((dx) =>
              [-up, down].every((dy) => at(x + dx * 0.9, y + dy * 0.9) === el),
            );
            return {
              name: name(el),
              big: left + right >= 43 && up + down >= 43 && corners,
              size: `${left + right}x${up + down}`,
              before: name(at(x - left - 1, y)),
              after: name(at(x + right + 1, y)),
            };
          });
        });
        const big = { big: true, size: expect.any(String) };
        const button = { name: "button", ...big, before: "", after: "" };
        const copy = { name: "copy", ...big, before: "", after: "" };
        expect(areas).toEqual(
          place === "page"
            ? [button, copy]
            : [
                { name: "id", ...big, before: "", after: "copy" },
                { ...copy, before: "id" },
                button,
              ],
        );
      });
    });
