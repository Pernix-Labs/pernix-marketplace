import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "./test";

const ID = "it_0123456789";
const PAGES: [string, string][] = [
  ["/board", "Board"],
  [`/items/${ID}`, `Fixture ${ID}`],
  [`/items/${ID}/history`, `Fixture ${ID}`],
  [`/items/${ID}/threads`, `Fixture ${ID}`],
  [`/items/${ID}/docs`, `Fixture ${ID}`],
  [`/items/${ID}/reports`, `Fixture ${ID}`],
  [`/items/${ID}/assignments`, `Fixture ${ID}`],
  [`/items/${ID}/attachments/at_0123456789`, `Fixture ${ID}`],
  ["/items/new", "New item"],
  [`/items/${ID}/edit`, `Edit ${ID}`],
  ["/needs-you", "Needs you"],
  ["/project", "Project"],
  ["/system", "pernixd"],
];

// Known violations left for a design ruling, each scoped to one rule, one page and one node class.
const EXCLUDED: { rule: string; path: string; node: string; why: string }[] = [
  {
    rule: "label-content-name-mismatch",
    path: "/board",
    node: "px-card",
    why: "card aria-label (cardName, R14.1) omits the type chip, flag age and assignee; changing it changes the spoken text",
  },
  {
    rule: "color-contrast",
    path: "/items/new",
    node: "px-select__value--empty",
    why: "placeholder uses ink-3 (3.9:1) by the design token rule; raising it is a design token change",
  },
];

for (const scheme of ["light", "dark"] as const) {
  for (const [path, heading] of PAGES) {
    test(`axe: ${path} ${scheme} has no WCAG 2.1 A/AA violations`, async ({ fake, page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await page.request.post("/api/session", { data: { token: fake.issueToken() } });
      await page.goto(path);
      await expect(page.locator("main h1")).toHaveText(heading);
      // Lazy tabs and panels mark loading with aria-busy, so scan only the settled page.
      await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
      await expect(page.getByText("Loading items")).toHaveCount(0);
      const { violations } = await new AxeBuilder({ page })
        .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
        .analyze();
      const skip = EXCLUDED.filter((e) => e.path === path);
      const found = violations
        .map((v) => ({
          id: v.id,
          nodes: v.nodes
            .filter((n) => !skip.some((e) => e.rule === v.id && n.html.includes(e.node)))
            .map((n) => `${n.target.join(" ")} ${n.html} :: ${n.failureSummary ?? ""}`),
        }))
        .filter((v) => v.nodes.length > 0);
      expect(found).toEqual([]);
    });
  }
}
