import type { Page } from "@playwright/test";
import {
  board,
  boardOf,
  event,
  item,
  NEEDS,
  needsBoard,
  spec,
  systemHealthy,
  WAIT_SETS,
  withEvents,
  withProjects,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

// web-nav F1: the item's project link opens the project by its Orca key, never the first by name.
test("F1: the project link of a pernix-e2e-sandbox item opens pernix-e2e-sandbox", async ({
  fake,
  page,
}) => {
  fake.setSystem(withProjects());
  fake.setItem({ ...item("it_00000000f1"), title: "Sandbox item", project: "pernix-e2e-sandbox" });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/items/it_00000000f1");
  await expect(page.getByRole("heading", { level: 1, name: "Sandbox item" })).toBeVisible();
  await projectLink(page).click();
  await expect(page).toHaveURL(/\/projects\/orca-1$/);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("pernix-e2e-sandbox");
  await expect(page.getByRole("heading", { name: "Claude-Forvox-PA" })).toHaveCount(0);
});

const SANDBOX = "pernix-e2e-sandbox";
const projectLink = (page: Page) =>
  page
    .locator(".px-panel")
    .filter({ has: page.getByRole("heading", { name: "Details", exact: true }) })
    .getByRole("link", { name: SANDBOX });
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

const cols = (page: Page) => page.locator(".px-board__cols");
const cards = (page: Page) => page.locator(".px-card");
const scrollY = (page: Page) => page.evaluate(() => scrollY);
async function openCard(page: Page) {
  await page
    .locator('a[href^="/items/it_"]')
    .first()
    .evaluate((a: HTMLElement) => a.click());
  await expect(page).toHaveURL(/[?&]item=it_/);
  await expect(page.getByRole("dialog")).toBeVisible();
}
async function boardAt(page: Page, fake: Fake, mobile: boolean) {
  fake.setBoard(boardOf(72));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  if (mobile) await page.getByRole("button", { name: /^Show \d+ more$/ }).click();
  const pos = () =>
    mobile
      ? page.evaluate(() => window.scrollY)
      : cols(page).evaluate((el) => Math.round(el.scrollLeft));
  // Two frames: a pending frame-based restore has run, and the router has seen the scroll event.
  const frames = () =>
    page.evaluate(
      () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(0)))),
    );
  const to = async (n: number) => {
    await frames();
    // A scroll by script is no input: while the router holds the place, it could put it back.
    await expect(page.locator("html")).not.toHaveClass(/px-held/);
    if (mobile) await page.evaluate((y) => scrollTo({ top: y, behavior: "instant" }), n);
    else await cols(page).evaluate((el, x) => el.scrollTo({ left: x, behavior: "instant" }), n);
    await frames();
    expect(await pos()).toBe(n);
  };
  return { pos, to };
}

test("F2: Back after Forward restores the newer position, not the first visit's (R4.1)", async ({
  fake,
  page,
  isMobile,
}) => {
  const b = await boardAt(page, fake, isMobile);
  await b.to(40);
  await openCard(page);
  await page.goBack();
  await expect.poll(b.pos).toBe(40);
  await b.to(160);
  await page.goForward();
  await expect(page).toHaveURL(/[?&]item=it_/);
  await page.goBack();
  await expect(page).toHaveURL(/\/board/);
  await expect.poll(b.pos).toBe(160);
});

test("Back and Forward on an item page restore the place the human left (R4.5)", async ({
  fake,
  page,
}) => {
  const long = (id: string, title: string) => ({
    ...item(id),
    title,
    descriptionHtml: Array.from({ length: 90 }, (_, i) => `<p>Line ${i + 1}</p>`).join(""),
  });
  fake.setItem(long("it_00000000f1", "First item"));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/items/it_00000000f1");
  await expect(h1(page)).toHaveText("First item");
  // Two frames: a pending frame-based restore has run, and the router has seen the scroll event.
  const frames = () =>
    page.evaluate(
      () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(0)))),
    );
  const to = async (y: number) => {
    await frames();
    await expect(page.locator("html")).not.toHaveClass(/px-held/);
    await page.evaluate((v) => scrollTo({ top: v, behavior: "instant" }), y);
    await frames();
    expect(await scrollY(page)).toBe(y);
  };
  await to(700);
  await page
    .getByRole("navigation", { name: "Item" })
    .getByRole("link", { name: "History" })
    .click();
  await expect(page).toHaveURL(/\/history$/);
  await expect.poll(() => scrollY(page)).toBe(0);
  await page.goBack();
  await expect(page).toHaveURL(/\/it_00000000f1$/);
  await expect.poll(() => scrollY(page)).toBe(700);
  await expect(h1(page)).toBeFocused();
  await to(500);
  await page.goForward();
  await expect(page).toHaveURL(/\/history$/);
  await page.goBack();
  await expect(page).toHaveURL(/\/it_00000000f1$/);
  await expect.poll(() => scrollY(page)).toBe(500);
});

const LATE = {
  "Spec docs": /\/assets\/stages-[^/]*\.js/,
  Attachments: /\/assets\/(AttachmentsCard|AssignTab)-[^/]*\.js/,
  Experts: /\/assets\/(Experts|ExpertChats)-[^/]*\.js/,
};
for (const [late, lines, anchoring, reads] of [
  ["Spec docs", 5, true, false],
  ["Spec docs", 80, true, false],
  ["Attachments", 5, true, false],
  ["Attachments", 80, true, false],
  ["Experts", 5, true, false],
  ["Experts", 80, true, false],
  ["Spec docs", 80, false, false],
  ["Attachments", 80, true, true],
  ["Attachments", 80, false, true],
] as const)
  test(`Back on a phone: "${late}" that loads late above the reader ${reads ? "does not pull back one who scrolls" : "leaves his line in place"}, ${lines} lines, ${anchoring ? "with" : "without"} scroll anchoring (R4.5)`, async ({
    fake,
    page,
    isMobile,
  }) => {
    test.skip(!isMobile, "one column only on a phone");
    if (!anchoring)
      await page.addInitScript(() =>
        addEventListener("DOMContentLoaded", () => {
          const s = new CSSStyleSheet();
          s.replaceSync("* { overflow-anchor: none !important }");
          document.adoptedStyleSheets = [s];
        }),
      );
    fake.setItem({
      ...spec,
      descriptionHtml: Array.from({ length: lines }, (_, i) => `<p>Line ${i + 1}</p>`).join(""),
      history: withEvents(60, spec.id),
    });
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(`/items/${spec.id}`);
    const heading = (name: string) =>
      page.locator(".px-item").getByRole("heading", { name, exact: true });
    const line = heading("Details");
    const top = () => line.evaluate((el) => Math.round(el.getBoundingClientRect().top));
    const frames = () =>
      page.evaluate(
        () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(0)))),
      );
    for (const name of Object.keys(LATE)) await expect(heading(name)).toBeVisible();
    await expect(page.locator(".px-item [aria-busy=true]")).toHaveCount(0);
    await line.evaluate((el) =>
      scrollBy({ top: el.getBoundingClientRect().top - 300, behavior: "instant" }),
    );
    await frames();
    const [y, was] = [Number(await scrollY(page)), await top()];
    await page
      .getByRole("navigation", { name: "Item" })
      .getByRole("link", { name: "History" })
      .click();
    await expect(page).toHaveURL(/\/history$/);
    let release = () => {};
    const held = new Promise<void>((r) => {
      release = r;
    });
    await page.route(LATE[late], async (r) => {
      await held;
      await r.continue();
    });
    // After a reload the parts of the page load again.
    await page.reload();
    await expect(h1(page)).toBeVisible();
    await page.goBack();
    await expect(line).toBeVisible();
    await expect.poll(() => scrollY(page)).toBe(y);
    await expect(heading(late)).toHaveCount(0);
    await frames();
    if (reads) {
      await page.mouse.move(200, 500);
      await page.mouse.wheel(0, -120);
      await expect.poll(() => scrollY(page)).toBe(y - 120);
      await frames();
    }
    const read = await top();
    release();
    await expect(heading(late)).toBeVisible();
    await expect(page.locator(".px-item [aria-busy=true]")).toHaveCount(0);
    await frames();
    if (!reads) {
      await expect.poll(top).toBe(was);
      expect(await scrollY(page)).toBe(y);
    } else if (anchoring) expect(await top()).toBe(read);
    else expect(await scrollY(page)).toBe(y - 120);
  });

for (const [update, short, anchoring] of [
  ["a notice above", 70, true],
  ["a notice above", 70, false],
  ["text at the end", 30, true],
  ["text at the end", 30, false],
] as const)
  test(`Back to a page that is now shorter: once its reads are answered, ${update} leaves the line in place, ${anchoring ? "with" : "without"} scroll anchoring (R4.5)`, async ({
    fake,
    page,
    isMobile,
  }) => {
    const notice = update === "a notice above";
    test.skip(isMobile && !notice, "on a phone the description is not the end of the page");
    if (!anchoring)
      await page.addInitScript(() => {
        const supports = CSS.supports.bind(CSS);
        CSS.supports = (p: string, v?: string) =>
          p !== "overflow-anchor" && (v === undefined ? supports(p) : supports(p, v));
        addEventListener("DOMContentLoaded", () => {
          const s = new CSSStyleSheet();
          s.replaceSync("* { overflow-anchor: none !important }");
          document.adoptedStyleSheets = [s];
        });
      });
    const id = "it_00000000f1";
    const lines = (n: number) => ({
      ...item(id),
      descriptionHtml: Array.from({ length: n }, (_, i) => `<p>Line ${i + 1}</p>`).join(""),
    });
    const frames = (n: number) =>
      page.evaluate(async (n) => {
        for (let i = 0; i < n; i++) await new Promise((r) => requestAnimationFrame(r));
      }, n);
    fake.setItem(lines(90));
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(`/items/${id}`);
    await expect(page.getByText("Line 90", { exact: true })).toBeAttached();
    await expect(page.locator(".px-item [aria-busy=true]")).toHaveCount(0);
    await page.evaluate(() => scrollTo({ top: 1200, behavior: "instant" }));
    await frames(2);
    expect(await scrollY(page)).toBe(1200);
    await page
      .getByRole("navigation", { name: "Item" })
      .getByRole("link", { name: "History" })
      .click();
    await expect(page).toHaveURL(/\/history$/);
    const read = page.waitForResponse((r) => r.url().endsWith(`/api/items/${id}`));
    fake.setItem(lines(short));
    fake.emit(event(id));
    await read;
    await frames(3);
    const answer = fake.hold(`/api/items/${id}/experts`);
    await page.goBack();
    await expect(page.locator(".px-ex[aria-busy=true]")).toBeAttached();
    await expect(page.getByText(`Line ${short + 1}`, { exact: true })).toHaveCount(0);
    answer();
    await expect(page.locator(".px-item [aria-busy=true]")).toHaveCount(0);
    await frames(20);
    const [name, top] = await page.evaluate(() => {
      const p = [...document.querySelectorAll(".px-item p")].filter(
        (p) => /^Line/.test(p.textContent ?? "") && p.getBoundingClientRect().top > 100,
      )[0];
      return [String(p.textContent), Math.round(p.getBoundingClientRect().top)] as const;
    });
    const y = Number(await scrollY(page));
    expect(y).toBeGreaterThan(0);
    fake.setItem(notice ? { ...lines(short), ...WAIT_SETS.one } : lines(short + 20));
    fake.emit(event(id));
    await expect(
      page.getByText(notice ? "An agent waits for you" : `Line ${short + 20}`, { exact: true }),
    ).toBeAttached();
    await frames(3);
    const line = page.getByText(name, { exact: true });
    expect(await line.evaluate((p) => Math.round(p.getBoundingClientRect().top))).toBe(top);
    if (!notice) expect(await scrollY(page)).toBe(y);
  });

test("Back holds the place when a part above grows and one below shrinks in the same frame, and leaves no trace (R4.5)", async ({
  fake,
  page,
}) => {
  const id = "it_00000000f1";
  const lines = Array.from({ length: 90 }, (_, i) => `<p>Line ${i + 1}</p>`).join("");
  fake.setItem({ ...item(id), descriptionHtml: lines });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${id}`);
  await expect(page.getByText("Line 90", { exact: true })).toBeAttached();
  await expect(page.locator(".px-item [aria-busy=true]")).toHaveCount(0);
  const frames = (n: number) =>
    page.evaluate(async (n) => {
      for (let i = 0; i < n; i++) await new Promise((r) => requestAnimationFrame(r));
    }, n);
  await page.evaluate(() => scrollTo({ top: 1200, behavior: "instant" }));
  await frames(2);
  await page
    .getByRole("navigation", { name: "Item" })
    .getByRole("link", { name: "History" })
    .click();
  await expect(page).toHaveURL(/\/history$/);
  const answer = fake.hold(`/api/items/${id}/experts`);
  await page.goBack();
  await expect(page.locator(".px-ex[aria-busy=true]")).toBeAttached();
  await expect.poll(() => scrollY(page)).toBe(1200);
  const pad = (first: number, last: number) =>
    page.evaluate(
      ([first, last]) => {
        const p = [...document.querySelectorAll<HTMLElement>(".px-item p")].filter((p) =>
          /^Line/.test(p.textContent ?? ""),
        );
        p[0].style.paddingBottom = `${first}px`;
        p[p.length - 1].style.paddingBottom = `${last}px`;
      },
      [first, last],
    );
  await pad(0, 300);
  await frames(2);
  await pad(400, 0);
  await frames(2);
  expect(await scrollY(page)).toBe(1200);
  await pad(0, 300);
  await frames(2);
  expect(await scrollY(page)).toBe(1200);
  answer();
  await expect(page.locator(".px-item [aria-busy=true]")).toHaveCount(0);
  await expect(page.locator("html")).not.toHaveClass(/px-held/);
});

const TAKES_FOCUS = [
  "/needs-you",
  "/projects",
  "/projects/orca-1",
  "/system",
  "/settings",
  "/items/new",
  `/items/${spec.id}/edit`,
];
/** Holds the code of the pages back until the returned function is called. */
const holdPages = async (page: Page) => {
  let load = () => {};
  const go = new Promise<void>((done) => {
    load = done;
  });
  await page.route(/\/assets\/(Form|Item|Needs|Project|System)Page-[^/]*\.js$/, async (route) => {
    await go;
    await route.continue();
  });
  return load;
};

test("Back holds the place when a page takes over the focus from its skeleton (R4.5)", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "the same code, and a phone has no link away from a form");
  // Every page and its skeleton are longer than the window.
  await page.addInitScript(() =>
    addEventListener("DOMContentLoaded", () => {
      document.body.style.minHeight = "3000px";
    }),
  );
  await open(page, fake, "/board");
  for (const path of TAKES_FOCUS)
    await test.step(path, async () => {
      await page.goto(path);
      await expect(page.locator("main [aria-busy=true]")).toHaveCount(0);
      expect(await scrollY(page)).toBe(0);
      await page.evaluate(() => scrollTo({ top: 700, behavior: "instant" }));
      await expect.poll(() => scrollY(page)).toBe(700);
      await page
        .getByRole("navigation", { name: "Main" })
        .getByRole("link", { name: "Board" })
        .click();
      await expect(page).toHaveURL(/\/board/);
      const load = await holdPages(page);
      await page.reload();
      // The shell sets the title in the effect that also moves the focus: Back before it moves none.
      await expect(page).toHaveTitle(/ · Pernix$/);
      await page.goBack();
      const waits = page.locator('main [aria-busy=true] h1[tabindex="-1"]');
      await expect(waits).toBeFocused();
      const skeleton = await waits.elementHandle();
      await expect.poll(() => scrollY(page)).toBe(700);
      load();
      await expect.poll(() => skeleton?.evaluate((h1) => h1.isConnected)).toBe(false);
      await expect(page.locator('main h1[tabindex="-1"]')).toBeFocused();
      await expect(page.locator("html")).not.toHaveClass(/px-held/);
      expect.soft(await scrollY(page), path).toBe(700);
      await page.unrouteAll();
    });
});

for (const bar of ["is hidden", "hides during the hold"])
  test(`Back on a phone holds the place on a page that is still short when the address bar ${bar} (R4.5)`, async ({
    fake,
    page,
  }) => {
    const { width, height } = page.viewportSize() ?? { width: 0, height: 0 };
    // A hidden bar makes the visible height larger, `clientHeight` stays as with the bar.
    await page.addInitScript((h) => {
      const own = Object.getOwnPropertyDescriptor(Element.prototype, "clientHeight");
      Object.defineProperty(Element.prototype, "clientHeight", {
        configurable: true,
        get() {
          return this === document.documentElement ? h : own?.get?.call(this);
        },
      });
    }, height);
    const hide = () => page.setViewportSize({ width, height: height + 80 });
    const frames = (n: number) =>
      page.evaluate(async (n) => {
        for (let i = 0; i < n; i++) await new Promise((r) => requestAnimationFrame(r));
      }, n);
    if (bar === "is hidden") await hide();
    const id = "it_00000000f1";
    const lines = Array.from({ length: 90 }, (_, i) => `<p>Line ${i + 1}</p>`).join("");
    const last = page.getByText("Line 90", { exact: true });
    fake.setItem({ ...item(id), descriptionHtml: lines });
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(`/items/${id}`);
    await expect(last).toBeAttached();
    await expect(page.locator(".px-item [aria-busy=true]")).toHaveCount(0);
    await page.evaluate(() => scrollTo({ top: 1200, behavior: "instant" }));
    await frames(2);
    await page
      .getByRole("navigation", { name: "Item" })
      .getByRole("link", { name: "History" })
      .click();
    await expect(page).toHaveURL(/\/history$/);
    const answer = fake.hold(`/api/items/${id}`);
    const load = await holdPages(page);
    await page.reload();
    await expect(page).toHaveTitle(/ · Pernix$/);
    await page.goBack();
    await expect(page).toHaveURL(new RegExp(`${id}$`));
    // Short, but longer than the window: the place is at the end of the page.
    await page.evaluate(() => {
      document.body.style.minHeight = "1500px";
    });
    await expect
      .poll(() => scrollY(page))
      .toBe(bar === "is hidden" ? 1420 - height : 1500 - height);
    // Only now the page takes over from its skeleton, and with it the focus.
    const skeleton = await page.locator('main h1[tabindex="-1"]').elementHandle();
    load();
    await expect.poll(() => skeleton?.evaluate((h1) => h1.isConnected)).toBe(false);
    await expect(page.locator('main h1[tabindex="-1"]')).toBeFocused();
    await frames(5);
    if (bar !== "is hidden") await hide();
    await frames(5);
    await expect(last).toHaveCount(0);
    await expect(page.locator("html")).toHaveClass(/px-held/);
    answer();
    await expect(last).toBeAttached();
    await expect.poll(() => scrollY(page)).toBe(1200);
  });

test("F2: reload on an item, then Back restores the board's window scroll once it has loaded (R4.2)", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(!isMobile, "the desktop board does not scroll the window");
  const b = await boardAt(page, fake, true);
  await b.to(120);
  await openCard(page);
  await page.reload();
  await expect(page.getByRole("dialog").getByRole("heading", { level: 1 })).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(/\/board/);
  await expect.poll(b.pos).toBe(120);
});

test("F1: Back to /system restores its window scroll when its data lands after the first frame (R4.2)", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(!isMobile, "mobile /system scrolls the window");
  await page.setViewportSize({ width: 390, height: 844 });
  fake.setSystem(systemHealthy);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/system");
  await expect(page.getByRole("region", { name: "Daemon", exact: true })).toBeVisible();
  await page.evaluate(() => scrollTo({ top: 300, behavior: "instant" }));
  await expect.poll(() => scrollY(page)).toBe(300);
  // Two frames, so the router has seen the scroll event before leaving.
  await page.evaluate(
    () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(0)))),
  );
  await page
    .getByRole("navigation", { name: "Main" })
    .getByRole("link", { name: "Board", exact: true })
    .click();
  await expect(page).toHaveURL(/\/board/);
  await page.route("**/api/system", async (r) => {
    await new Promise((d) => setTimeout(d, 800));
    await r.continue();
  });
  await page.goBack();
  await expect(page).toHaveURL(/\/system$/);
  await expect(page.getByRole("region", { name: "Daemon", exact: true })).toBeVisible();
  await expect.poll(() => scrollY(page)).toBe(300);
});

test("F2 mobile: the status column is in the URL; Back restores it, Show more and window scroll", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(!isMobile, "mobile board (390x844)");
  await page.setViewportSize({ width: 390, height: 844 });
  fake.setBoard(boardOf(72));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  const name = page.locator(".px-switch__name");
  const first = await name.textContent();
  await page
    .getByRole("button", { name: first === "Draft" ? "Next status" : "Previous status" })
    .click();
  await expect(name).not.toHaveText(first ?? "");
  const picked = await name.textContent();
  await expect(page).toHaveURL(/\/board\?status=[a-z-]+$/);
  await page.getByRole("button", { name: /^Show \d+ more$/ }).click();
  await expect(page.getByRole("button", { name: /^Show \d+ more$/ })).toHaveCount(0);
  const last = cards(page).last();
  await last.scrollIntoViewIfNeeded();
  const before = { cards: await cards(page).count(), y: await scrollY(page) };
  expect(before.y).toBeGreaterThan(0);
  await last.click();
  await expect(page).toHaveURL(/[?&]item=it_/);
  await page.goBack();
  await expect(page).toHaveURL(/\/board\?status=[a-z-]+$/);
  await expect(name).toHaveText(picked ?? "");
  await expect(cards(page)).toHaveCount(before.cards);
  await expect.poll(() => scrollY(page)).toBe(before.y);
  await page.reload();
  await expect(name).toHaveText(picked ?? "");
});

test("F4: the board project filter is by key, and the Project page link lands filtered", async ({
  fake,
  page,
}) => {
  fake.setSystem(withProjects());
  const e = board.entries[0];
  fake.setBoard({
    ...board,
    entries: [
      { ...e, id: "it_00000000a1", project: SANDBOX },
      { ...e, id: "it_00000000a2", project: FORVOX },
    ],
  });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board?project=orca-1");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await expect(cards(page)).toHaveCount(1);
  await expect(page.locator('.px-card[data-id="it_00000000a1"]')).toBeAttached();
  await expect(
    page.locator(".px-fb-chip__main").filter({ hasText: "Project" }).first(),
  ).toContainText(SANDBOX);
  expect(await page.evaluate(() => localStorage.getItem("pernix.board.query"))).toBe(
    "project=orca-1",
  );
});

test("F5: an unknown project stays applied and is named; a project with no items says so", async ({
  fake,
  page,
}) => {
  await open(page, fake, "/board?project=nope");
  const empty = page.locator(".px-empty");
  await expect(empty.getByRole("heading", { name: "No items match" })).toBeVisible();
  await expect(empty).toContainText("unknown project nope");
  await expect(page).toHaveURL(/\/board\?project=nope$/);
  await expect(cards(page)).toHaveCount(0);
  await empty.getByRole("button", { name: "Clear filters" }).click();
  await expect(page).toHaveURL(/\/board$/);
  await expect(cards(page)).toHaveCount(1);

  await page.goto("/board?project=orca-3&mine=1");
  await expect(empty.getByRole("heading", { name: "No items in zeta-empty" })).toBeVisible();
  await expect(page).toHaveURL(/\/board\?project=orca-3&mine=1$/);
  await empty.getByRole("button", { name: "Clear filter", exact: true }).click();
  await expect(page).toHaveURL(/\/board\?mine=1$/);
});

const mainNav = (page: Page) => page.getByRole("navigation", { name: "Main" });

test("F3: an item opened from Needs you keeps Needs you active; a deep load has none", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "the item page shows the top bar nav on desktop only (1440x900)");
  fake.setBoard(needsBoard);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/needs-you");
  await expect(h1(page)).toHaveText("Needs you");
  await page
    .getByRole("region", { name: /^Doc approval/ })
    .getByRole("link")
    .first()
    .click();
  await expect(page).toHaveURL(new RegExp(`/items/${NEEDS.doc}/docs`));
  const current = mainNav(page).locator('[aria-current="page"]');
  await expect(current).toHaveCount(1);
  await expect(current).toContainText("Needs you");
  await page.goto(`/items/${NEEDS.doc}`);
  await expect(h1(page)).toBeVisible();
  await expect(mainNav(page).getByRole("link", { name: /^Board/ })).toBeVisible();
  await expect(current).toHaveCount(0);
});

test("960 to 1040 px: no two parts of the top bar overlap, with a two-digit Needs you number", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "desktop top bar");
  fake.setBoard({ ...board, entries: [], messageQuestions: 88 });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  // The bar without a nav while the shell starts: the subtitle is already hidden at 1000 px.
  const release = fake.hold("/api/board");
  await page.setViewportSize({ width: 1000, height: 900 });
  await page.goto("/board");
  await expect(page.locator(".px-topbar .px-brand__name")).toBeVisible();
  await expect(page.locator(".px-topbar .px-brand__sub")).toBeHidden();
  release();
  await expect(page.locator(".px-topbar .px-conn--connected")).toBeVisible();
  await expect(page.locator(".px-topbar .px-badge")).toHaveText("88");
  for (const width of [960, 1000, 1040]) {
    await page.setViewportSize({ width, height: 900 });
    const { names, hits } = await page.locator(".px-topbar").evaluate((bar) => {
      // Controls and icons by their box, words by their text: the nav's own box shrinks while its entries run out of it.
      const parts = [...bar.querySelectorAll("*")].flatMap((el) => {
        const text = [...el.childNodes].find((n) => n.nodeType === 3 && n.textContent?.trim());
        const range = document.createRange();
        if (text) range.selectNode(text);
        const own = el.matches("a, button, svg, .px-conn, .px-conn__dot, .px-badge") ? [el] : [];
        return [...own, ...(text ? [range] : [])]
          .map((x) => ({
            el,
            name: text?.textContent ?? el.getAttribute("aria-label") ?? el.tagName,
            box: x.getBoundingClientRect(),
          }))
          .filter((p) => p.box.width > 0);
      });
      const hits = parts.flatMap((a, i) =>
        parts.slice(i + 1).flatMap((b) => {
          if (a.el.contains(b.el) || b.el.contains(a.el)) return [];
          const x = Math.min(a.box.right, b.box.right) - Math.max(a.box.left, b.box.left);
          const y = Math.min(a.box.bottom, b.box.bottom) - Math.max(a.box.top, b.box.top);
          return x > 0 && y > 0 ? [`${a.name} / ${b.name}: ${x.toFixed(1)} px`] : [];
        }),
      );
      return { names: parts.map((p) => p.name), hits };
    });
    expect(names).toEqual(
      expect.arrayContaining([
        "Pernix",
        "Board",
        "Needs you",
        "88",
        "Settings",
        "pernixd",
        "New item",
      ]),
    );
    expect(hits, `overlaps at ${width} px`).toEqual([]);
  }
});

const ITEM = "it_00000000a0";
async function openItem(page: Page, fake: Fake) {
  fake.setItem({ ...item(ITEM), title: "Sandbox item", project: SANDBOX });
  fake.setSystem(withProjects());
  fake.setBoard({ ...board, entries: [{ ...board.entries[0], id: ITEM, project: SANDBOX }] });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${ITEM}`);
  await expect(h1(page)).toHaveText("Sandbox item");
}

test("P157 desktop: no breadcrumb, one Back that opens the project board", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "desktop item header (1440x900)");
  await openItem(page, fake);
  await expect(page.getByRole("navigation", { name: "Breadcrumb" })).toHaveCount(0);
  const head = page.locator(".px-ihead");
  await expect(head.getByRole("link", { name: SANDBOX })).toHaveCount(0);
  await expect(projectLink(page)).toHaveAttribute("href", "/projects/orca-1");
  await expect(head.getByText(ITEM)).toHaveCount(1);
  const back = page.getByRole("button", { name: "Back" });
  await expect(back).toHaveCount(1);
  await back.click();
  await expect(page).toHaveURL(/\/board\?project=orca-1$/);
});

test("item -> item by a dependency link: the Back chevron opens the project board, not the previous item", async ({
  fake,
  page,
}) => {
  const dep = { target: "it_00000000b1", until: "start" as const, addedAt: 1_795_000_000_000 };
  fake.setSystem(withProjects());
  fake.setItem({ ...item(ITEM), title: "Sandbox item", project: SANDBOX, deps: [dep] });
  fake.setBoard({ ...board, entries: [{ ...board.entries[0], id: ITEM, project: SANDBOX }] });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board?project=orca-1");
  // The card link, not `.px-card`: a skeleton card matches that until the board loads.
  await page.locator(".px-card__link").first().click();
  await expect(page.getByRole("dialog").getByRole("heading", { level: 1 })).toHaveText(
    "Sandbox item",
  );
  await page.locator(".px-dep").getByRole("link", { name: dep.target }).click();
  await expect(h1(page)).toHaveText(`Fixture ${dep.target}`);
  await page.getByRole("button", { name: "Back" }).click();
  await expect(page).toHaveURL(/\/board\?project=orca-1$/);
  await expect(page.locator(".px-card").first()).toBeVisible();
});

test("F10 mobile: the project is a link in Details; Back on a deep load goes to the project board", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(!isMobile, "mobile item header (390x844)");
  await page.setViewportSize({ width: 390, height: 844 });
  await openItem(page, fake);
  const link = projectLink(page);
  await expect(link).toBeVisible();
  await expect(link).toHaveAttribute("href", "/projects/orca-1");
  await page.getByRole("button", { name: "Back" }).click();
  await expect(page).toHaveURL(/\/board\?project=orca-1$/);
  await page.goto(`/items/${ITEM}`);
  await link.click();
  await expect(page).toHaveURL(/\/projects\/orca-1$/);
  await expect(h1(page)).toHaveText(SANDBOX);
});

test("F10 Details: the Project value opens the project", async ({ fake, page, isMobile }) => {
  test.skip(isMobile, "desktop Details panel (1440x900)");
  await openItem(page, fake);
  await page
    .locator(".px-panel")
    .filter({ has: page.getByRole("heading", { name: "Details", exact: true }) })
    .getByRole("link", { name: SANDBOX })
    .click();
  await expect(page).toHaveURL(/\/projects\/orca-1$/);
  await expect(h1(page)).toHaveText(SANDBOX);
});

test("F11: the System page title matches its nav label", async ({ fake, page }) => {
  fake.setSystem(systemHealthy);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/system");
  await expect(h1(page)).toHaveText("pernixd");
  await expect(page).toHaveTitle("System · Pernix");
  await expect(
    page.getByRole("navigation", { name: "Main" }).locator('[aria-current="page"]'),
  ).toHaveAccessibleName("System");
});

test.describe("390x844", () => {
  test.use({ viewport: { width: 390, height: 844 } });
  test("F8 mobile: the main menu opens Settings and marks it current", async ({
    fake,
    page,
    isMobile,
  }) => {
    test.skip(!isMobile, "mobile header only");
    fake.setSystem(systemHealthy);
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto("/board");
    const nav = page.getByRole("navigation", { name: "Main" });
    await nav.getByRole("link", { name: "Settings" }).click();
    await expect(page).toHaveURL(/\/settings$/);
    await expect(h1(page)).toHaveText("Settings");
    await expect(nav.locator('[aria-current="page"]')).toHaveAccessibleName("Settings");
  });
});

test("F9 mobile: History and Assignments are tabs; their routes mark the tab and show its panel", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(!isMobile, "mobile item tabs (390x844)");
  await page.setViewportSize({ width: 390, height: 844 });
  await openItem(page, fake);
  const tabs = page.getByRole("navigation", { name: "Item" });
  const current = tabs.locator('[aria-current="page"]');
  await tabs.getByRole("link", { name: "History", exact: true }).click();
  await expect(page).toHaveURL(new RegExp(`/items/${ITEM}/history$`));
  await expect(current).toHaveText("History");
  const panels = page.locator(".px-item__main > .px-panel");
  await expect(panels).toHaveCount(1);
  await expect(panels.getByRole("heading")).toHaveText("History");
  await page.goto(`/items/${ITEM}/assignments`);
  await expect(current).toHaveText(/^Assignments/);
  await expect(page.getByRole("region", { name: "Assignments" })).toBeVisible();
  await expect(page.locator(".px-item__main").getByText("Recent history")).toHaveCount(0);
});
