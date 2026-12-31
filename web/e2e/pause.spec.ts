import type { Page } from "@playwright/test";
import type { Board } from "../src/api";
import {
  PAUSE_ITEMS,
  PAUSE_NOW,
  PAUSES,
  pauseBoard,
  pauseSystem,
  restartStates,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

async function open(page: Page, fake: Fake, path: string) {
  fake.setSystem(pauseSystem);
  fake.setBoard(pauseBoard);
  for (const v of Object.values(PAUSE_ITEMS)) fake.setItem(v);
  await page.clock.setFixedTime(PAUSE_NOW);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  // Survives only while the page is never reloaded (R9.9).
  await page.evaluate(() => {
    (window as unknown as { pxSame: boolean }).pxSame = true;
  });
}

const notReloaded = (page: Page) =>
  page.evaluate(() => (window as unknown as { pxSame?: boolean }).pxSame);

test("board banner follows the restart states without reload", async ({ page, fake }) => {
  await open(page, fake, "/");
  const banner = page.locator(".px-board__paused");
  await expect(banner.locator(".px-banner__title")).toHaveText("Agents paused in alpha and beta");
  await expect(banner.locator(".px-banner__body")).toHaveText(
    "alpha: Reason: Orca Restart · paused by you 10m ago" +
      "beta: Paused by the foreman 5m ago" +
      "All agents are waiting. You can restart now.",
  );

  fake.setPauses([PAUSES.alpha, PAUSES.gamma]);
  fake.setPauses([PAUSES.alpha]);
  await expect(banner.locator(".px-banner__title")).toHaveText("Agents paused in alpha");
  // Paused flags follow the pauses: A1 keeps its older own pause, B1 and G1 have none.
  const board = (await (await page.request.get("/api/board")).json()) as Board;
  const pausedAt = (id: string) =>
    board.entries.find((e) => e.id === id)?.flags.find((f) => f.kind === "paused")?.raisedAt;
  expect(pausedAt(PAUSE_ITEMS.A1.id)).toBe(PAUSE_ITEMS.A1.assignments[0].pause?.at);
  expect(pausedAt(PAUSE_ITEMS.B1.id)).toBeUndefined();
  expect(pausedAt(PAUSE_ITEMS.G1.id)).toBeUndefined();
  const body = banner.locator(".px-banner__body");
  const resume = banner.getByRole("button");
  const steps: [keyof typeof restartStates, string, string | null][] = [
    ["S2", "2 agents are still finishing their step.", "2 agents are still stopping"],
    ["S1", "1 agent is still finishing its step.", "1 agent is still stopping"],
    ["SW", "A worker on Restart notes waits for an answer. A restart loses it.", null],
    ["SU", "Pernix can't see what an agent in Orca is doing.", null],
    ["SO", "All agents in alpha are waiting. 1 agent still works in other projects.", null],
    ["SS", "All agents are waiting. You can restart now.", null],
  ];
  for (const [state, sentence, stopping] of steps) {
    fake.setRestart(restartStates[state]);
    await expect(body, state).toHaveText(`Reason: Orca Restart · paused by you 10m ago${sentence}`);
    if (stopping) {
      await expect(resume, state).toHaveAccessibleName(`Resume agents, ${stopping}`);
      await expect(resume, state).toHaveAttribute("aria-busy", "true");
    } else {
      await expect(resume, state).toHaveAccessibleName("Resume agents");
      await expect(resume, state).not.toHaveAttribute("aria-busy");
      await expect(resume, state).toBeEnabled();
    }
  }
  expect(await notReloaded(page)).toBe(true);
});

test("A1 page shows the project banner only, other flags stay", async ({ page, fake }) => {
  await open(page, fake, `/items/${PAUSE_ITEMS.A1.id}`);
  const banner = page.locator(".px-banner", { hasText: "Agents paused in alpha" });
  await expect(banner.locator(".px-banner__body")).toHaveText(
    "Reason: Orca Restart · paused by you 10m ago. The agent on this item waits until you resume." +
      "All agents are waiting. You can restart now.",
  );
  await expect(banner.getByRole("button", { name: "Resume agents" })).toBeEnabled();
  await expect(page.locator(".px-banner")).toHaveCount(1);
  await expect(page.getByText("The agent is paused.")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Reason: Messages do not arrive." })).toBeVisible();
});

test("top bar follows the projects on screen without reload", async ({ page, fake }) => {
  // alpha and beta paused, gamma not: filtered to alpha the top bar offers Resume, like the banner.
  await open(page, fake, "/board?project=orca-alpha");
  const bar = page.locator(".px-topbar__end").getByRole("button", { name: /agents/ });
  const banner = page.locator(".px-board__paused").getByRole("button");
  await expect(bar).toHaveAccessibleName("Resume agents");
  fake.setRestart(restartStates.SA);
  await expect(banner).toHaveAccessibleName("Resume agents, 2 agents are still stopping");
  await expect(bar).toHaveAccessibleName("Resume agents, 2 agents are still stopping");
  await expect(bar).toHaveAttribute("aria-busy", "true");
  fake.setRestart(restartStates.SS);
  // No filter: gamma still runs, so the top bar offers Pause.
  await page.getByRole("button", { name: "Clear filters" }).click();
  await expect(bar).toHaveAccessibleName("Pause agents");
  await expect(banner).toHaveAccessibleName("Resume agents");
  expect(await notReloaded(page)).toBe(true);
  await page.goto(`/items/${PAUSE_ITEMS.A1.id}`);
  await expect(bar).toHaveAccessibleName("Resume agents");
  await page.goto(`/items/${PAUSE_ITEMS.G1.id}`);
  await expect(bar).toHaveAccessibleName("Pause agents");
  // Repo filter only: the repos' projects count, so alpha's repo alone offers Resume.
  await page.goto("/board?repo=repo-alpha");
  await expect(bar).toHaveAccessibleName("Resume agents");
  await page.goto("/board?repo=repo-alpha&repo=repo-gamma");
  await expect(bar).toHaveAccessibleName("Pause agents");
});
