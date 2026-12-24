import type { Locator, Page } from "@playwright/test";
import type { SystemStatus } from "../src/api";
import {
  boardOf,
  MD_ALL,
  MD_ALL_HTML,
  mdAll,
  mdAllCharter,
  PROJECT_KEY,
  projectRow,
  projectView,
  systemProjects,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

// Aligned table cells carry the daemon's style attribute, which the CSP blocks (markdown.css applies it).
const INLINE_STYLE = /style-src-attr|^Applying inline style violates/;
const test = shared.extend({
  page: async ({ context }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => !INLINE_STYLE.test(e)),
      "console errors",
    ).toEqual([]);
  },
});

const sys = {
  ...systemProjects,
  repos: [
    { ...systemProjects.repos[2], repo: "repo-s1", name: "repo-s1", project: projectRow.name },
  ],
  projects: [...systemProjects.projects, projectRow],
} satisfies SystemStatus;

const POST = mdAll.threads[0].id;
/** R3.3: the same daemon html in Docs, a thread post and the project charter. */
const PAGES = [
  ["docs", `/items/${MD_ALL}/docs?doc=design`, ".px-docs__body .px-md"],
  ["post", `/items/${MD_ALL}/threads?thread=${POST}`, ".px-post .px-md"],
  ["charter", `/projects/${PROJECT_KEY}`, ".px-proj__charter.px-md"],
] as const;

async function signIn(page: Page, fake: Fake) {
  fake.setItem(mdAll);
  fake.setBoard(boardOf(4));
  fake.setSystem(sys);
  fake.setProject(projectRow.name, projectView({ charter: mdAllCharter }));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
}

const styles = (md: Locator) =>
  md.evaluate((root) => {
    const css = (e: Element | null | undefined) => {
      if (!e) throw new Error("missing element");
      return getComputedStyle(e);
    };
    const li = (text: string) =>
      [...root.querySelectorAll("li")].find((l) => l.firstChild?.textContent?.trim() === text);
    const list = (text: string) => css(li(text)?.parentElement).listStyleType;
    const pre = css(root.querySelector("pre"));
    return {
      ul: [list("disc level one"), list("circle level two"), list("square level three")],
      ol: [
        list("decimal level one"),
        list("lower-alpha level two"),
        list("lower-roman level three"),
      ],
      task: css(root.querySelector("li:has(> input[type=checkbox])")).listStyleType,
      th: css(root.querySelector("th")).backgroundColor,
      thCentre: css(root.querySelectorAll("th")[1]).textAlign,
      pre: [pre.whiteSpace, pre.overflowX, pre.backgroundColor],
      preCode: css(root.querySelector("pre code")).backgroundColor,
      code: css(root.querySelector("p > code")).backgroundColor,
      img: css(root.querySelector("img")).maxWidth,
      h1h4: [css(root.querySelector("h1")).fontSize, css(root.querySelector("h4")).fontSize],
    };
  });

const fits = (page: Page) =>
  page.evaluate(() => {
    const h = document.documentElement;
    return { scroll: h.scrollWidth, client: h.clientWidth };
  });

test("markdown fixture: R3.2 styles, same in Docs, post and charter, no page overflow (R3.3, R3.7)", async ({
  fake,
  page,
}) => {
  await signIn(page, fake);
  const seen: Record<string, unknown> = {};
  for (const width of [375, 1280]) {
    await page.setViewportSize({ width, height: 800 });
    for (const [name, path, sel] of PAGES) {
      await page.goto(path);
      const md = page.locator(sel, { hasText: "lower-roman level three" });
      await expect(md).toHaveCount(1);
      const s = await styles(md);
      expect(s.ul, name).toEqual(["disc", "circle", "square"]);
      expect(s.ol, name).toEqual(["decimal", "lower-alpha", "lower-roman"]);
      expect(s.task, name).toBe("none");
      expect(s.th, name).not.toBe("rgba(0, 0, 0, 0)");
      expect(s.thCentre, name).toBe("center");
      expect(s.pre.slice(0, 2), name).toEqual(["pre", "auto"]);
      expect(s.preCode, name).toBe("rgba(0, 0, 0, 0)");
      expect(s.code, name).toBe(s.pre[2]);
      expect(s.img, name).toBe("100%");
      expect(s.h1h4, name).toEqual(["22px", "15px"]);
      seen[name] ??= s;
      expect(s, `${name} matches docs`).toEqual(seen.docs);
      const f = await fits(page);
      expect(f.scroll, `${name} at ${width} px`).toBeLessThanOrEqual(f.client);
    }
  }
  // At 375 px the table keeps display: table and scrolls inside its focusable wrapper (R3.7).
  await page.setViewportSize({ width: 375, height: 800 });
  await page.goto(PAGES[0][1]);
  const wrap = page.locator(".px-docs__body .px-md .px-md__table");
  await expect(wrap).toHaveCount(1);
  await expect(wrap).toHaveAttribute("role", "region");
  await expect(wrap).toHaveAttribute("aria-label", "Table, scrolls sideways");
  expect(await wrap.locator("> table").evaluate((t) => getComputedStyle(t).display)).toBe("table");
  expect(await wrap.evaluate((w) => w.scrollWidth > w.clientWidth)).toBe(true);
  await wrap.focus();
  await expect(wrap).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => wrap.evaluate((w) => w.scrollLeft)).toBeGreaterThan(0);
  const f = await fits(page);
  expect(f.scroll).toBeLessThanOrEqual(f.client);
});

test("an agent's [text](url) is a clickable link in a thread post and the item description", async ({
  fake,
  page,
}) => {
  await signIn(page, fake);
  fake.setItem({
    ...mdAll,
    description: mdAll.threads[0].posts[0].body,
    descriptionHtml: MD_ALL_HTML,
  });
  for (const [path, scope] of [
    [`/items/${MD_ALL}/threads?thread=${POST}`, ".px-post .px-md"],
    [`/items/${MD_ALL}`, ".px-dnotes__text"],
  ] as const) {
    await page.goto(path);
    const link = page.locator(scope).getByRole("link", { name: "fixture guide" });
    await expect(link, path).toHaveAttribute("href", "https://example.test/doc");
  }
});
