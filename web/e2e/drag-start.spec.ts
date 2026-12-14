import type { Page } from "@playwright/test";
import type { BoardEntry, ItemView, MoveVerdictView, Status } from "../src/api";
import { boardOf, entryWithMoves, itemOf, movesFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const HINT = "Asks the foreman to start it";
const col = (page: Page, s: Status) => page.locator(`.px-col[data-status="${s}"]`);
const inCol = (page: Page, s: Status, id: string) =>
  col(page, s).locator(`.px-card[data-id="${id}"]`);
const sent = (fake: Fake, id: string) =>
  fake
    .commands()
    .filter((c) => c.item === id)
    .map((c) => c.body);

function setup(fake: Fake): BoardEntry {
  const base = movesFor("planned");
  const fwd = base.find((m) => m.to === "specifying")?.verdict as Extract<
    MoveVerdictView,
    { allowed: unknown }
  >;
  const needs = { ...fwd.allowed.needs, assignee: true };
  const moves = base.map((m) =>
    m.to === "in-progress" || m.to === "specifying"
      ? { to: m.to, verdict: { allowed: { needs } } }
      : m,
  ) as ItemView["moves"];
  const b = boardOf(24);
  const i = b.entries.findIndex((x) => x.status === "planned" && x.type === "spec");
  const e = entryWithMoves(b.entries[i], { moves });
  b.entries[i] = e;
  fake.setBoard(b);
  fake.setItem(itemOf(e, { moves }));
  return e;
}

async function ready(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

async function center(l: ReturnType<Page["locator"]>) {
  const b = await l.boundingBox();
  if (!b) throw new Error("no box");
  return { x: b.x + 20, y: b.y + 20 };
}

for (const to of ["in-progress", "specifying"] as const)
  test(`desktop drop Planned -> ${to} sends request-start; the card stays Planned`, async ({
    fake,
    page,
    isMobile,
  }) => {
    test.skip(isMobile, "drag is desktop only");
    const e = setup(fake);
    await ready(page, fake);
    const from = await center(inCol(page, "planned", e.id));
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    await page.mouse.move(from.x + 10, from.y + 10, { steps: 2 });
    await expect(page.locator(".px-card--ghost")).toHaveCount(1);
    const target = col(page, to);
    const b = await target.boundingBox();
    if (!b) throw new Error("no column");
    await page.mouse.move(b.x + b.width / 2, b.y + 20, { steps: 4 });
    await expect(target).toHaveClass(/px-col--accept/);
    await page.mouse.up();
    await expect.poll(() => sent(fake, e.id)).toEqual([{ kind: "request-start" }]);
    await expect(page.getByRole("status").filter({ hasText: "Start requested for" })).toHaveText(
      `Start requested for ${e.id}.`,
    );
    await expect(inCol(page, "planned", e.id)).toBeVisible();
    await expect(inCol(page, to, e.id)).toHaveCount(0);
  });

test("Move to: the In Progress row shows the start hint and sends request-start", async ({
  fake,
  page,
  isMobile,
}) => {
  const e = setup(fake);
  await ready(page, fake);
  const card = page.locator(`.px-col .px-card[data-id="${e.id}"]`);
  const menu = isMobile
    ? page.getByRole("dialog", { name: "Move to…" })
    : page.getByRole("menu", { name: "Move to" });
  if (isMobile) {
    await page.locator(".px-switch__current").click();
    const status = page.getByRole("dialog", { name: "Status" });
    await status
      .locator(".px-switch__row")
      .filter({ has: page.locator(".px-switch__name", { hasText: /^Planned$/ }) })
      .click();
    await expect(status).toHaveCount(0);
    const at = await center(card);
    await page.mouse.move(at.x, at.y);
    await page.mouse.down();
    await expect(menu).toBeVisible();
    await page.mouse.up();
  } else await card.locator(".px-card__link").press("m");
  const row = menu.getByRole("menuitemradio", { name: /^In Progress/ });
  await expect(row).toHaveText(`In Progress${HINT}`);
  await expect(row).toHaveAttribute("data-state", "allowed");
  await row.click();
  await expect.poll(() => sent(fake, e.id)).toEqual([{ kind: "request-start" }]);
  await expect(page.getByRole("status").filter({ hasText: "Start requested for" })).toHaveText(
    `Start requested for ${e.id}.`,
  );
  await expect(inCol(page, "planned", e.id)).toBeVisible();
});
