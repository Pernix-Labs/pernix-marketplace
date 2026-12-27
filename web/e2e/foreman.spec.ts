import type { Page } from "@playwright/test";
import type { AgentEntryView, ListenEntry } from "../src/api";
import { land } from "./clock";
import {
  ASSIGN,
  agentMatrix,
  listenView,
  SYS_NOW,
  systemAll,
  systemHealthy,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const CARD = "Start a foreman";
const card = (page: Page) => page.getByRole("region", { name: CARD, exact: true });

const agent = (name: string, label: string, isDefault = false): AgentEntryView => ({
  name,
  label,
  isDefault,
  expert: name === "claude",
  models: [],
});
const ALL = [
  agent("claude", "Claude", true),
  agent("codex", "Codex"),
  agent("opencode", "OpenCode"),
  agent("agy", "Antigravity"),
];

async function signIn(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
}

async function emptyBoard(page: Page, fake: Fake) {
  fake.setBoard({ entries: [], at: 0 });
  await signIn(page, fake);
  await page.goto("/board");
  await expect(page.getByRole("heading", { name: "No items yet" })).toBeVisible();
}

async function settingsPage(page: Page, fake: Fake) {
  fake.setSystem(systemHealthy);
  await signIn(page, fake);
  await page.goto("/settings");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
}

/** Wheels to the top and returns once the page has handled the event: `mouse.wheel` does not wait for that. Call it on a settled page: a page that grows during the wheel ends its scroll early. */
async function wheelToTop(page: Page) {
  await page.evaluate(() => {
    const w = window as unknown as { pxWheel: Promise<unknown> };
    w.pxWheel = new Promise((ok) => addEventListener("wheel", ok, { once: true }));
  });
  // More than the page is long: a fixed distance fell short where fonts make the page longer.
  await page.mouse.wheel(0, -(await page.evaluate(() => document.documentElement.scrollHeight)));
  await page.evaluate(() =>
    (window as unknown as { pxWheel: Promise<unknown> }).pxWheel.then(() => {}),
  );
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);
}

test("Board button opens Settings, focuses the card and scrolls to it", async ({ fake, page }) => {
  fake.setSystem(systemHealthy);
  await emptyBoard(page, fake);
  await page.getByRole("link", { name: "Start a foreman" }).click();
  await expect(page).toHaveURL(`${fake.url}/settings#start-a-foreman`);
  await expect(card(page)).toBeFocused();
  await expect(card(page)).toBeInViewport();
});

test("Settings ends with the card, and System no longer has it", async ({ fake, page }) => {
  await settingsPage(page, fake);
  await expect(page.locator(".px-set > section").last()).toHaveAccessibleName(CARD);
  await page.goto("/system");
  await expect(page.getByRole("heading", { level: 1, name: "pernixd" })).toBeVisible();
  await expect(card(page)).toHaveCount(0);
});

test("the item button on a waiting start request does the same", async ({ fake, page }) => {
  fake.setSystem(systemHealthy);
  fake.setItem(ASSIGN.requested);
  await signIn(page, fake);
  await page.goto(`/items/${ASSIGN.requested.id}`);
  await page.getByRole("link", { name: "No foreman running?" }).click();
  await expect(card(page)).toBeFocused();
  await expect(card(page)).toBeInViewport();
});

/** Holds the lazy parts of Settings (default agents with AI help, experts) until the returned function runs. */
async function holdLateParts(page: Page, fake: Fake) {
  let open = () => {};
  const gate = new Promise<void>((ok) => (open = ok));
  await page.route(/\/assets\/(RoleDefaults|Experts)-[^/]+\.js$/, async (r) => {
    await gate;
    await r.continue();
  });
  const releaseAi = fake.hold("/api/settings/ai-help");
  return () => {
    open();
    releaseAi();
  };
}

/** Waits until every part of Settings has landed: the page no longer grows. */
async function settled(page: Page) {
  await expect(page.locator(".px-set [aria-busy=true]")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Change AI help agent" })).toBeVisible();
  await expect(page.getByRole("region", { name: "Experts", exact: true })).toBeVisible();
}

test("the card stays in view and focused while Settings is still loading", async ({
  fake,
  page,
}) => {
  const ADDRS = ["10.0.0.11", "10.0.0.12", "10.0.0.13", "10.0.0.14"];
  const entry = (addr: string): ListenEntry => ({
    addr,
    url: `http://${addr}:4417`,
    iface: "en0",
    tailscale: false,
    allowUnencrypted: true,
    state: "serving",
  });
  fake.onListen((method, path) =>
    method === "GET" && path === "/api/settings/listen"
      ? { status: 200, body: { ...listenView(), addrs: ADDRS.map(entry) } }
      : undefined,
  );
  const release = fake.hold("/api/system");
  const releaseListen = fake.hold("/api/settings/listen");
  const releaseLate = await holdLateParts(page, fake);
  await emptyBoard(page, fake);
  // Safari has no scroll anchoring and Chrome's does not always hold: the page must keep the card by itself.
  await page.evaluate(() => {
    document.documentElement.style.overflowAnchor = "none";
  });
  const releaseAgents = fake.hold("/api/agents");
  await page.getByRole("link", { name: "Start a foreman" }).click();
  await expect(card(page)).toBeFocused();
  release();
  await expect(page.getByRole("region", { name: "Items", exact: true })).not.toHaveAttribute(
    "aria-busy",
    "true",
  );
  await expect(card(page)).toBeFocused();
  // The card is still on its own skeleton, which is shorter than the loaded card.
  await expect(card(page).locator("[aria-busy=true]")).toHaveCount(1);
  const top = (await card(page).boundingBox())?.y;
  // Every part lands after this point, the lazy ones and the card's agent list last: none of them may move it, on desktop or phone.
  releaseListen();
  await expect(page.getByRole("button", { name: `Remove ${ADDRS[3]}` })).toBeVisible();
  releaseLate();
  await expect(page.getByRole("button", { name: "Change AI help agent" })).toBeVisible();
  await expect(page.locator(".px-set [aria-busy=true]")).toHaveCount(1);
  releaseAgents();
  await settled(page);
  await expect.poll(async () => (await card(page).boundingBox())?.y).toBe(top);
  await expect(card(page)).toBeFocused();
  await expect(card(page)).toBeInViewport();
});

test("a later poll does not pull the scroll back after the user scrolls", async ({
  fake,
  page,
}) => {
  fake.setSystem(systemHealthy);
  await page.clock.setFixedTime(SYS_NOW);
  await emptyBoard(page, fake);
  await page.getByRole("link", { name: "Start a foreman" }).click();
  await expect(card(page)).toBeFocused();
  // A part that lands during the wheel makes the page longer and ends its scroll early.
  await settled(page);
  await wheelToTop(page);
  await land(page, fake, systemAll);
  await expect(page.getByRole("region", { name: "Items", exact: true })).not.toHaveAttribute(
    "aria-busy",
    "true",
  );
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);
});

test("the card lists the agents, and the command follows the choice", async ({ fake, page }) => {
  fake.onAgents(() => ({ status: 200, body: { ...agentMatrix(), agents: ALL } }));
  await settingsPage(page, fake);
  const picker = card(page).getByRole("button", { name: "Agent", exact: true });
  await expect(picker).toHaveText("Claude");
  await expect(card(page).locator("code").first()).toHaveText(
    "claude --agent pernix:pernix-foreman",
  );
  await picker.click();
  await page.getByRole("menuitemradio", { name: "Antigravity" }).click();
  await expect(card(page).locator("code").first()).toHaveText("agy --agent pernix-foreman");
  await picker.click();
  await page.getByRole("menuitemradio", { name: "OpenCode" }).click();
  await expect(card(page).locator("code").first()).toHaveText("opencode");
  await expect(card(page).getByText("Then type /agents and pick pernix-foreman.")).toBeVisible();
});

test("Codex is disabled with its reason", async ({ fake, page }) => {
  fake.onAgents(() => ({ status: 200, body: { ...agentMatrix(), agents: ALL } }));
  await settingsPage(page, fake);
  await card(page).getByRole("button", { name: "Agent", exact: true }).click();
  const codex = page.getByRole("menuitemradio", { name: /Codex/ });
  await expect(codex).toHaveAttribute("aria-disabled", "true");
  await expect(codex).toContainText("Can't be a foreman: it gets no wake messages.");
});

test("the copy button copies the command, and after a change it copies the new one without the old check", async ({
  fake,
  page,
  context,
}) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  fake.onAgents(() => ({ status: 200, body: { ...agentMatrix(), agents: ALL } }));
  await settingsPage(page, fake);
  await card(page)
    .getByRole("button", { name: "Copy claude --agent pernix:pernix-foreman" })
    .click();
  await expect(card(page).locator(".px-copy--done")).toHaveCount(1);
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(
    "claude --agent pernix:pernix-foreman",
  );
  await card(page).getByRole("button", { name: "Agent", exact: true }).click();
  await page.getByRole("menuitemradio", { name: "Antigravity" }).click();
  await expect(card(page).locator(".px-copy--done")).toHaveCount(0);
  await card(page).getByRole("button", { name: "Copy agy --agent pernix-foreman" }).click();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(
    "agy --agent pernix-foreman",
  );
});

test("the copy button is visible without hover, before and after a copy", async ({
  fake,
  page,
  context,
}) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  fake.onAgents(() => ({ status: 200, body: { ...agentMatrix(), agents: ALL } }));
  await settingsPage(page, fake);
  await page.mouse.move(0, 0);
  const copy = card(page).getByRole("button", {
    name: "Copy claude --agent pernix:pernix-foreman",
  });
  await expect(copy).toHaveCSS("opacity", "1");
  await copy.click();
  await expect(card(page).locator(".px-copy--done")).toHaveCount(1);
  await page.mouse.move(0, 0);
  await expect(copy).toHaveCSS("opacity", "1");
});

test("the OpenCode choice shows the app's OpenCode mark and the picker sits 12 px above the command", async ({
  fake,
  page,
}) => {
  fake.onAgents(() => ({ status: 200, body: { ...agentMatrix(), agents: ALL } }));
  await settingsPage(page, fake);
  await card(page).getByRole("button", { name: "Agent", exact: true }).click();
  await page.getByRole("menuitemradio", { name: "OpenCode" }).click();
  await expect(card(page).locator(".px-select__avatar .px-avatar--opencode")).toBeVisible();
  const picker = await card(page).locator(".px-field__box").boundingBox();
  const cmd = await card(page).locator(".px-foreman__cmd").boundingBox();
  expect(picker && cmd).toBeTruthy();
  expect(Math.round((cmd?.y ?? 0) - ((picker?.y ?? 0) + (picker?.height ?? 0)))).toBe(12);
});

test("the plugin link opens the install section in a new tab", async ({ fake, page }) => {
  fake.onAgents(() => ({ status: 200, body: { ...agentMatrix(), agents: ALL } }));
  await settingsPage(page, fake);
  const link = card(page).getByRole("link", { name: "Install the Pernix plugin for it." });
  await expect(link).toHaveAttribute(
    "href",
    "https://github.com/Pernix-Labs/pernix-marketplace#install",
  );
  await expect(link).toHaveAttribute("target", "_blank");
  await expect(link).toHaveAttribute("rel", "noopener");
});

test.describe("a failed agent read", () => {
  test.use({ noise: /status of 500/ });
  test("shows the error and Retry reads again", async ({ fake, page }) => {
    let calls = 0;
    fake.onAgents(() => {
      calls += 1;
      return calls === 1
        ? { status: 500, body: { error: { code: "unavailable", message: "x" } } }
        : { status: 200, body: { ...agentMatrix(), agents: ALL } };
    });
    await settingsPage(page, fake);
    await expect(card(page).getByText("Can't load the agent list")).toBeVisible();
    await card(page).getByRole("button", { name: "Retry" }).click();
    await expect(card(page).getByRole("button", { name: "Agent", exact: true })).toHaveText(
      "Claude",
    );
  });
});
