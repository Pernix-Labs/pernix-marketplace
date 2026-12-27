import type { Page } from "@playwright/test";
import type { CreateItem, MatrixSource } from "../src/api";
import { agentMatrix, itemFor, MATRIX_REASON } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { agentPicker } from "./picker";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend<{ allowed: RegExp[] }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  allowed: async ({}, use) => use([]),
  page: async ({ context, allowed }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => !allowed.some((x) => x.test(e))),
      "console errors, page errors or CSP violations",
    ).toEqual([]);
  },
});

const ID = "it_00000000a1";
const field = (page: Page, label: string) => page.getByLabel(label, { exact: true });
const notice = (page: Page) => page.locator(".px-pickers__notice");
const options = (page: Page) => page.getByRole("menuitemradio");

async function open(page: Page, fake: Fake, path = "/items/new") {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect.poll(() => fake.streams()).toBe(1);
  await expect(field(page, "Agent")).toHaveAttribute("aria-haspopup", "menu");
}

async function pick(page: Page, label: string, option: string) {
  await agentPicker(page, label).click();
  const names = await options(page).allTextContents();
  await options(page)
    .filter({ hasText: new RegExp(`^${option.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`) })
    .first()
    .click();
  return names;
}

const edit = (fake: Fake, p: Partial<ReturnType<typeof itemFor>>) =>
  fake.setItem(itemFor("planned", { id: ID, title: "Pick me", assignee: "none", ...p }));

test("read normally: Orca order, no notice, resets on agent and model change", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await expect(notice(page)).toHaveCount(0);
  expect(await pick(page, "Agent", "Claude")).toEqual(["Claude", "Codex", "OpenCode"]);
  await expect(field(page, "Model")).toHaveText("");
  expect(await pick(page, "Model", "Opus")).toEqual([
    "OpusRecommended for orchestration",
    "Sonnet",
  ]);
  expect(await pick(page, "Effort", "high")).toEqual(["None", "low", "medium", "high"]);
  await pick(page, "Model", "Sonnet");
  await expect(field(page, "Effort")).toHaveText("high");

  await pick(page, "Agent", "Codex");
  await expect(field(page, "Model")).toHaveText("");
  await expect(field(page, "Effort")).toHaveText("None");
  await pick(page, "Model", "GPT-5");
  expect(await pick(page, "Effort", "minimal")).toEqual([
    "None",
    "minimal",
    "low",
    "medium",
    "high",
  ]);
  await pick(page, "Model", "GPT-5 Mini");
  await expect(field(page, "Effort")).toHaveValue("None offered");
  await expect(field(page, "Effort")).toHaveAccessibleDescription(
    "Orca lists no effort levels for GPT-5 Mini.",
  );
});

test("agent-only agent: model and effort fixed, create sends null; OpenCode offers the New model line", async ({
  fake,
  page,
}) => {
  // Claude without models is agent-only; OpenCode lists one Orca model with efforts, which K1 locks.
  const m = agentMatrix();
  fake.onAgents(() => ({
    status: 200,
    body: {
      ...m,
      agents: m.agents.map((a) =>
        a.name === "claude"
          ? { ...a, models: [] }
          : a.name === "opencode"
            ? {
                ...a,
                models: [
                  {
                    id: "openrouter/anthropic/claude-sonnet-5.5",
                    label: "Sonnet 5.5",
                    isDefault: false,
                    efforts: ["low", "high"],
                    recommended: false,
                    saved: false,
                  },
                ],
              }
            : a,
      ),
    },
  }));
  await open(page, fake);
  await page.getByLabel("Title", { exact: true }).fill("Agent only");
  await field(page, "Project").click();
  await options(page).first().click();
  await field(page, "Repo").click();
  await options(page).first().click();
  await pick(page, "Agent", "Codex");
  await pick(page, "Model", "GPT-5");
  await pick(page, "Effort", "low");
  await pick(page, "Agent", "OpenCode");
  await agentPicker(page, "Model").click();
  await expect(field(page, "New model")).toBeVisible();
  await options(page)
    .filter({ hasText: /^Sonnet 5\.5/ })
    .click();
  await expect(field(page, "Effort")).toHaveValue("None offered");
  await expect(page.getByText("Orca lists no effort levels")).toHaveCount(0);
  await pick(page, "Agent", "Claude");
  await expect(field(page, "Model")).toHaveValue("None offered");
  await expect(page.locator(".px-pickers__helper")).toHaveText("Orca lists no models for Claude.");
  await expect(field(page, "Effort")).toHaveValue("None offered");
  await page.getByRole("button", { name: "Create item" }).click();
  await expect(page).toHaveURL(/\/items\/it_/);
  const body = fake.mutations().find((m) => m.path === "/api/items")?.body as CreateItem;
  expect(body).toMatchObject({ agent: "claude", model: null, effort: null });
});

test("recommended marker: in the option's name only, never preselected", async ({ fake, page }) => {
  await open(page, fake);
  await pick(page, "Agent", "Claude");
  await expect(field(page, "Model")).toHaveText("");
  await agentPicker(page, "Model").click();
  await expect(options(page).first()).toHaveAccessibleName(
    /^Opus\s*Recommended for orchestration$/,
  );
  await expect(options(page).nth(1)).toHaveAccessibleName("Sonnet");
  await expect(options(page).first()).toHaveAttribute("aria-checked", "false");
});

const DEGRADED: [MatrixSource, string, string][] = [
  [
    "agents-only",
    "Orca did not list models for every agent",
    "Those agents start without a model or effort choice.",
  ],
  [
    "stale",
    "Showing the agent list from the last Orca read",
    "Orca is not answering. Start requests wait until it answers.",
  ],
  [
    "unavailable",
    "No agent list from Orca yet",
    "You can save the item without an agent and pick one once Orca answers.",
  ],
];

for (const [source, title, body] of DEGRADED)
  test(`degraded (${source}): plain reason with the daemon's text, no mode name`, async ({
    fake,
    page,
  }) => {
    fake.onAgents(() => ({ status: 200, body: agentMatrix(source) }));
    await open(page, fake);
    await expect(notice(page)).toHaveText(`${title}${body} Details: ${MATRIX_REASON}`);
    const text = (await page.locator(".px-form__side").textContent()) ?? "";
    expect(text).not.toMatch(/agents-only|\bstale\b|\bunavailable\b/);
    if (source === "agents-only") {
      await pick(page, "Agent", "Claude");
      await expect(field(page, "Model")).toHaveValue("None offered");
    }
    if (source === "stale")
      expect(await pick(page, "Agent", "Claude")).toEqual(["Claude", "Codex", "OpenCode"]);
  });

test("saved values Orca no longer lists stay current with CL4", async ({ fake, page }) => {
  edit(fake, { agent: "claude", model: "haiku", effort: "max" });
  await open(page, fake, `/items/${ID}/edit`);
  await expect(field(page, "Agent")).toHaveText("Claude");
  await expect(field(page, "Model")).toHaveText("haiku");
  await expect(field(page, "Effort")).toHaveText("max");
  await agentPicker(page, "Model").click();
  await expect(options(page).first()).toHaveAccessibleName(
    /^haiku\s*Orca no longer lists this\. Pick another before starting\.$/,
  );
  await expect(options(page).first()).toHaveAttribute("aria-checked", "true");
  await options(page).nth(1).click();
  await expect(field(page, "Model")).toHaveText("Opus");
});

test("read error: Retry, saved values read-only meanwhile, typed values kept", async ({
  fake,
  page,
  allowed,
}) => {
  allowed.push(/^Failed to load resource: the server responded with a status of 503 /);
  let up = false;
  fake.onAgents(() =>
    up
      ? { status: 200, body: agentMatrix() }
      : {
          status: 503,
          body: {
            kind: "unavailable",
            message: "unavailable",
            detail: { unavailable: { reason: "down" } },
          },
        },
  );
  edit(fake, { agent: "claude", model: "opus", effort: null });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${ID}/edit`);
  const err = notice(page).filter({ hasText: "Can't load the agent list" });
  await expect(err).toBeVisible();
  await expect(field(page, "Agent")).toHaveValue("Claude");
  await expect(field(page, "Agent")).not.toBeEditable();
  await expect(field(page, "Model")).toHaveValue("Opus");
  await page.getByLabel("Title", { exact: true }).fill("Typed while down");
  up = true;
  await err.getByRole("button", { name: "Retry" }).click();
  await expect(err).toHaveCount(0);
  await expect(field(page, "Agent")).toHaveText("Claude");
  await expect(field(page, "Model")).toHaveText("Opus");
  await expect(page.getByLabel("Title", { exact: true })).toHaveValue("Typed while down");
});
