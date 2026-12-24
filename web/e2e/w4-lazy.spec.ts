import type { Locator, Page } from "@playwright/test";
import { settled } from "./clock";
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

const ID = "it_0123456789";
const chunk = (name: string) => new RegExp(`/assets/${name}-[^/]+\\.js$`);
const PAGES = [
  {
    path: "/needs-you",
    nav: /^Needs you/,
    h1: "Needs you",
    title: "Needs you",
    chunk: chunk("NeedsPage"),
  },
  {
    path: "/projects",
    nav: /^Projects/,
    h1: "Project",
    title: "Projects",
    chunk: chunk("ProjectPage"),
  },
  {
    path: "/system",
    nav: /^System/,
    h1: "System",
    title: "pernixd",
    chunk: chunk("SystemPage"),
  },
];

function loads(page: Page, re: RegExp): string[] {
  const seen: string[] = [];
  page.on("request", (r) => re.test(new URL(r.url()).pathname) && seen.push(r.url()));
  return seen;
}

async function signIn(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
}

for (const p of PAGES) {
  test(`${p.path}: a failed chunk shows Can't load this page; Retry renders it`, async ({
    fake,
    page,
  }) => {
    const seen = loads(page, p.chunk);
    await page.route(p.chunk, (r) => r.abort());
    await signIn(page, fake);
    await page.goto(p.path);
    await expect(
      page.getByRole("heading", { level: 1, name: "Can't load this page" }),
    ).toBeAttached();
    const failed = seen.length;
    await page.unroute(p.chunk);
    await page.getByRole("button", { name: "Retry" }).click();
    await expect(page.locator("main h1")).toHaveText(p.title);
    await expect(page.locator("main h1")).not.toHaveClass(/px-sr-only/);
    expect(seen.length, "Retry fetches the chunk again").toBe(failed + 1);
  });

  test(`${p.path}: a held chunk shows the skeleton with the page title`, async ({ fake, page }) => {
    let open = () => {};
    const gate = new Promise<void>((ok) => (open = ok));
    await page.route(p.chunk, async (r) => {
      await gate;
      await r.continue();
    });
    await signIn(page, fake);
    await page.goto(p.path);
    const skeleton = page.locator('main [aria-busy="true"]');
    await expect(
      skeleton.getByRole("heading", { level: 1, name: p.h1, exact: true }),
    ).toBeAttached();
    open();
    await expect(skeleton).toHaveCount(0);
    await expect(page.locator("main h1")).toHaveText(p.title);
  });

  const GESTURES: [string, (l: Locator) => Promise<void>][] = [
    ["focus", (l) => l.focus()],
    ["pointerenter", (l) => l.hover()],
  ];
  for (const [g, act] of GESTURES)
    test(`${g} on the ${p.h1} nav link prefetches its chunk once`, async ({
      fake,
      page,
      isMobile,
    }) => {
      test.skip(isMobile && g === "pointerenter", "no hover on touch");
      const seen = loads(page, p.chunk);
      await signIn(page, fake);
      await page.goto("/board");
      await expect(page.locator(".px-conn--connected")).toBeVisible();
      expect(seen).toEqual([]);
      const link = page
        .getByRole("navigation", { name: "Main" })
        .getByRole("link", { name: p.nav });
      await act(link);
      await expect.poll(() => seen.length).toBe(1);
      await link.blur();
      await act(link);
      await settled(page, fake);
      expect(seen).toHaveLength(1);
    });
}

test("Assignments panel: a failed chunk shows its error; Retry renders the panel", async ({
  fake,
  page,
  isMobile,
}) => {
  const re = chunk("AssignTab");
  const seen = loads(page, re);
  await page.route(re, (r) => r.abort());
  await signIn(page, fake);
  await page.goto(isMobile ? `/items/${ID}` : `/items/${ID}/assignments`);
  await expect(page.locator("main h1")).toHaveText(`Fixture ${ID}`);
  await expect(
    page.getByText(isMobile ? "Can't load assignments" : "Can't load this tab"),
  ).toBeVisible();
  const failed = seen.length;
  await page.unroute(re);
  await page.getByRole("button", { name: "Retry" }).click();
  await expect(page.getByRole("region", { name: "Assignments" })).toBeVisible();
  expect(seen.length).toBe(failed + 1);
});
