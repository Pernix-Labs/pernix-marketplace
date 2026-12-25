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

/** Wheels to the top. Returns the scroll positions before the wheel and when the page handled its event: `mouse.wheel` does not wait for that. */
async function wheelToTop(page: Page) {
  const before = await page.evaluate(() => {
    const w = window as unknown as { pxWheel: Promise<number> };
    w.pxWheel = new Promise((ok) => addEventListener("wheel", () => ok(scrollY), { once: true }));
    return scrollY;
  });
  await page.mouse.wheel(0, -2000);
  const atEvent = await page.evaluate(
    () => (window as unknown as { pxWheel: Promise<number> }).pxWheel,
  );
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);
  return { before, atEvent };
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

test("the card stays in view and focused while Settings is still loading", async ({
  fake,
  page,
}, info) => {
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
  await emptyBoard(page, fake);
  await page.getByRole("link", { name: "Start a foreman" }).click();
  await expect(card(page)).toBeFocused();
  release();
  await expect(page.getByRole("region", { name: "Items", exact: true })).not.toHaveAttribute(
    "aria-busy",
    "true",
  );
  await expect(card(page)).toBeFocused();
  // The agent list fills the card when it lands: a card still on its skeleton is shorter, and grows up the page.
  await expect(card(page).locator("[aria-busy=true]")).toHaveCount(0);
  const top = (await card(page).boundingBox())?.y;
  // The network rows load after the status: they must not push the card down.
  releaseListen();
  await expect(page.getByRole("button", { name: `Remove ${ADDRS[3]}` })).toBeVisible();
  // Mobile: the whole card must be on screen, not at its exact top.
  if (info.project.name === "mobile") {
    await expect(card(page)).toBeInViewport({ ratio: 1 });
  } else {
    await expect.poll(async () => (await card(page).boundingBox())?.y).toBe(top);
  }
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
  // The first status makes the page longer: one that lands during the wheel ends its scroll early.
  await expect(page.getByRole("region", { name: "Items", exact: true })).not.toHaveAttribute(
    "aria-busy",
    "true",
  );
  await wheelToTop(page);
  await land(page, fake, systemAll);
  await expect(page.getByRole("region", { name: "Items", exact: true })).not.toHaveAttribute(
    "aria-busy",
    "true",
  );
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);
});

test("user scrolls while Settings loads, then the status arrives: scroll stays", async ({
  fake,
  page,
}) => {
  const release = fake.hold("/api/system");
  await emptyBoard(page, fake);
  await page.getByRole("link", { name: "Start a foreman" }).click();
  await expect(card(page)).toBeFocused();
  const { before, atEvent } = await wheelToTop(page);
  // The page sees the wheel before it scrolls: a resize between the scroll and its event pulled the scroll back to the card.
  expect(atEvent).toBeGreaterThanOrEqual(before);
  release();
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
