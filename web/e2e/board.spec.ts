import type { BrowserContext, Page } from "@playwright/test";
import type { BoardEntry, Flag, Status } from "../src/api";
import {
  boardOf,
  event,
  itemFor,
  LIVENESS,
  SPEC,
  spec,
  thread,
  withLiveness,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const LABEL: Record<Status, string> = {
  draft: "Draft",
  planned: "Planned",
  specifying: "Specifying",
  "in-progress": "In Progress",
  "code-review": "Code Review",
  qa: "QA",
  pr: "PR",
  done: "Done",
  abandoned: "Abandoned",
};
const STATUSES = Object.keys(LABEL) as Status[];
const isMobile = (page: Page) => (page.viewportSize()?.width ?? 0) < 640;

async function ready(page: Page, fake: Fake, path = "/board") {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

/** Mobile shows one column; pick it through the status sheet. */
async function showStatus(page: Page, s: Status) {
  await page.locator(".px-switch__current").click();
  const sheet = page.getByRole("dialog", { name: "Status" });
  await sheet
    .locator(".px-switch__row")
    .filter({ has: page.locator(".px-switch__name", { hasText: new RegExp(`^${LABEL[s]}$`) }) })
    .click();
  await expect(sheet).toHaveCount(0);
}

const col = (page: Page, s: Status) => page.locator(`.px-col[data-status="${s}"]`);
const latest = (b: ReturnType<typeof boardOf>) =>
  b.entries.reduce((a, e) => (e.statusSince > a.statusSince ? e : a)).status;

test("Normal: every status column with its count and cards", async ({ fake, page }) => {
  const b = boardOf(24);
  fake.setBoard(b);
  await ready(page, fake);
  const n = (s: Status) => b.entries.filter((e) => e.status === s).length;
  if (isMobile(page)) {
    const s = latest(b);
    await expect(page.locator(".px-col")).toHaveCount(1);
    await expect(page.getByRole("list", { name: `${LABEL[s]}, ${n(s)} items` })).toBeVisible();
    await expect(col(page, s).locator(".px-card")).toHaveCount(Math.min(n(s), 7));
    return;
  }
  await expect(page.locator(".px-col")).toHaveCount(STATUSES.length);
  for (const s of STATUSES) {
    await expect(col(page, s).locator(".px-col__name")).toHaveText(LABEL[s]);
    await expect(col(page, s).locator(".px-col__count")).toHaveText(String(n(s)));
    await expect(col(page, s).locator(".px-card")).toHaveCount(Math.min(n(s), 7));
  }
  const first = b.entries[0];
  await expect(page.locator(`[data-id="${first.id}"] .px-card__link`)).toHaveAccessibleName(
    new RegExp(`^${first.id}, Task, ${first.title}, .+, ${LABEL[first.status]}$`),
  );
  await expect(page.locator(".px-fb-count")).toHaveText("24 items");
});

test("Many items: Show n more reveals the rest of the column", async ({ fake, page }) => {
  fake.setBoard(boardOf(72)); // 8 Draft entries: 7 shown + 1 more
  await ready(page, fake);
  if (isMobile(page)) await showStatus(page, "draft");
  const draft = col(page, "draft");
  await expect(draft.locator(".px-card")).toHaveCount(7);
  await draft.getByRole("button", { name: "Show 1 more" }).click();
  await expect(draft.locator(".px-card")).toHaveCount(8);
  await expect(draft.getByRole("button", { name: /^Show \d+ more$/ })).toHaveCount(0);
});
for (const n of [6, 7, 8, 30]) {
  test(`Cards per column: ${n} items in one column show ${Math.min(n, 7)} cards`, async ({
    fake,
    page,
  }) => {
    fake.setBoard(boardOf(9 * n)); // n per status column
    await ready(page, fake);
    if (isMobile(page)) await showStatus(page, "draft");
    const draft = col(page, "draft");
    await expect(draft.locator(".px-card")).toHaveCount(Math.min(n, 7));
    if (n > 7)
      await expect(draft.getByRole("button", { name: /^Show \d+ more$/ })).toHaveText(
        `Show ${n - 7} more`,
      );
    else await expect(draft.getByRole("button", { name: /^Show \d+ more$/ })).toHaveCount(0);
  });
}
async function setCardsElsewhere(context: BrowserContext, value: string) {
  const other = await context.newPage();
  await other.goto("/settings");
  const group = other.getByRole("region", { name: "Board", exact: true });
  await group.getByRole("textbox", { name: "Cards per column" }).fill(value);
  await group.getByRole("button", { name: "Save cards per column" }).click();
  await expect(group).toContainText("✓ Saved");
  await other.close();
}

test("Cards per column: an open board takes a new value without a reload", async ({
  context,
  fake,
  page,
}) => {
  fake.setBoard(boardOf(72)); // 8 per column
  await ready(page, fake);
  if (isMobile(page)) await showStatus(page, "draft");
  const draft = col(page, "draft");
  await expect(draft.locator(".px-card")).toHaveCount(7);
  await page.evaluate(() => {
    (window as unknown as { seen: boolean }).seen = true;
  });
  await setCardsElsewhere(context, "6");
  await expect(draft.locator(".px-card")).toHaveCount(6);
  await expect(draft.getByRole("button", { name: "Show 2 more" })).toBeVisible();
  expect(await page.evaluate(() => (window as unknown as { seen?: boolean }).seen)).toBe(true);
});

test("Cards per column: a column the human expanded stays expanded when the value changes", async ({
  context,
  fake,
  page,
}) => {
  fake.setBoard(boardOf(72)); // 8 per column
  await ready(page, fake);
  if (isMobile(page)) await showStatus(page, "draft");
  const draft = col(page, "draft");
  await draft.getByRole("button", { name: "Show 1 more" }).click();
  await expect(draft.locator(".px-card")).toHaveCount(8);
  await setCardsElsewhere(context, "6");
  await expect(draft.locator(".px-card")).toHaveCount(8);
  await expect(draft.getByRole("button", { name: /^Show \d+ more$/ })).toHaveCount(0);
});

test("Show more clicked on every column in one task: all stay expanded, and Back restores them", async ({
  fake,
  page,
}) => {
  test.skip(isMobile(page), "desktop shows every column");
  fake.setBoard(boardOf(72)); // 8 per column: 7 shown + 1 more
  await ready(page, fake);
  await expect(page.locator(".px-col__more")).toHaveCount(STATUSES.length);
  // Clicks before the next render must not drop each other's expansion.
  await page.evaluate(() => {
    for (const b of document.querySelectorAll<HTMLElement>(".px-col__more")) b.click();
  });
  await expect(page.locator(".px-col__more")).toHaveCount(0);
  await col(page, "draft").locator(".px-card").last().click();
  await expect(page).toHaveURL(/[?&]item=it_/);
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.goBack();
  await expect(col(page, "abandoned").locator(".px-card")).toHaveCount(8);
  await expect(page.locator(".px-col__more")).toHaveCount(0);
});

test("Empty: No items yet, New item opens the message dialog", async ({ fake, page }) => {
  fake.setBoard({ entries: [], at: 0 });
  await ready(page, fake);
  await expect(page.getByRole("heading", { name: "No items yet" })).toBeVisible();
  await expect(
    page.getByText(
      "The foreman adds items as it plans. You can add one too, or run pernix item create.",
    ),
  ).toBeVisible();
  await page.getByRole("main").getByRole("button", { name: "New item" }).click();
  await expect(page.getByRole("dialog", { name: "New item" })).toBeVisible();
  await expect(page).toHaveURL(/\/board(\?.*)?$/);
});

test("Loading: skeleton while the first board read is held", async ({ fake, page }) => {
  fake.setBoard(boardOf(24));
  const release = fake.hold("/api/board");
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-skelcard").first()).toBeVisible();
  await expect(page.getByText("Loading items", { exact: true })).toBeAttached();
  await expect(page.locator(".px-card[data-id]")).toHaveCount(0);
  release();
  await expect(page.locator(".px-card").first()).toBeVisible();
  await expect(page.locator(".px-skelcard")).toHaveCount(0);
});

test("typing in the loading search box continues once the board loads (B2)", async ({
  fake,
  page,
}) => {
  fake.setBoard(boardOf(24));
  const release = fake.hold("/api/board");
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-skelcard").first()).toBeVisible();
  const search = page.getByRole("textbox", { name: "Search items" });
  await search.click();
  await page.keyboard.type("Board item");
  await page.keyboard.press("ArrowLeft");
  release();
  await expect(page.locator(".px-card").first()).toBeVisible();
  await expect(search).toBeFocused();
  await page.keyboard.type("X");
  await expect(search).toHaveValue("Board iteXm");
});

test("Filtered: only matches, no empty-column placeholders", async ({ fake, page }) => {
  fake.setBoard(boardOf(24));
  await ready(page, fake);
  await page.getByRole("textbox", { name: "Search items" }).fill("Board item 2");
  // "Board item 2" and "Board item 20".."24"
  if (!isMobile(page)) {
    await expect(page.locator(".px-fb-count")).toHaveText("6 of 24 items");
    await expect(page.getByRole("button", { name: "Clear filters" })).toBeVisible();
    await expect(page.locator(".px-card")).toHaveCount(6);
  }
  if (isMobile(page)) await showStatus(page, "planned"); // Board item 2
  await expect(page.locator(".px-card").first()).toBeVisible();
  for (const t of await page.locator(".px-card__title").allTextContents())
    expect(t).toMatch(/^Board item 2\d?$/);
  await expect(page.locator(".px-col__empty")).toHaveCount(0);
});

test("dark theme: board surfaces follow the color scheme", async ({ fake, page }) => {
  fake.setBoard(boardOf(24));
  await page.emulateMedia({ colorScheme: "light" });
  await ready(page, fake);
  const card = page.locator(".px-card").first();
  await expect(card).toBeVisible();
  const look = () =>
    card.evaluate((el) => [
      getComputedStyle(document.documentElement).getPropertyValue("--canvas").trim(),
      getComputedStyle(el).backgroundColor,
      getComputedStyle(el).color,
    ]);
  const light = await look();
  await page.emulateMedia({ colorScheme: "dark" });
  const dark = await look();
  for (let i = 0; i < light.length; i++) expect(dark[i]).not.toBe(light[i]);
});

test("mobile switcher opens on the status of the latest change", async ({ fake, page }) => {
  test.skip(!isMobile(page), "mobile switcher only");
  const b = boardOf(24);
  const qa = b.entries.find((e) => e.status === "qa");
  if (qa) qa.statusSince = Math.max(...b.entries.map((e) => e.statusSince)) + 1;
  fake.setBoard(b);
  await ready(page, fake);
  const s = latest(b);
  expect(s).toBe("qa");
  await expect(page.locator(".px-switch__name")).toHaveText(LABEL[s]);
  await expect(page.locator(".px-col")).toHaveAttribute("data-status", s);
});

test("mobile switcher: an empty first snapshot does not pin the initial status", async ({
  fake,
  page,
}) => {
  test.skip(!isMobile(page), "mobile switcher only");
  fake.setBoard({ entries: [], at: 0 });
  await ready(page, fake);
  await expect(page.getByText("No items yet")).toBeVisible();
  const b = boardOf(24);
  const qa = b.entries.find((e) => e.status === "qa");
  if (qa) qa.statusSince = Math.max(...b.entries.map((e) => e.statusSince)) + 1;
  fake.setBoard(b);
  fake.emit(event(b.entries[0].id));
  await expect(page.locator(".px-switch__name")).toHaveText(LABEL.qa);
});

test("no horizontal page scroll at 1440, 393 and 320", async ({ fake, page }) => {
  fake.setBoard(boardOf(24));
  await ready(page, fake);
  for (const width of isMobile(page) ? [393, 320] : [1440]) {
    await page.setViewportSize({ width, height: 852 });
    await expect(page.locator(".px-card").first()).toBeVisible();
    const [sw, iw] = await page.evaluate(() => [
      document.documentElement.scrollWidth,
      window.innerWidth,
    ]);
    expect(sw, `scrollWidth at ${width}`).toBeLessThanOrEqual(iw);
  }
});

test("entry chunk: item chunk only after board paint, once, from the idle prefetch", async ({
  fake,
  page,
}) => {
  fake.setBoard(boardOf(24));
  const chunk = /\/assets\/ItemPage-[^/]*\.js$/;
  const requested: string[] = [];
  page.on("request", (r) => {
    if (chunk.test(new URL(r.url()).pathname)) requested.push(r.url());
  });
  await ready(page, fake);
  const timing = () =>
    page.evaluate((src) => {
      const re = new RegExp(src);
      return {
        paint: performance.getEntriesByName("pernix:board-paint")[0]?.startTime ?? null,
        chunks: performance
          .getEntriesByType("resource")
          .filter((e) => re.test(new URL(e.name).pathname))
          .map((e) => e.startTime),
      };
    }, chunk.source);
  await expect.poll(async () => (await timing()).chunks.length, { timeout: 10_000 }).toBe(1);
  const t = await timing();
  expect(t.paint).not.toBeNull();
  expect(t.chunks[0]).toBeGreaterThanOrEqual(t.paint as number);
  expect(requested).toHaveLength(1);
});

test("liveness dot per state on agent cards; none for unknown (R4.1, DV11)", async ({
  fake,
  page,
}) => {
  const b = withLiveness(boardOf(24));
  fake.setBoard(b);
  await ready(page, fake);
  for (const state of LIVENESS) {
    const e = b.entries.find(
      (x) =>
        x.liveness === state &&
        typeof x.assignee === "object" &&
        (state === "unknown" || !["draft", "planned", "done", "abandoned"].includes(x.status)),
    );
    if (!e) throw new Error(`no open ${state} entry`);
    if (isMobile(page)) await showStatus(page, e.status);
    const card = col(page, e.status).locator(`.px-card[data-id="${e.id}"]`);
    await expect(card).toBeVisible();
    const dot = card.locator(".px-agent__dot");
    if (state === "unknown") {
      await expect(dot).toHaveCount(0);
      await expect(card.locator(".px-card__link")).not.toHaveAccessibleName(/unknown/);
    } else {
      await expect(dot).toHaveClass(`px-agent__dot px-agent__dot--${state}`);
      await expect(dot).toHaveCSS("width", "10px");
      await expect(card.locator(".px-card__link")).toHaveAccessibleName(
        new RegExp(`, ${state}(, .*)?, ${LABEL[e.status]}$`),
      );
    }
  }
});

const kinds = () => {
  const [logo, letter, human, none] = boardOf(4).entries;
  const entries: BoardEntry[] = [
    {
      ...logo,
      type: "task",
      status: "in-progress",
      flags: [],
      assignee: { agent: { handle: "claude-1", agent: "claude", model: "opus" } },
      startAgent: { state: "started", agent: "claude", model: "opus", effort: "medium" },
    },
    {
      ...letter,
      type: "spec",
      status: "in-progress",
      flags: [],
      assignee: { agent: { handle: "codex-1", agent: "codex", model: "gpt-5" } },
      startAgent: { state: "started", agent: "codex", model: "gpt-5", effort: "high" },
    },
    {
      ...human,
      type: "task",
      status: "in-progress",
      flags: [],
      assignee: "human",
      startAgent: undefined,
    },
    {
      ...none,
      type: "spec",
      status: "in-progress",
      flags: [],
      assignee: "none",
      startAgent: undefined,
    },
  ];
  return { ...boardOf(4), entries };
};

test("card name states each fact once; the agent and the pips add no text of their own", async ({
  fake,
  page,
}) => {
  const b = kinds();
  fake.setBoard(b);
  await ready(page, fake);
  const [logo, letter, human, none] = b.entries;
  const card = (id: string) => page.locator(`.px-card[data-id="${id}"]`);
  const all = "Requirements: Approved, Design: Approved, Test cases: Approved, Tasks: Approved";
  const mixed =
    "Requirements: Approved, Design: Waiting for approval, Test cases: Missing, Tasks: Missing";
  const want: [string, string, string, string | null][] = [
    [
      logo.id,
      `${logo.id}, Task, ${logo.title}, Opus, Claude, Effort medium, In Progress`,
      "Opus",
      null,
    ],
    [
      letter.id,
      `${letter.id}, Spec, ${letter.title}, GPT-5, Codex, Effort high, ${all}, In Progress`,
      "GPT-5",
      all,
    ],
    [human.id, `${human.id}, Task, ${human.title}, You, In Progress`, "You", null],
    [none.id, `${none.id}, Spec, ${none.title}, ${mixed}, In Progress`, "", mixed],
  ];
  for (const [id, name, visible, pips] of want) {
    if (isMobile(page)) await showStatus(page, "in-progress");
    await expect(card(id).locator(".px-card__link")).toHaveAccessibleName(name);
    if (visible) await expect(card(id).locator(".px-agent__name")).toHaveText(visible);
    else await expect(card(id).locator(".px-agent, .px-who")).toHaveCount(0);
    const p = card(id).locator(".px-pips");
    if (pips) await expect(p.locator(".px-pip")).toHaveCount(4);
    else await expect(p).toHaveCount(0);
  }
});

for (const scheme of ["light", "dark"] as const)
  test(`CSS-drawn avatar and pip letters show in forced colors at 200 % (${scheme})`, async ({
    fake,
    page,
  }) => {
    fake.setBoard(kinds());
    await page.emulateMedia({ colorScheme: scheme, forcedColors: "active" });
    await ready(page, fake);
    if (isMobile(page)) await showStatus(page, "in-progress");
    // Text-only 200 % (rem/em) and page zoom 200 % (the px type scale).
    await page.evaluate(() => {
      document.documentElement.style.fontSize = "200%";
      document.documentElement.style.setProperty("zoom", "2");
    });
    const letters = page.locator(".px-card [data-i]");
    // You Y, and R D C T on each of the two spec cards (codex has its logo, no letter).
    await expect(letters).toHaveCount(9);
    const shown = await letters.evaluateAll((els) =>
      els.map((el) => {
        const b = getComputedStyle(el, "::before");
        const r = el.getBoundingClientRect();
        // The pending-review dot sits outside the box by design, so the letter is measured, not the box's overflow.
        const ctx = document.createElement("canvas").getContext("2d");
        if (ctx) ctx.font = `${b.fontWeight} ${b.fontSize} ${b.fontFamily}`;
        const textWidth = ctx?.measureText(b.content.replace(/"/g, "")).width ?? 0;
        return {
          i: el.getAttribute("data-i"),
          content: b.content,
          display: b.display,
          visibility: b.visibility,
          ink: b.color !== getComputedStyle(el).backgroundColor,
          sized: parseFloat(b.fontSize) > 0 && r.width > 0 && r.height > 0,
          clipped: textWidth > el.clientWidth || el.scrollHeight > el.clientHeight,
        };
      }),
    );
    for (const s of shown) {
      expect(s).toMatchObject({ content: `"${s.i}"`, visibility: "visible", ink: true });
      expect(s).toMatchObject({ sized: true, clipped: false });
      expect(s.display).not.toBe("none");
    }
  });

const LONG_TITLE =
  "Long title in full, with the file name board-cards-design-report-with-no-spaces-v2-final.md inside it, to the end......";
const LONG_MODEL =
  "vendor/unknown-model-with-a-very-long-name-experimental-preview-2026-12-19-build";
const SIX_FLAGS: Flag[] = [
  { kind: "tampered", reason: "dispatch-lost", raisedAt: 1_795_000_000_000 },
  { kind: "attention", reason: "dispatch-lost", raisedAt: 1_795_000_000_000 },
  { kind: "waiting-human", reason: { "doc-approval": "design" }, raisedAt: 1_795_000_000_000 },
  { kind: "waiting-foreman", reason: "capacity", raisedAt: 1_795_000_000_000 },
  { kind: "blocked", reason: "capacity", raisedAt: 1_795_000_000_000 },
  { kind: "paused", reason: "paused", raisedAt: 1_795_000_000_000 },
];

// IT4 (R1.7)
test("long title, long names, all flags and all icons fit the card", async ({
  fake,
  page,
  isMobile,
}) => {
  const b = boardOf(1);
  const id = "it_0000000042";
  fake.setBoard({
    ...b,
    entries: [
      {
        ...b.entries[0],
        id,
        type: "spec",
        title: LONG_TITLE,
        status: "planned",
        flags: SIX_FLAGS,
        category: "feature",
        priority: "urgent",
        size: "large",
        gates: ["pending-review", "approved", "changes-requested", "draft"],
        skips: [],
        startAgent: { state: "planned", agent: "openrouter", model: LONG_MODEL, effort: "max" },
      },
    ],
  });
  await ready(page, fake);
  if (isMobile) await showStatus(page, "planned");
  const card = page.locator(`.px-card[data-id="${id}"]`);
  await expect(card.locator(".px-flag")).toHaveCount(6);
  const measure = () =>
    card.evaluate((c) => {
      const r = c.getBoundingClientRect();
      const parts = [
        ...c.querySelectorAll<HTMLElement>(
          ".px-card__id, .px-card__top > .px-glyph, .px-card__icons > .px-glyph, .px-card__title, .px-card__flags > *, .px-card__agent > *, .px-pips",
        ),
      ];
      const box = (el: Element) => el.getBoundingClientRect();
      const outside = parts.filter((el) => {
        const x = box(el);
        return (
          x.left < r.left - 0.5 ||
          x.right > r.right + 0.5 ||
          x.top < r.top - 0.5 ||
          x.bottom > r.bottom + 0.5
        );
      });
      const overlap = parts.flatMap((a, i) =>
        parts
          .slice(i + 1)
          .filter((c2) => {
            const x = box(a);
            const y = box(c2);
            return (
              x.left < y.right - 0.5 &&
              y.left < x.right - 0.5 &&
              x.top < y.bottom - 0.5 &&
              y.top < x.bottom - 0.5
            );
          })
          .map((c2) => `${a.className} / ${c2.className}`),
      );
      const idRange = document.createRange();
      idRange.selectNodeContents(c.querySelector(".px-card__id") as Element);
      return {
        parts: parts.length,
        outside: outside.map((el) => el.className),
        overlap,
        fits: c.scrollWidth <= c.clientWidth,
        idLines: idRange.getClientRects().length,
      };
    });
  for (const width of [200, 256, 358]) {
    await card.evaluate((el, w) => {
      (el as HTMLElement).style.width = `${w}px`;
    }, width);
    expect(await measure(), `width ${width}`).toMatchObject({
      outside: [],
      overlap: [],
      fits: true,
      idLines: 1,
    });
  }
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "200%";
    document.documentElement.style.setProperty("zoom", "2");
  });
  await card.evaluate((el) => {
    (el as HTMLElement).style.width = "358px";
  });
  const at200 = await measure();
  expect(at200).toMatchObject({ outside: [], overlap: [], fits: true, idLines: 1 });
  expect(at200.parts).toBeGreaterThan(10);
});

test("item dialog: 90% of the window up to 1440 px, Details right of every tab, open thread and doc readable", async ({
  fake,
  page,
}) => {
  test.skip(isMobile(page), "desktop dialog layout");
  const id = "it_d1a1000001";
  const empty = "it_d1a1000002";
  fake.setItem(itemFor("in-progress", { id, threads: [thread()] }));
  fake.setItem(itemFor("in-progress", { id: empty, threads: [] }));
  fake.setItem(spec);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  // Address, the part that shows the tab is ready, whether it is an open thread or doc.
  const tabs: [string, string, boolean][] = [
    [`item=${id}`, ".px-item__main", false],
    [`item=${id}&tab=threads&thread=th_0000000001`, ".px-threads__open .px-thread", true],
    [`item=${empty}&tab=threads`, ".px-threads", false],
    [`item=${empty}&tab=reports`, ".px-reports", false],
    [`item=${SPEC}&tab=docs`, ".px-docs__body", true],
  ];
  for (const width of [640, 1280, 1440, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    // A wide main column shows list and thread side by side: the thread gets 400 px; 240 px at 640.
    const need = width < 900 ? 240 : 400;
    for (const [q, part, open] of tabs) {
      await page.goto(`/board?${q}`);
      await expect(page.locator(`.px-item-dlg ${part}`).first()).toBeVisible();
      const layout = () =>
        page.evaluate(
          ([part, min]) => {
            const r = (s: string) =>
              (document.querySelector(s) as HTMLElement).getBoundingClientRect();
            const main = r(".px-item-dlg .px-item__main");
            const side = r(".px-item-dlg .px-item__side");
            return {
              dialog: Math.round(r('[role="dialog"]').width),
              right: side.left >= main.right,
              top: side.top === main.top,
              readable: r(`.px-item-dlg ${part}`).width >= min,
            };
          },
          [part, open ? need : 0] as const,
        );
      await expect.poll(layout, { message: `${width} ${q}` }).toEqual({
        dialog: Math.min(1440, Math.round(width * 0.9)),
        right: true,
        top: true,
        readable: true,
      });
    }
  }
});

test("item dialog animates open and closed, and not at all with reduced motion", async ({
  fake,
  page,
}) => {
  test.skip(isMobile(page), "desktop dialog");
  const id = "it_d1a1000001";
  fake.setItem(itemFor("in-progress", { id }));
  const dialog = page.getByRole("dialog");
  const anim = () => dialog.evaluate((el) => getComputedStyle(el).animationName);
  await ready(page, fake, `/board?item=${id}`);
  expect(await anim()).toBe("px-dialog-in");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(page).not.toHaveURL(/[?&]item=/);

  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(`/board?item=${id}`);
  await expect(dialog).toBeVisible();
  expect(await anim()).toBe("none");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
});

test("item dialog with unsent text: Keep editing leaves it shown and Escape asks again", async ({
  fake,
  page,
}) => {
  test.skip(isMobile(page), "desktop dialog");
  const id = "it_d1a1000001";
  fake.setItem(itemFor("in-progress", { id, threads: [thread()] }));
  await ready(page, fake, `/board?item=${id}&tab=threads&thread=th_0000000001`);
  const reply = page.getByLabel("Reply", { exact: true });
  await reply.click();
  await reply.pressSequentially("Unsent");
  const discard = page.getByRole("dialog", { name: "Discard changes?" });
  await page.keyboard.press("Escape");
  await discard.getByRole("button", { name: "Keep editing" }).click();
  await expect(discard).toHaveCount(0);
  // toBeVisible ignores opacity: read the item dialog's own and its scrim's.
  const shown = () =>
    page
      .locator(".px-scrim:has(.px-item-dlg)")
      .evaluate((s) =>
        [s, s.querySelector(".px-dialog") as Element].map((el) => getComputedStyle(el).opacity),
      );
  await expect.poll(shown).toEqual(["1", "1"]);
  await page.keyboard.press("Escape");
  await expect(discard).toBeVisible();
  await expect(page).toHaveURL(/[?&]item=/);
});
