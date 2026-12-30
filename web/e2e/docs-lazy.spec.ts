import type { Locator, Page } from "@playwright/test";
import { AT, capped, merging, SPEC } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { entry, openMenu } from "./menu";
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
      "console errors, page errors or CSP violations",
    ).toEqual([]);
  },
});

const ITEM = `/items/${SPEC}`;
const chunk = (name: string) => new RegExp(`/assets/${name}-[^/]+\\.js$`);

function loads(page: Page, re: RegExp): string[] {
  const seen: string[] = [];
  page.on("request", (r) => re.test(new URL(r.url()).pathname) && seen.push(r.url()));
  return seen;
}

async function signIn(page: Page, fake: Fake, path: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

const PARTS: {
  name: string;
  chunk: RegExp;
  path: string;
  failed: string;
  shown(page: Page): Locator;
}[] = [
  {
    name: "Docs",
    chunk: chunk("DocsTab"),
    path: `${ITEM}/docs`,
    failed: "Can't load this tab",
    shown: (page) => page.locator(".px-docs__body h1"),
  },
  {
    name: "Reports",
    chunk: chunk("ReportsTab"),
    path: `${ITEM}/reports`,
    failed: "Can't load this tab",
    shown: (page) => page.getByRole("region", { name: "Code Review", exact: true }),
  },
  {
    name: "annotation",
    chunk: chunk("AnnotateView"),
    path: `${ITEM}/attachments/${AT.design}`,
    failed: "Can't load this tab",
    shown: (page) => page.locator(".px-annotate__row").first(),
  },
  {
    name: "stages",
    chunk: chunk("stages"),
    path: ITEM,
    failed: "Can't load this card",
    shown: (page) => page.getByRole("heading", { name: "Spec docs", exact: true }),
  },
];

for (const p of PARTS) {
  test(`a held ${p.name} chunk shows the skeleton, then the content`, async ({ fake, page }) => {
    let release = () => {};
    const gate = new Promise<void>((ok) => (release = ok));
    await page.route(p.chunk, async (r) => {
      await gate;
      await r.continue();
    });
    await signIn(page, fake, p.path);
    await expect(page.locator("main h1")).toHaveText("Spec fixture");
    await expect(page.locator('.px-item__main .px-panel[aria-busy="true"]').first()).toBeVisible();
    await expect(p.shown(page)).toHaveCount(0);
    release();
    await expect(p.shown(page)).toBeVisible();
    await expect(page.locator('.px-item__main .px-panel[aria-busy="true"]')).toHaveCount(0);
  });

  test(`an aborted ${p.name} chunk shows ${p.failed}; Retry renders it`, async ({ fake, page }) => {
    const seen = loads(page, p.chunk);
    await page.route(p.chunk, (r) => r.abort());
    await signIn(page, fake, p.path);
    const err = page.getByRole("heading", { name: p.failed });
    await expect(err).toBeVisible();
    await expect(p.shown(page)).toHaveCount(0);
    const failed = seen.length;
    await page.unroute(p.chunk);
    await page.getByRole("button", { name: "Retry" }).click();
    await expect(p.shown(page)).toBeVisible();
    await expect(err).toHaveCount(0);
    expect(seen.length, "Retry fetches the chunk again").toBe(failed + 1);
  });
}

const GESTURES = {
  pointerover: (l: Locator) => l.hover(),
  focus: (l: Locator) => l.focus(),
};

for (const [tab, name] of [
  ["Docs", "DocsTab"],
  ["Reports", "ReportsTab"],
] as const)
  for (const [g, act] of Object.entries(GESTURES))
    test(`${g} on the ${tab} tab starts exactly one chunk fetch`, async ({ fake, page }) => {
      const seen = loads(page, chunk(name));
      await signIn(page, fake, ITEM);
      await expect(page.locator("main h1")).toHaveText("Spec fixture");
      const link = page
        .getByRole("navigation", { name: "Item" })
        .getByRole("link", { name: new RegExp(`^${tab}`) });
      expect(seen).toEqual([]);
      await act(link);
      await expect.poll(() => seen.length).toBe(1);
      await page.mouse.move(0, 0);
      await link.blur();
      await link.hover();
      await link.focus();
      await link.click();
      await expect(page).toHaveURL(new RegExp(`/${tab.toLowerCase()}$`));
      await expect(page.locator(`main section[aria-label="${tab}"]`)).toBeVisible();
      expect(seen).toHaveLength(1);
    });

const headerButton = (page: Page, name: string) =>
  page.locator(".px-ihead__actions button", { hasText: new RegExp(`^${name}$`) });

test.describe("gesture chunks", () => {
  test("Approvals loads only on a gesture at its trigger", async ({ fake, page }) => {
    const seen = loads(page, chunk("approvals"));
    await signIn(page, fake, ITEM);
    const trigger = page
      .locator(".px-kv")
      .filter({ has: page.locator("dt", { hasText: /^Auto Approve$/ }) })
      .getByRole("button", { name: "None", exact: true });
    await expect(page.getByRole("heading", { name: "Spec docs", exact: true })).toBeVisible();
    await expect(trigger).toBeVisible();
    expect(seen).toEqual([]);
    await trigger.focus();
    await expect.poll(() => seen.length).toBe(1);
  });

  test("Approve confirmation loads only on a gesture; abort shows Couldn't open., Retry opens it", async ({
    fake,
    page,
  }) => {
    const re = chunk("ConfirmDialog");
    const seen = loads(page, re);
    await page.route(re, (r) => r.abort());
    await signIn(page, fake, `${ITEM}/docs?doc=design`);
    await expect(page.locator(".px-docs__body h1")).toHaveText("design.md");
    expect(seen).toEqual([]);
    await page.getByRole("button", { name: "Approve", exact: true }).click();
    const alert = page.getByRole("alert").filter({ hasText: "Couldn't open." });
    await expect(alert).toBeVisible();
    const confirm = page.getByRole("dialog", { name: "Approve design?" });
    await expect(confirm).toHaveCount(0);
    expect(fake.commands()).toEqual([]);
    await page.unroute(re);
    await alert.getByRole("button", { name: "Retry" }).click();
    await expect(confirm).toBeVisible();
    await expect(alert).toHaveCount(0);
    expect(fake.commands()).toEqual([]);
  });

  for (const [label, v, title] of [
    ["Approve merge", merging, "Approve merge?"],
    ["Override", capped(), "Override the round cap?"],
  ] as const)
    test(`${label} confirmation loads only on a gesture; abort shows Can't load this dialog, Retry opens it`, async ({
      fake,
      page,
    }) => {
      fake.setItem(v);
      const re = chunk("confirm");
      const seen = loads(page, re);
      await page.route(re, (r) => r.abort());
      await signIn(page, fake, `/items/${v.id}`);
      if (label === "Override") await openMenu(page);
      const button = label === "Override" ? entry(page, label) : headerButton(page, label);
      await expect(button).toBeVisible();
      expect(seen).toEqual([]);
      await button.click();
      const alert = page.getByRole("alert").filter({ hasText: "Can't load this dialog" });
      await expect(alert).toBeVisible();
      await expect(page.getByRole("dialog")).toHaveCount(0);
      await page.unroute(re);
      await alert.getByRole("button", { name: "Retry" }).click();
      await expect(page.getByRole("dialog")).toContainText(title);
      await expect(alert).toHaveCount(0);
      expect(fake.commands()).toEqual([]);
    });

  test("NoteEditor loads only once a Selection bar shows", async ({ fake, page }) => {
    const seen = loads(page, chunk("NoteEditor"));
    await signIn(page, fake, `${ITEM}/attachments/${AT.design}`);
    await expect(page.locator(".px-annotate__row")).toHaveCount(4);
    await expect(page.locator(".px-note")).toHaveCount(2);
    expect(seen).toEqual([]);
    await page.getByRole("button", { name: "Line 3", exact: true }).click();
    await expect(page.getByRole("button", { name: /^Add note on / })).toBeVisible();
    await expect.poll(() => seen.length).toBe(1);
  });
});
