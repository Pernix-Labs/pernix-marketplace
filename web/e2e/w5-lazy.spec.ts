import type { Locator, Page } from "@playwright/test";
import { settled } from "./clock";
import { boardOf, dagCapped, PROJECT_KEY, prGranted, SYS_NOW, systemSample } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

// An aborted chunk logs one resource error per load attempt.
const ABORTED = "Failed to load resource: net::ERR_FAILED";
const test = shared.extend({
  page: async ({ context }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => e !== ABORTED),
      "console errors",
    ).toEqual([]);
  },
});

const chunk = (name: string) => new RegExp(`/assets/${name}-[^/]+\\.js$`);
const CHUNKS = {
  editor: chunk("CharterEditor"),
  dialogs: chunk("dialogs"),
  confirm: chunk("ConfirmDialog"),
  history: chunk("History"),
  item: chunk("confirm"),
};
type Chunk = keyof typeof CHUNKS;

function loads(page: Page, re: RegExp): string[] {
  const seen: string[] = [];
  page.on("request", (r) => re.test(new URL(r.url()).pathname) && seen.push(r.url()));
  return seen;
}

async function signIn(page: Page, fake: Fake, path: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

async function project(page: Page, fake: Fake, tab?: string) {
  fake.setBoard(boardOf(4));
  fake.setSystem(systemSample);
  await page.clock.setFixedTime(SYS_NOW);
  await signIn(page, fake, `/projects/${PROJECT_KEY}${tab ? `?t=${tab}` : ""}`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await expect(page.locator(".px-proj__meta").first()).toBeVisible();
}

const region = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const historyButton = (page: Page, isMobile: boolean) =>
  isMobile
    ? page.getByRole("navigation", { name: "Project data" }).getByRole("link", { name: /^History/ })
    : page.getByRole("button", { name: "History", exact: true });

type Gesture = {
  name: string;
  chunk: Chunk;
  failed: string;
  open: (page: Page, fake: Fake, isMobile: boolean) => Promise<Locator>;
  shown: (page: Page) => Locator;
};
const GESTURES: Gesture[] = [
  {
    name: "Edit charter",
    chunk: "editor",
    failed: "Can't load this dialog",
    open: async (page, fake) => {
      await project(page, fake);
      return region(page, "Charter").getByRole("button", { name: "Edit charter" });
    },
    shown: (page) => region(page, "Charter").getByRole("textbox", { name: "Charter" }),
  },
  {
    name: "Add ruling",
    chunk: "dialogs",
    failed: "Can't load this dialog",
    open: async (page, fake) => {
      await project(page, fake, "rulings");
      return page.getByRole("button", { name: "Add ruling" });
    },
    shown: (page) => page.getByRole("dialog", { name: "Add a standing ruling" }),
  },
  {
    name: "Retire",
    chunk: "confirm",
    failed: "Can't load this dialog",
    open: async (page, fake) => {
      await project(page, fake, "rulings");
      return region(page, "Standing rulings")
        .locator("li")
        .filter({ hasText: "Ruling 1" })
        .getByRole("button", { name: "Retire" });
    },
    shown: (page) => page.getByRole("dialog", { name: "Retire this ruling?" }),
  },
  {
    name: "History",
    chunk: "history",
    failed: "Can't load history",
    open: async (page, fake, isMobile) => {
      await project(page, fake);
      return historyButton(page, isMobile);
    },
    shown: (page) => region(page, "History").locator(".px-proj__event").first(),
  },
  {
    name: "Override",
    chunk: "item",
    failed: "Can't load this dialog",
    open: async (page, fake) => {
      await signIn(page, fake, `/items/${dagCapped.id}`);
      return page.locator(".px-ihead__actions button", { hasText: /^Override$/ });
    },
    shown: (page) => page.getByRole("dialog").filter({ hasText: "Override the DAG cap?" }),
  },
  {
    name: "Take back",
    chunk: "item",
    failed: "Can't load this dialog",
    open: async (page, fake) => {
      await signIn(page, fake, `/items/${prGranted.id}`);
      return page.locator(".px-ihead__actions button", {
        hasText: /^Take back merge approval$/,
      });
    },
    shown: (page) => page.getByRole("dialog").filter({ hasText: "Take back merge approval?" }),
  },
];

test("/projects/:key fetches no editor, dialogs, confirm or history chunk until the gesture", async ({
  fake,
  page,
  isMobile,
}) => {
  const seen = Object.fromEntries(
    Object.entries(CHUNKS).map(([k, re]) => [k, loads(page, re)]),
  ) as Record<Chunk, string[]>;
  const none = { editor: [], dialogs: [], confirm: [], history: [], item: [] };
  await project(page, fake);
  await settled(page, fake);
  expect(seen).toEqual(none);
  for (const g of GESTURES.filter((x) => x.chunk !== "item")) {
    const button = await g.open(page, fake, isMobile);
    await expect(button).toBeVisible();
    expect(seen[g.chunk], `${g.name} chunk before the gesture`).toEqual([]);
    await button.click();
    await expect(g.shown(page)).toBeVisible();
    expect(seen[g.chunk], `${g.name} chunk after the gesture`).toHaveLength(1);
  }
  expect(seen.item).toEqual([]);
});

for (const g of GESTURES.filter((x) => x.chunk === "item"))
  test(`item page fetches no confirm chunk until ${g.name}`, async ({ fake, page, isMobile }) => {
    const seen = loads(page, CHUNKS.item);
    const button = await g.open(page, fake, isMobile);
    await expect(button).toBeVisible();
    await settled(page, fake);
    expect(seen).toEqual([]);
    await button.click();
    await expect(g.shown(page)).toBeVisible();
    expect(seen).toHaveLength(1);
  });

for (const g of GESTURES)
  test(`${g.name}: a failed chunk shows ${g.failed}; Retry opens it`, async ({
    fake,
    page,
    isMobile,
  }) => {
    const re = CHUNKS[g.chunk];
    const seen = loads(page, re);
    await page.route(re, (r) => r.abort());
    const button = await g.open(page, fake, isMobile);
    await button.click();
    const alert = page.getByRole("alert").filter({ hasText: g.failed });
    await expect(alert).toBeVisible();
    await expect(g.shown(page)).toHaveCount(0);
    const failed = seen.length;
    await page.unroute(re);
    await alert.getByRole("button", { name: "Retry" }).click();
    await expect(g.shown(page)).toBeVisible();
    await expect(alert).toHaveCount(0);
    expect(seen.length, "Retry fetches the chunk again").toBe(failed + 1);
  });
