// Design-only: renders the Pause UX on the real web app (web/dist) served by the e2e fake server.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import type { Board, Flag } from "../../../../web/src/api";
import { boardOf, itemFor, withLiveness } from "../../../../web/e2e/fake/fixtures";
import type { Fake } from "../../../../web/e2e/fake/server";
import { expect, test } from "../../../../web/e2e/test";

const OUT = join(import.meta.dirname, "../exports");
const MOCK = process.env.PAUSE_OUT ?? "";
const ITEM = "it_0000000001";
const reason = "Orca Restart";
const projects = (paused: string[]) =>
  [
    { name: "alpha", agents: 4 },
    { name: "beta", agents: 2 },
    { name: "gamma", agents: 0 },
  ].map((p) => (paused.includes(p.name) ? { ...p, paused: reason } : p));

function boardWith(paused: string[]): Board {
  const b = withLiveness(boardOf(24));
  const flag: Flag = { kind: "paused", reason: "paused", raisedAt: Date.now() - 12 * 60_000 };
  for (const e of b.entries) {
    e.flags = e.flags.filter((f) => f.kind !== "paused");
    if (paused.includes(e.project) && e.agent) e.flags.push(flag);
  }
  // One paused card that also waits on you, in the first column so the phone shows it too.
  const both = b.entries.find((e) => e.status === "draft" && e.flags.some((f) => f.kind === "paused"));
  if (both && !both.flags.some((f) => f.kind === "waiting-human"))
    both.flags.push({ kind: "waiting-human", reason: "proposal", raisedAt: Date.now() - 40 * 60_000 });
  return b;
}

async function open(page: Page, fake: Fake, path: string, paused: string[], dark: boolean) {
  await page.emulateMedia({ colorScheme: dark ? "dark" : "light", reducedMotion: "reduce" });
  fake.setBoard(boardWith(paused));
  fake.setItem(
    itemFor("in-progress", {
      id: ITEM,
      title: "Watch command with cursor replay",
      project: "alpha",
      agent: "claude",
      model: "opus",
      assignee: { agent: { handle: "claude-1", agent: "claude", model: "opus" } },
      flags: paused.includes("alpha")
        ? [{ kind: "paused", reason: "paused", raisedAt: Date.now() - 12 * 60_000 }]
        : [],
    }),
  );
  await page.route("**/__pause/mock.*", (r) =>
    r.fulfill({ path: join(MOCK, new URL(r.request().url()).pathname.split("/").pop() ?? "") }),
  );
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect(page.locator(".px-conn--connected, .px-ihead").first()).toBeVisible();
  await page.addStyleTag({ url: "/__pause/mock.css" });
  await page.addScriptTag({ url: "/__pause/mock.js" });
  const state = { projects: projects(paused) };
  await page.evaluate((s) => (window as never as { pxPause: { bar(s: unknown): void } }).pxPause.bar(s), state);
  return state;
}

const call = (page: Page, fn: string, ...args: unknown[]) =>
  page.evaluate(
    ([f, a]) => (window as never as Record<string, Record<string, (...x: unknown[]) => void>>).pxPause[f as string](...(a as unknown[])),
    [fn, args] as const,
  );

async function shot(page: Page, name: string, mobile: boolean) {
  await page.waitForTimeout(150);
  await page.screenshot({ path: join(OUT, `${name} · ${mobile ? "Phone" : "Desktop"}.png`) });
}

const BOARD_ANCHOR = ".px-board__cols, .px-board__list, .px-board__center";

for (const dark of [false, true]) {
  const D = dark ? " · Dark" : "";

  test(`bar${D}`, async ({ fake, page }, info) => {
    const m = info.project.name === "mobile";
    await open(page, fake, "/board", [], dark);
    if (!m) await call(page, "tip", '.px-topbar__end [aria-label="Pause agents"]', "Pause agents");
    await shot(page, `01 Bar${D}`, m);
  });

  test(`board paused${D}`, async ({ fake, page }, info) => {
    const m = info.project.name === "mobile";
    const s = await open(page, fake, "/board", ["alpha", "beta"], dark);
    await call(page, "banner", s, BOARD_ANCHOR);
    await shot(page, `02 Board paused${D}`, m);
  });

  test(`pause dialog${D}`, async ({ fake, page }, info) => {
    const m = info.project.name === "mobile";
    const s = await open(page, fake, "/board", [], dark);
    await call(page, "dialog", { ...s, reason, dialog: "pause" });
    await shot(page, `04 Pause dialog${D}`, m);
  });
}

test("item paused", async ({ fake, page }, info) => {
  const m = info.project.name === "mobile";
  const s = await open(page, fake, `/items/${ITEM}`, ["alpha"], false);
  await call(page, "banner", s, ".px-item__tabs", ". The agent on this item waits until you resume.");
  await shot(page, "03 Item paused", m);
});

test("pause dialog, projects open", async ({ fake, page }, info) => {
  const m = info.project.name === "mobile";
  const s = await open(page, fake, "/board", ["beta"], false);
  await call(page, "dialog", { ...s, dialog: "pause" });
  await page.getByRole("dialog", { name: "Pause agents" }).locator(".px-select").click();
  await shot(page, "05 Pause dialog, projects open", m);
});

test("resume dialog", async ({ fake, page }, info) => {
  const m = info.project.name === "mobile";
  const s = await open(page, fake, "/board", ["alpha", "beta"], false);
  await call(page, "banner", s, BOARD_ANCHOR);
  await call(page, "dialog", { ...s, dialog: "resume" });
  await shot(page, "06 Resume dialog", m);
});

test("all paused", async ({ fake, page }, info) => {
  const m = info.project.name === "mobile";
  const s = await open(page, fake, "/board", ["alpha", "beta", "gamma"], false);
  await call(page, "banner", s, BOARD_ANCHOR);
  if (!m) await call(page, "tip", '.px-topbar__end [aria-label="Resume agents"]', "Resume agents");
  await shot(page, "07 All paused", m);
});

test("top bar widths", async ({ fake, page }, info) => {
  test.skip(info.project.name === "mobile", "desktop context covers the three widths");
  for (const w of [393, 768, 1024]) {
    await page.setViewportSize({ width: w, height: 400 });
    await open(page, fake, "/board", [], false);
    const bar = page.locator(".px-topbar, .px-mhead").first();
    const box = await bar.boundingBox();
    const over = await bar.evaluate((el) => el.scrollWidth > el.clientWidth);
    expect(over, `top bar overflows at ${w}`).toBe(false);
    await page.screenshot({
      path: join(OUT, `08 Top bar at ${w}.png`),
      clip: { x: 0, y: 0, width: w, height: Math.ceil((box?.y ?? 0) + (box?.height ?? 60)) },
    });
  }
});
