import type { Page } from "@playwright/test";
import type { AgentMatrixView } from "../src/api";
import { agentMatrix, itemFor, projectRow, projectView, systemSample } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const ID = "it_0000000001";
const UNLISTED = "Orca no longer lists this";
const real = (): AgentMatrixView => {
  const m = agentMatrix();
  return {
    ...m,
    agents: m.agents.map((a) => ({
      ...a,
      models: a.models.map((x) =>
        x.id === "opus" ? { ...x, id: "opus-5.5", label: "Opus 5.5" } : x,
      ),
    })),
  };
};

const open = async (page: Page, fake: Fake, path: string) => {
  fake.onAgents(() => ({ status: 200, body: real() }));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
};
const row = (page: Page, name: string) =>
  page.locator("[data-role]").filter({ hasText: new RegExp(`^${name}`) });
const change = (page: Page, name: string) =>
  row(page, name).getByRole("button", { name: `Change ${name} agent` });
const clear = (page: Page, name: string) =>
  row(page, name).getByRole("button", { name: `Clear ${name} agent` });
const dialog = (page: Page) => page.getByRole("dialog", { name: / agent for / });
const field = (page: Page, name: string) =>
  dialog(page).locator(`[data-field="${name}"] button.px-select`);
async function pick(page: Page, name: string, option: string) {
  await field(page, name).click();
  await page.getByRole("menuitemradio", { name: option }).first().click();
}
const save = (page: Page) => dialog(page).getByRole("button", { name: "Save" }).click();
async function hold(page: Page, chunk: string) {
  let release = () => {};
  const gate = new Promise<void>((ok) => (release = ok));
  await page.route(new RegExp(`/assets/${chunk}-[^/]+\\.js$`), async (r) => {
    await gate;
    await r.continue();
  });
  return release;
}
const sent = (fake: Fake) => fake.mutations().filter((m) => m.path !== "/api/session");

test("Settings: all of Pernix, then a project that inherits, sets and clears its own", async ({
  fake,
  page,
}) => {
  fake.setSystem(systemSample);
  await open(page, fake, "/settings");
  await expect(page.locator("[data-role]")).toHaveCount(5);
  await expect(row(page, "QA")).toContainText("Opus");
  await expect(row(page, "QA")).toContainText("Built-in default");
  await expect(clear(page, "QA")).toHaveCount(0);

  await change(page, "QA").click();
  await expect(field(page, "model")).toHaveText("opus");
  await expect(field(page, "effort")).toHaveText("medium");
  await field(page, "model").click();
  await expect(page.getByRole("menuitemradio", { name: "opus", exact: true })).toBeVisible();
  await expect(page.getByText(UNLISTED)).toHaveCount(0);
  await page.keyboard.press("Escape");
  await save(page);
  await expect(dialog(page)).toHaveCount(0);
  await expect(change(page, "QA")).toBeFocused();
  expect(sent(fake)).toEqual([]);

  await change(page, "QA").click();
  await pick(page, "effort", "high");
  await save(page);
  await expect(row(page, "QA")).toContainText("high");
  await expect(row(page, "QA")).toContainText("Set for all of Pernix");
  await expect(row(page, "QA")).toContainText("Default: Opus, medium");

  await page
    .getByRole("region", { name: "Default agents" })
    .getByRole("button", { name: "Applies to" })
    .click();
  await page.getByRole("menuitemradio", { name: projectRow.name }).click();
  await expect(row(page, "QA")).toContainText("From all of Pernix");
  await change(page, "QA").click();
  await pick(page, "agent", "Codex");
  await expect(field(page, "model")).toHaveText("Agent's own default");
  await save(page);
  await expect(row(page, "QA")).toContainText("Set for this project");
  await change(page, "QA").click();
  await dialog(page)
    .getByRole("button", { name: /^Use default/ })
    .click();
  await expect(row(page, "QA")).toContainText("From all of Pernix");
  await expect(change(page, "QA")).toBeFocused();

  const codex = { agent: "codex", model: null, effort: null };
  expect(sent(fake).map((m) => m.body)).toEqual([
    { role: "qa", entry: { agent: "claude", model: "opus", effort: "high" } },
    { kind: "set-role-agent", role: "qa", entry: codex },
    { kind: "set-role-agent", role: "qa", entry: null },
  ]);
});

test("item: a role is set and cleared; the Coordinator's is the item's own agent", async ({
  fake,
  page,
}) => {
  fake.setItem(itemFor("planned", { id: ID, agent: null, model: null, effort: null }));
  // The item is read after the stream's first resync, so no second read hides a missed frame.
  const releasePage = await hold(page, "ItemPage");
  const releasePanel = await hold(page, "RoleAgents");
  await open(page, fake, `/items/${ID}`);
  await expect.poll(() => fake.requests).toContain("GET /api/system");
  releasePage();
  await expect(page.locator(".px-ihead")).toBeVisible();
  const frame = await page.evaluateHandle(() => ({
    seen: new Promise((ok) => addEventListener("px-project", ok, { once: true })),
  }));
  const entry = { agent: "codex", model: "gpt-5", effort: null };
  fake.setProject(
    "pernix",
    projectView({
      project: "pernix",
      roleAgents: [{ role: "qa", entry, at: 1, by: "human", quote: null }],
    }),
  );
  fake.emitProject("pernix");
  await frame.evaluate(async (f) => void (await f.seen));
  releasePanel();
  await expect(page.locator(".px-roles__row")).toHaveCount(5);
  await expect(row(page, "QA")).toContainText("Codex, gpt-5");
  await expect(row(page, "QA")).toContainText("From the project default");
  await change(page, "Architect").click();
  await pick(page, "model", "Sonnet");
  await save(page);
  await expect(row(page, "Architect")).toContainText("Claude, sonnet");
  await expect(row(page, "Architect")).toContainText("Set on this item");
  await clear(page, "Architect").click();
  await expect(row(page, "Architect")).toContainText("From the built-in default");

  await change(page, "Coordinator").click();
  await expect(field(page, "model")).toHaveText("opus");
  await pick(page, "model", "Opus 5.5");
  await pick(page, "effort", "high");
  await save(page);
  await expect(row(page, "Coordinator")).toContainText("Claude, opus-5.5, effort high");
  await expect(
    row(page, "Coordinator").locator('img[alt="Claude"] ~ [title="high"] svg'),
  ).toBeVisible();
  await clear(page, "Coordinator").click();
  await expect(row(page, "Coordinator")).toContainText("From the built-in default");

  const role = { kind: "set-role-agent", role: "architect", quote: null };
  expect(fake.commands().map((c) => c.body)).toEqual([
    { ...role, entry: { agent: "claude", model: "sonnet", effort: "medium" } },
    { ...role, entry: null },
    { kind: "edit-agent-model", agent: "claude", model: "opus-5.5" },
    { kind: "edit-effort", effort: "high" },
    { kind: "edit-agent-model", agent: null, model: null },
    { kind: "edit-effort", effort: null },
  ]);
});

for (const landed of [false, true])
  test(`a failed save that ${landed ? "landed" : "was lost"}, then back to the first value: the role is as before`, async ({
    fake,
    page,
  }) => {
    const entry = { agent: "claude", model: "sonnet", effort: "medium" } as const;
    const byHuman = { entry, at: 1, by: "human", quote: null } as const;
    fake.setProject(
      "pernix",
      projectView({ project: "pernix", roleAgents: [{ role: "coordinator", ...byHuman }] }),
    );
    fake.setItem(itemFor("planned", { id: ID, agent: null, model: null, effort: null }));
    let fails = (_body: string) => true;
    await page.route(/\/api\/(settings\/role-agents|items\/[^/]+\/commands)$/, async (r) => {
      if (r.request().method() === "GET" || !fails(r.request().postData() ?? ""))
        return r.continue();
      if (landed) await r.fetch();
      await r.abort();
    });
    const refused = async (inDialog: boolean) => {
      if (inDialog) await expect(dialog(page)).toContainText("Couldn't save. Try again.");
      else await expect(page.locator(".px-toasts")).toContainText("Couldn't save. Try again.");
      await expect(dialog(page).getByRole("button", { name: "Save" })).toBeEnabled();
    };
    const failThenBack = async (name: string, inDialog = false) => {
      await change(page, name).click();
      await pick(page, "effort", "high");
      await save(page);
      await refused(inDialog);
      fails = () => false;
      await pick(page, "effort", "medium");
      await save(page);
      await expect(dialog(page)).toHaveCount(0);
    };

    await open(page, fake, "/settings");
    await failThenBack("QA", true);
    await expect(row(page, "QA")).toContainText("Built-in default");
    await page.reload();
    await expect(row(page, "QA")).toContainText("Built-in default");

    for (const [name, from] of [
      ["QA", "From the built-in default"],
      ["Coordinator", "From the project default"],
    ]) {
      fails = () => true;
      await page.goto(`/items/${ID}`);
      await failThenBack(name);
      await page.reload();
      await expect(row(page, name)).toContainText("effort medium");
      await expect(row(page, name)).toContainText(from);
    }

    // The item's own value takes several commands: here the first one lands, a later one fails.
    fake.setItem(itemFor("planned", { id: ID, ...entry }));
    fails = (body) => body.includes('"high"');
    await page.reload();
    await change(page, "Coordinator").click();
    await pick(page, "model", "Opus 5.5");
    await pick(page, "effort", "high");
    await save(page);
    await expect(row(page, "Coordinator")).toContainText("opus-5.5");
    await refused(false);
    fails = () => false;
    await pick(page, "model", "Sonnet");
    await pick(page, "effort", "medium");
    await save(page);
    await expect(dialog(page)).toHaveCount(0);
    await page.reload();
    await expect(row(page, "Coordinator")).toContainText("Claude, sonnet, effort medium");
    await expect(row(page, "Coordinator")).toContainText("Set on this item");
  });

test("item: started locks the Coordinator only; a closed item has no buttons", async ({
  fake,
  page,
}) => {
  fake.setItem(itemFor("in-progress", { id: ID, locks: ["agent", "model", "effort"] }));
  await open(page, fake, `/items/${ID}`);
  await expect(row(page, "Coordinator")).toContainText("Can't change once the item has started.");
  await expect(change(page, "Coordinator")).toHaveCount(0);
  await expect(change(page, "QA")).toBeEnabled();
  fake.setItem(itemFor("done", { id: ID }));
  await page.reload();
  await expect(page.locator(".px-roles__row")).toHaveCount(5);
  await expect(page.locator(".px-roles").getByRole("button")).toHaveCount(0);
});

test("phone: the message of one save does not cover the Save of the next role", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(!isMobile, "the phone layout");
  fake.setSystem(systemSample);
  await page.clock.install();
  await open(page, fake, "/settings");
  await change(page, "QA").click();
  await pick(page, "effort", "high");
  // From here the message stays: only runFor moves the page's clock.
  await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1_000);
  await save(page);
  const toast = page.locator(".px-toast", { hasText: "Agent saved." });
  await expect(toast).toBeVisible();

  await change(page, "Architect").click();
  await page.clock.runFor(100);
  await pick(page, "effort", "high");
  const button = dialog(page).getByRole("button", { name: "Save" });
  const [t, b] = [await toast.boundingBox(), await button.boundingBox()];
  expect(t && b && (t.y + t.height <= b.y || b.y + b.height <= t.y)).toBe(true);
  await button.tap();
  await expect(row(page, "Architect")).toContainText("Set for all of Pernix");
  await expect(toast).toBeVisible();
});

test("every model can be reached in a low window", async ({ fake, page, isMobile }) => {
  test.skip(isMobile, "phones use sheets");
  await page.setViewportSize({ width: 1440, height: 700 });
  await open(page, fake, "/settings");
  const m = agentMatrix();
  const [opus] = m.agents[0].models;
  const models = [1, 2, 3, 4, 5, 6, 7].map((n) => ({ ...opus, id: `m${n}`, label: `Model ${n}` }));
  fake.onAgents(() => ({ status: 200, body: { ...m, agents: [{ ...m.agents[0], models }] } }));
  await change(page, "Architect").click();
  await field(page, "model").click();
  const options = page.getByRole("menuitemradio");
  await expect(options).toHaveCount(9);
  const hidden = await options.evaluateAll((els) =>
    els
      .filter((el) => {
        el.scrollIntoView({ block: "nearest" });
        const r = el.getBoundingClientRect();
        return !el.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
      })
      .map((el) => el.textContent),
  );
  expect(hidden).toEqual([]);
});
