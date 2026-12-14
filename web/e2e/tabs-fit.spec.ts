import type { Page } from "@playwright/test";
import { assignment, SPEC, spec, thread } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const ITEM = `/items/${SPEC}`;
const many = {
  ...spec,
  threads: Array.from({ length: 12 }, (_, i) => thread({ id: `th_00000000${String(i + 10)}` })),
  assignments: Array.from({ length: 12 }, (_, i) =>
    assignment({ dispatch: `ctx_00000000000${i % 10}${String(i)}` }),
  ),
};

async function open(page: Page, fake: Fake, path: string) {
  fake.setItem(many);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

for (const width of [640, 660]) {
  test(`item tabs at ${width} px: the bar scrolls inside itself, the page does not`, async ({
    fake,
    page,
    isMobile,
  }) => {
    test.skip(isMobile, "desktop tab bar (the touch bar always scrolled)");
    await page.setViewportSize({ width, height: 900 });
    await open(page, fake, `${ITEM}/docs?doc=design`);
    const nav = page.getByRole("navigation", { name: "Item" });
    await expect(nav.getByRole("link", { name: /^Threads 12$/ })).toBeVisible();
    await expect(nav.getByRole("link", { name: /^Assignments 12$/ })).toBeVisible();

    const doc = await page.evaluate(() => ({
      sw: document.documentElement.scrollWidth,
      cw: document.documentElement.clientWidth,
    }));
    expect(doc.sw, "page scrolls sideways").toBeLessThanOrEqual(doc.cw);

    const bar = await nav.evaluate((el) => {
      const s = getComputedStyle(el);
      return { sh: el.scrollHeight, ch: el.clientHeight, ox: s.overflowX, oy: s.overflowY };
    });
    expect(bar.sh, "bar scrolls vertically").toBeLessThanOrEqual(bar.ch);
    expect(bar.oy).not.toBe("auto");
    expect(["auto", "scroll"]).toContain(bar.ox);

    const navBox = await nav.boundingBox();
    const active = await nav.locator('a.px-tabs__tab[aria-current="page"]').boundingBox();
    expect(navBox && active && active.y + active.height <= navBox.y + navBox.height).toBe(true);

    await nav.evaluate((el) => {
      el.scrollLeft = el.scrollWidth;
    });
    const last = await nav.getByRole("link", { name: /^Assignments 12$/ }).boundingBox();
    expect(navBox && last && last.x + last.width <= navBox.x + navBox.width + 0.5).toBe(true);

    const docsTab = nav.getByRole("link", { name: "Docs", exact: true });
    await docsTab.focus();
    const ring = await docsTab.boundingBox();
    expect(navBox && ring).toBeTruthy();
    expect(
      navBox && ring && ring.y >= navBox.y && ring.y + ring.height <= navBox.y + navBox.height,
    ).toBe(true);
    const pip = await nav.locator(".px-tabs__pip").last().boundingBox();
    await nav.locator(".px-tabs__pip").last().focus();
    const focused = await nav.locator(".px-tabs__pip").last().boundingBox();
    expect(navBox && focused).toBeTruthy();
    expect(
      navBox && focused && focused.x + focused.width + 3 <= navBox.x + navBox.width + 0.5,
    ).toBe(true);
    expect(
      navBox &&
        focused &&
        focused.y - 3 >= navBox.y &&
        focused.y + focused.height + 3 <= navBox.y + navBox.height,
    ).toBe(true);
  });
}
