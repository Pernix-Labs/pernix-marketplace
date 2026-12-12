import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import { AT, boardOf, MD_ALL, mdAll, post, thread } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const fence = (from: number, src: string) => {
  const lines = src.split("\n").map((l, i) => {
    const n = from + i + 1;
    return `<span data-sl="${n}-${n}">${esc(l)}</span>\n`;
  });
  return `<div data-l="${from}-${from + lines.length + 1}">\n<pre><code class="language-mermaid">${lines.join("")}</code></pre>\n</div>\n`;
};
const WIDE = `flowchart LR\n  ${Array.from({ length: 14 }, (_, i) => `N${i}[Step number ${i}]`).join(" --> ")}`;
const BAD = "flowchart LR\n  A[Browser --> ((";
const AFTER = '<div data-l="20-20">\n<p>After the diagrams.</p>\n</div>\n';
const DOC = `${fence(1, WIDE)}${fence(6, "sequenceDiagram\n  A->>B: hello\n  B-->>A: ok")}${fence(12, BAD)}${AFTER}`;

async function open(page: Page, fake: Fake, path: string, html = DOC) {
  fake.setItem({ ...mdAll, notes: [] });
  fake.setRendered(MD_ALL, AT.design, { html, lines: 20 });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}
const DOCS = `/items/${MD_ALL}/docs?doc=design`;
const diagrams = (page: Page) => page.getByRole("region", { name: "Diagram, scrolls sideways" });
const sideways = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

test("docs: valid blocks are diagrams, an invalid one stays a code block, the rest renders", async ({
  fake,
  page,
}) => {
  await open(page, fake, DOCS);
  const md = page.locator(".px-docs__body .px-md");
  await expect(diagrams(page)).toHaveCount(2);
  await expect(diagrams(page).first().locator("g.node")).toHaveCount(14);
  await expect(md.locator("pre")).toHaveCount(1);
  await expect(md.locator("pre")).toHaveText(BAD);
  await expect(md).toContainText("After the diagrams.");
  const box = diagrams(page).first();
  expect(await box.evaluate((e) => e.scrollWidth > e.clientWidth)).toBe(true);
  expect(await sideways(page)).toBe(0);
  const { violations } = await new AxeBuilder({ page })
    .include(".px-docs__body")
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(violations.map((v) => `${v.id} ${v.nodes.map((n) => n.html).join()}`)).toEqual([]);
});

test("labels are drawn inside their boxes: the CSP did not block the diagram's font", async ({
  fake,
  page,
}) => {
  await open(page, fake, DOCS);
  await expect(diagrams(page)).toHaveCount(2);
  const fits = await diagrams(page)
    .first()
    .locator("g.node")
    .evaluateAll((ns) =>
      ns.map((n) => {
        const shape = n.querySelector("rect, polygon, path")?.getBoundingClientRect();
        const text = n.querySelector("text")?.getBoundingClientRect();
        return !!shape && !!text && text.width > 0 && text.width <= shape.width;
      }),
    );
  expect(fits).toEqual(Array(14).fill(true));
});

test("follows the theme, from the system and from the account menu", async ({ fake, page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await open(page, fake, DOCS);
  const fill = () =>
    diagrams(page)
      .first()
      .locator("g.node rect, g.node path")
      .first()
      .evaluate((e) => getComputedStyle(e).fill);
  await expect(diagrams(page)).toHaveCount(2);
  const light = await fill();
  await page.emulateMedia({ colorScheme: "dark" });
  await expect.poll(fill).not.toBe(light);
  await page.evaluate(() => {
    document.documentElement.dataset.theme = "light";
  });
  await expect.poll(fill).toBe(light);
  await expect(diagrams(page)).toHaveCount(2);
});

test("annotations: the source stays under the diagram and a note anchors to its line", async ({
  fake,
  page,
}) => {
  await open(page, fake, `/items/${MD_ALL}/attachments/${AT.design}`);
  await expect(diagrams(page)).toHaveCount(2);
  const line = page.locator(".px-annotate__block [data-row]", { hasText: "A->>B: hello" });
  await expect(line).toBeVisible();
  const button = page.getByRole("button", { name: "Line 8", exact: true });
  await expect(button).toBeVisible();
  await expect
    .poll(async () => {
      const [a, b] = [await button.boundingBox(), await line.boundingBox()];
      return a && b ? Math.abs(a.y - b.y) < 12 : null;
    })
    .toBe(true);
  await button.click();
  await expect(line).toHaveAttribute("data-on", "");
  await expect(page.getByRole("button", { name: "Add note on line 8" })).toBeVisible();
  expect(await sideways(page)).toBe(0);
});

test("the app updates normally while a diagram is being drawn", async ({ fake, page }) => {
  let release = () => {};
  const held = new Promise<void>((r) => {
    release = r;
  });
  const asked = page.waitForRequest(/\/assets\/flowDiagram-/);
  await page.route(/\/assets\/flowDiagram-/, async (r) => {
    await held;
    await r.continue();
  });
  await open(page, fake, DOCS, `${fence(1, "flowchart LR\n  A --> B")}${AFTER}`);
  await asked;
  await expect(page.locator(".px-md__stage")).toBeAttached();
  const app = await page.evaluate(() => {
    const own = [
      Element.prototype.setAttribute,
      Node.prototype.insertBefore,
      Node.prototype.appendChild,
      CSSStyleDeclaration.prototype.setProperty,
    ];
    const main = document.querySelector(".px-docs__body") as HTMLElement;
    main.style.setProperty("mask-image", "url(#app)");
    main.style.setProperty("--app", "url(/app)");
    const set = [main.style.maskImage, main.style.getPropertyValue("--app")];
    main.removeAttribute("style");
    return { native: own.every((f) => String(f).includes("[native code]")), set };
  });
  expect(app).toEqual({ native: true, set: ['url("#app")', "url(/app)"] });
  const tab = (name: RegExp) =>
    page.getByRole("navigation", { name: "Spec docs" }).getByRole("link", { name });
  await tab(/Requirements/).click();
  await expect(tab(/Requirements/)).toHaveAttribute("aria-current", "page");
  await tab(/Design/).click();
  await expect(tab(/Design/)).toHaveAttribute("aria-current", "page");
  await expect(diagrams(page)).toHaveCount(0);
  release();
  await expect(diagrams(page)).toHaveCount(1);
});

test("a thread post renders its diagram", async ({ fake, page }) => {
  const t = thread({ posts: [post({ bodyHtml: fence(1, "flowchart TD\n  A --> B") })] });
  fake.setItem({ ...mdAll, threads: [t] });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${MD_ALL}/threads?thread=${t.id}`);
  await expect(page.locator(".px-post").getByRole("region", { name: /^Diagram/ })).toBeVisible();
});

test("doc text cannot loosen the security level, run script or restyle the page", async ({
  fake,
  page,
}) => {
  const hostile = [
    '%%{init: {"securityLevel": "loose", "htmlLabels": true, "themeCSS": "} body{display:none} .x{"}}%%',
    "flowchart LR",
    '  A["<b>bold</b>"] --> B',
    "  click A call alert(1)",
    '  click B href "javascript:window.pwned=1"',
  ].join("\n");
  await open(page, fake, DOCS, `${fence(1, hostile)}${AFTER}`);
  const svg = diagrams(page).locator("svg").first();
  await expect(svg).toBeVisible();
  await expect(svg.locator("foreignObject, b, script")).toHaveCount(0);
  await expect(svg.locator("[onclick]")).toHaveCount(0);
  for (const a of await svg.locator("a").all())
    expect(await a.evaluate((e) => e.outerHTML)).not.toContain("javascript:");
  await svg.locator("g.node").first().click();
  await svg.locator("g.node").last().click();
  expect(await page.evaluate(() => "pwned" in window)).toBe(false);
  await expect(page.getByText("After the diagrams.")).toBeVisible();
});

// QA case TC23. The CSP allows the daemon's own URLs, so it does not stop these requests.
const LOADS = "background:url(/x-css),mask:url(/x-css#a),cursor:url(/x-css)";
const COVER =
  "position:fixed,top:0,left:0,width:100vw,height:100vh,z-index:9999,visibility:visible,fill:red";
const THEME =
  "* { position: fixed; inset: 0; width: 100vw; height: 100vh; background: url(/x-css) } body { display: none }";
const HOSTILE: Record<string, string> = {
  "flowchart style and classDef": `flowchart LR\n  A --> B\n  style A ${COVER}\n  classDef x ${COVER}\n  class B x`,
  "state classDef": `stateDiagram-v2\n  a --> b\n  classDef x ${COVER},${LOADS}\n  class a x`,
  "class style": `classDiagram\n  class A\n  style A ${COVER},${LOADS}`,
  "block style": `block-beta\n  a b\n  style a --x:url(/x-css),background:var(--x),${COVER},${LOADS}`,
  "init themeCSS": `%%{init: {"themeCSS": "${THEME}"}}%%\nflowchart LR\n  A --> B`,
};
for (const [name, src] of Object.entries(HOSTILE))
  test(`hostile ${name} stays in the diagram's box and loads nothing`, async ({ fake, page }) => {
    const asked: string[] = [];
    page.on("request", (r) => asked.push(new URL(r.url()).pathname));
    const ok = "flowchart LR\n  C --> D";
    const link = '<div data-l="20-20">\n<p><a href="#after">After the diagrams.</a></p>\n</div>\n';
    await open(page, fake, DOCS, `${fence(1, src)}${fence(12, ok)}${link}`);
    await expect(diagrams(page)).toHaveCount(2);
    const box = diagrams(page).first();
    expect(await box.evaluate((e) => getComputedStyle(e).contain)).toBe("paint");
    const after = page.getByRole("link", { name: "After the diagrams." });
    await after.click();
    await expect(page).toHaveURL(/#after$/);
    expect(await after.evaluate((e) => getComputedStyle(e).position)).toBe("static");
    expect(await page.evaluate(() => getComputedStyle(document.body).display)).toBe("block");
    expect(await page.evaluate(() => document.adoptedStyleSheets.length)).toBe(0);
    await page.getByRole("button", { name: "Close" }).first().click({ trial: true });
    expect(asked).not.toContain("/x-css");
  });

const VAR = "--c:red,background:url(/x-css) var(--c)";
const IMG = "<img src='/x-css'>";
const icon = (a: string) =>
  `sequenceDiagram\n  ${a} A\n  properties A: {"class": "x", "icon": "/x-css"}\n  A->>A: hi`;
const picture = (a: string) => `flowchart LR\n  A@{ ${a}: "/x-css", w: 60, h: 60 } --> B`;
const LOADING: [name: string, src: string, drawn: boolean][] = [
  ["block var()", `block-beta\n  a b\n  style a ${VAR}`, true],
  [
    "block mask var()",
    "block-beta\n  a b\n  style a --c:luminance,mask:url(/x-css) var(--c)",
    true,
  ],
  ["state var()", `stateDiagram-v2\n  a --> b\n  classDef x ${VAR}\n  class a x`, true],
  [
    "state image-set",
    'stateDiagram-v2\n  a --> b\n  classDef x --c:red,background:image-set("/x-css" 1x) var(--c)\n  class a x',
    true,
  ],
  ["class var()", `classDiagram\n  class A\n  style A fill:red,${VAR}`, true],
  ["sequence participant icon", icon("participant"), true],
  ["sequence actor icon", icon("actor"), true],
  ["sequence KaTeX label", `sequenceDiagram\n  A->>A: ${IMG} $$x^2$$`, true],
  ["architecture icon text", `architecture-beta\n  service s "${IMG}"["x"]`, true],
  ["flowchart picture", picture("img"), false],
  ["flowchart picture after a brace", picture('label: "}", img'), false],
  ["flowchart picture with an escaped key", picture('"\\u0069mg"'), false],
  ["C4 sprite", `C4Context\n  Person(a, "${IMG}", "b", $sprite="/x-css")`, true],
];
test.describe("a URL in doc text is never requested", () => {
  // Mermaid's sanitizer parses its own markup in inert documents, and the CSP reports that.
  test.use({ noise: /inline style|style-src/ });
  for (const [name, src, drawn] of LOADING)
    test(name, async ({ fake, page }) => {
      const asked: string[] = [];
      page.on("request", (r) => asked.push(new URL(r.url()).pathname));
      await open(page, fake, DOCS, `${fence(1, src)}${fence(12, "flowchart LR\n  C --> D")}`);
      await expect(diagrams(page).last().locator("g.node")).toHaveCount(2);
      await expect(diagrams(page)).toHaveCount(drawn ? 2 : 1);
      await page.screenshot();
      expect(asked).not.toContain("/x-css");
    });
});

test.describe(() => {
  test.use({ noise: /\/x-css/ });
  test("the frame's own policy blocks a load that the filter misses", async ({ fake, page }) => {
    const got: string[] = [];
    page.on("response", (r) => got.push(new URL(r.url()).pathname));
    await open(page, fake, DOCS);
    await expect(diagrams(page)).toHaveCount(2);
    const frame = page.frames().find((f) => f.parentFrame());
    const blocked = await frame?.evaluate(() => {
      const seen = new Promise((done) =>
        document.addEventListener("securitypolicyviolation", (e) => done(e.effectiveDirective)),
      );
      const sheet = new CSSStyleSheet();
      sheet.replaceSync("body { background: url(/x-css) }");
      document.adoptedStyleSheets = [sheet];
      getComputedStyle(document.body).backgroundImage;
      return seen;
    });
    expect(blocked).toBe("img-src");
    expect(got).not.toContain("/x-css");
  });
});

test("mermaid loads only for a page with a diagram, and only from the daemon", async ({
  fake,
  page,
}) => {
  const asked: string[] = [];
  page.on("request", (r) => asked.push(r.url()));
  const chunk = () => asked.filter((u) => /\/assets\/diagram-/.test(u)).length;
  fake.setBoard(boardOf(6));
  await open(page, fake, DOCS, `<div data-l="1-1">\n<p>No diagram.</p>\n</div>\n${AFTER}`);
  await expect(page.getByText("No diagram.")).toBeVisible();
  expect(chunk()).toBe(0);
  fake.setRendered(MD_ALL, AT.design, { html: DOC, lines: 20 });
  await page.reload();
  await expect(diagrams(page)).toHaveCount(2);
  expect(chunk()).toBeGreaterThan(0);
  expect(asked.filter((u) => !u.startsWith(fake.url))).toEqual([]);
});

test("the source stays when the diagram chunk cannot load", async ({ context, fake }) => {
  const page = await context.newPage();
  await page.route(/\/assets\/diagram-/, (r) => r.abort());
  await open(page, fake, DOCS);
  await expect(page.locator(".px-docs__body pre")).toHaveCount(3);
  await expect(page.getByText("After the diagrams.")).toBeVisible();
  await expect(diagrams(page)).toHaveCount(0);
});
