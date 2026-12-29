import type { Page } from "@playwright/test";
import type { MatrixSource, SystemStatus } from "../src/api";
import { advance, land } from "./clock";
import {
  MATRIX_REASON,
  notTailscaleEntry,
  ORCA_SOCKET,
  ORCA_STATES,
  PUSH_COMMAND,
  PUSH_REASON,
  SYS_COMMAND,
  SYS_NOW,
  systemAll,
  systemFields,
  systemFootprint,
  systemHealthy,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const NOT_TAILSCALE =
  "Not on Tailscale now. To use it on this network, remove it and add it again with unencrypted connections allowed.";

const SYSTEM = "GET /api/system";

async function open(
  page: Page,
  fake: Fake,
  s: SystemStatus,
  clock: "fixed" | "installed" = "fixed",
  path: "/system" | "/settings" = "/system",
) {
  fake.setSystem(s);
  if (clock === "fixed") await page.clock.setFixedTime(SYS_NOW);
  else await page.clock.install({ time: SYS_NOW });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  if (path === "/system") {
    await expect(page.getByRole("heading", { level: 1, name: "pernixd" })).toBeVisible();
    await expect(card(page, "Daemon")).toBeVisible();
  } else await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
}

const card = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const kv = (page: Page, c: string, k: string) =>
  card(page, c)
    .locator(".px-sys__kv", { has: page.locator("dt", { hasText: k }) })
    .locator("dd");
const limitField = (page: Page) => page.getByRole("textbox", { name: "In-progress limit" });
const limitRow = (page: Page) => page.getByRole("listitem").filter({ has: limitField(page) });
const banner = (page: Page, title: string) => page.locator(".px-banner", { hasText: title });
const toast = (page: Page) => page.locator(".px-toast");
const main = (page: Page) => page.locator("main");

test("12 Healthy: header, cards, repos, no settings, no banner and no Agent list row", async ({
  fake,
  page,
  isMobile,
}) => {
  await open(page, fake, systemHealthy);
  await expect(page.locator(".px-sys__eyebrow")).toHaveText("System");
  await expect(page.locator(".px-sys__meta")).toHaveText(
    isMobile ? "Checked 0 s ago" : "Checked 0 s ago · refreshes every 5 s",
  );
  await expect(card(page, "Daemon").locator(".px-sys__word")).toHaveText("Healthy");
  await expect(kv(page, "Daemon", "Version")).toHaveText("0.1.0 · 3f9a01c");
  await expect(kv(page, "Daemon", "Up since")).toHaveText(/ · 3 d 4 h$/);
  await expect(kv(page, "Daemon", "Web UI")).toHaveText("127.0.0.1:4417");
  await expect(kv(page, "Daemon", "Starts at login")).toHaveText("Yes · launchd");
  await expect(card(page, "Orca").locator(".px-sys__word")).toHaveText("Connected");
  await expect(kv(page, "Orca", "Runtime socket")).toHaveText("Answering");
  await expect(kv(page, "Orca", "Last read")).toHaveText("1 s ago");
  await expect(kv(page, "Orca", "Terminals")).toHaveText("14");
  await expect(kv(page, "Orca", "Projects")).toHaveText("3");
  await expect(kv(page, "Orca", "Agent list")).toHaveCount(0);
  await expect(card(page, "Sync").locator(".px-sys__word")).toHaveText("Up to date");
  await expect(kv(page, "Sync", "Repos scanned")).toHaveText("2 of 3 · 1 skipped");
  await expect(kv(page, "Sync", "Your logins")).toHaveText("octo, octo-work");
  for (const name of ["Items", "Auto Merge default", "Auto Approve default"])
    await expect(card(page, name)).toHaveCount(0); // R6.2: settings live on /settings
  await expect(page.locator(".px-banner")).toHaveCount(0);
  const repos = page.getByRole("region", { name: /^Repos/ });
  await expect(repos.locator(".px-badge")).toHaveText("3");
  if (isMobile) {
    await expect(repos.locator("li")).toHaveCount(3);
    await expect(repos.locator("table")).toHaveCount(0);
  } else {
    await expect(repos.locator("tbody tr")).toHaveCount(3);
    await expect(repos.locator("tbody tr").first().locator("td")).toHaveText([
      "acme/widgets",
      "Core Platform",
      "octo",
      "40 s ago",
      "3 min ago",
      "12",
      "In sync",
    ]);
  }
  await expect(repos.locator(".px-sys__word")).toHaveText([
    "In sync",
    "Local commits only",
    "Skipped: not a git repo",
  ]);
  await expect(main(page)).not.toContainText(/embedded|orca-install|\/scratch\/clones/);
  const width = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(width).toBeLessThanOrEqual(page.viewportSize()?.width ?? 0);
});

test("host, socket, terminals with items present and absent", async ({ fake, page }) => {
  const h1 = page.getByRole("heading", { level: 1 });
  await open(page, fake, systemHealthy);
  await expect(h1).toHaveText("pernixd");
  await expect(kv(page, "Orca", "Runtime socket")).toHaveText("Answering");
  await expect(kv(page, "Orca", "Terminals")).toHaveText("14");
  await open(page, fake, systemFields);
  await expect(h1).toHaveText("pernixd on build-mac");
  const socket = kv(page, "Orca", "Runtime socket");
  await expect(socket).toHaveText(`${ORCA_SOCKET} · Answering`);
  await expect(socket).toHaveClass(/px-sys__mono/);
  await expect(kv(page, "Orca", "Terminals")).toHaveText("14 · 5 with Pernix items");
  await page.setViewportSize({ width: 320, height: 900 });
  await expect
    .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
    .toBeLessThanOrEqual(320);
  // The page switches to its phone layout by script after the resize: read until it has.
  await expect
    .poll(async () => {
      const box = await socket.boundingBox();
      return (box?.x ?? 0) + (box?.width ?? Infinity);
    })
    .toBeLessThanOrEqual(320);
  await open(page, fake, {
    ...systemFields,
    orca: { ...systemFields.orca, state: ORCA_STATES.unavailable },
  });
  await expect(socket).toHaveText(`${ORCA_SOCKET} · No answer since 14:31`);
});

test("12 Degraded: push banner + Retry push, every repo state, CI rows and one CI banner per command", async ({
  fake,
  page,
}) => {
  await open(page, fake, systemAll);
  const push = banner(page, "Push to acme/push is failing");
  await expect(push).toContainText(
    `${PUSH_REASON}. Items are saved and committed here; your other machine sees them after the next push.`,
  );
  await expect(card(page, "Sync").locator(".px-sys__word")).toHaveText("5 repos failing");
  await expect(kv(page, "Sync", "Waiting to push")).toHaveText("7 commits");
  const repos = page.getByRole("region", { name: /^Repos/ });
  await expect(repos.locator(".px-sys__word")).toHaveText([
    "In sync",
    "Local commits only",
    "Push failing",
    "Push needs your login",
    "Fetch failing",
    "Fetch needs your login",
    "Not on the board",
    "Skipped: not a git repo",
    "Can't read this repo",
  ]);
  for (const line of [
    "CI checking · 4 items · last read 2 min ago · next in 30 s",
    "CI GitHub not reachable",
    /CI paused by GitHub until \d\d:\d\d/,
    "CI can't sign in",
    "CI GitHub CLI missing · 4 items · last read never",
    "CI some PRs not visible",
    "CI unreadable answer from GitHub",
    PUSH_COMMAND,
    "network unreachable. You don't see changes from your other machine.",
  ])
    await expect(repos).toContainText(line);
  const ci = page.locator(".px-sys__ci");
  await expect(ci).toHaveCount(1);
  await expect(ci.locator(".px-banner__title")).toHaveText(
    "CI checks can't be read for acme/pushlogin, acme/fetch",
  );
  await expect(ci).toContainText("Items keep their last CI result. To fix it:");
  await expect(ci.locator(".px-code")).toHaveText(SYS_COMMAND);

  await push.getByRole("button", { name: "Retry push" }).click();
  await expect(toast(page)).toContainText("Sync started for acme/push.");
  expect(fake.mutations().filter((m) => m.path === "/api/repos/sync")).toEqual([
    expect.objectContaining({
      method: "POST",
      body: { repo: "acme/push" },
      key: expect.any(String),
    }),
  ]);
});

test("it_432d0be173: an unreadable repo shows its reason and Try again", async ({ fake, page }) => {
  await open(page, fake, systemAll);
  const row = page.locator("tbody tr, .px-sys__list li", { hasText: "acme/broken" });
  await expect(row.getByText("index.json is not valid JSON")).toBeVisible();
  const again = page.getByRole("button", { name: /^Try again/ });
  await expect(again).toHaveCount(1);
  await row.getByRole("button", { name: "Try again to read acme/broken" }).click();
  await expect(toast(page)).toContainText("Pernix tries to open acme/broken again.");
  expect(fake.mutations().filter((m) => m.path === "/api/repos/sync")).toEqual([
    expect.objectContaining({ body: { repo: "acme/broken" } }),
  ]);
});

test("review 2 F3: Retry push and Retry (Orca) retry once with the same key on a dropped reply", async ({
  fake,
  page,
}) => {
  await open(page, fake, {
    ...systemAll,
    orca: { ...systemAll.orca, state: ORCA_STATES.unavailable },
  });
  for (const [route, title, button, done] of [
    [
      "POST /api/repos/sync",
      "Push to acme/push is failing",
      "Retry push",
      "Sync started for acme/push.",
    ],
    ["POST /api/orca/read-now", "Orca is not answering", "Retry", "Orca read requested."],
  ] as const) {
    fake.dropNext(route);
    await banner(page, title).getByRole("button", { name: button }).click();
    await expect(toast(page).filter({ hasText: done })).toBeVisible();
    const sent = fake.mutations().filter((m) => m.path === route.split(" ")[1]);
    expect(sent).toHaveLength(2);
    expect(sent[1].key).toBe(sent[0].key);
  }
});

test("12 Orca disconnected: banner + Retry, Not reachable, no answer since, terminals unknown", async ({
  fake,
  page,
}) => {
  await open(page, fake, {
    ...systemHealthy,
    orca: { ...systemHealthy.orca, state: ORCA_STATES.unavailable },
  });
  const b = banner(page, "Orca is not answering");
  await expect(b).toContainText(
    "The board and the CLI keep working. Liveness shows the last known state and start requests wait until Orca is back.",
  );
  await expect(card(page, "Orca").locator(".px-sys__word")).toHaveText("Not reachable");
  await expect(kv(page, "Orca", "Runtime socket")).toHaveText("No answer since 14:31");
  await expect(kv(page, "Orca", "Last good read")).toHaveText("0 s ago");
  await expect(kv(page, "Orca", "Terminals")).toHaveText("Unknown");
  await expect(kv(page, "Orca", "Projects")).toHaveText("3 · from the last read");
  await b.getByRole("button", { name: "Retry" }).click();
  await expect(toast(page)).toContainText("Orca read requested.");
  expect(fake.mutations().filter((m) => m.path === "/api/orca/read-now")).toHaveLength(1);
});

test("Orca too old: Needs an update with its caption", async ({ fake, page }) => {
  await open(page, fake, {
    ...systemHealthy,
    orca: { ...systemHealthy.orca, state: ORCA_STATES.unsupported },
  });
  await expect(card(page, "Orca").locator(".px-sys__word")).toHaveText("Needs an update");
  await expect(card(page, "Orca")).toContainText(
    "Orca 0.9.0 lacks what Pernix reads. Update Orca; the board and the CLI keep working.",
  );
  await expect(page.locator(".px-banner")).toHaveCount(0);
});

test("Orca lists cut short and no repo synced: plain words, no success claims", async ({
  fake,
  page,
}) => {
  const partial = [
    { method: "terminal-list", reason: "partial", shown: 5, total: 40 },
    { method: "worktree-ps", reason: "partial", shown: 3, total: null },
  ];
  await open(page, fake, {
    ...systemHealthy,
    orca: {
      ...systemHealthy.orca,
      state: { degraded: { ...ORCA_STATES.degraded.degraded, partial } },
    },
    sync: {
      ...systemHealthy.sync,
      reposScanned: 0,
      lastPush: null,
      lastFetch: null,
      ownLogins: [],
    },
    repos: systemHealthy.repos.map((r) => ({ ...r, state: "needs-login" as const })),
  });
  await expect(card(page, "Orca").locator(".px-sys__word")).toHaveText("Some lists incomplete");
  await expect(card(page, "Orca")).toContainText(
    "Orca sent only part of the terminal list and the worktree list.",
  );
  await expect(card(page, "Sync").locator(".px-sys__word")).toHaveText("Needs a GitHub login");
  await expect(card(page, "Sync")).not.toContainText("needs-login");
});

test("Orca left out other hosts: Connected with one plain line; Sync names the login gap", async ({
  fake,
  page,
}) => {
  await open(page, fake, {
    ...systemHealthy,
    orca: {
      ...systemHealthy.orca,
      state: { connected: { ...ORCA_STATES.connected.connected, unreadHosts: 2 } },
    },
    repos: systemHealthy.repos.map((r, i) =>
      i === 0 ? { ...r, state: "needs-login" as const } : r,
    ),
  });
  await expect(card(page, "Orca").locator(".px-sys__word")).toHaveText("Connected");
  await expect(card(page, "Orca")).toContainText("Terminals on 2 other hosts were not read.");
  await expect(card(page, "Orca")).not.toContainText("incomplete");
  await expect(card(page, "Sync").locator(".px-sys__word")).toHaveText(
    "2 repos up to date, 1 needs a GitHub login",
  );
});

for (const [source, title] of [
  ["agents-only", "Orca did not list models for every agent"],
  ["stale", "Showing the agent list from the last Orca read"],
  ["unavailable", "No agent list from Orca yet"],
] as const satisfies [MatrixSource, string][])
  test(`Agent list row when the matrix is ${title}; never a mode name`, async ({ fake, page }) => {
    await open(page, fake, {
      ...systemHealthy,
      agents: { source, readAt: SYS_NOW, reason: MATRIX_REASON },
    });
    const row = kv(page, "Orca", "Agent list");
    await expect(row).toContainText(title);
    await expect(row).toContainText(`Details: ${MATRIX_REASON}`);
    await expect(main(page)).not.toContainText(/\b(agents-only|stale|unavailable)\b/);
  });

test("12 Loading: skeleton cards and Checking…", async ({ fake, page }) => {
  fake.setSystem(systemHealthy);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  const release = fake.hold("/api/system");
  await page.goto("/system");
  await expect(page.locator(".px-sys__meta")).toHaveText("Checking…");
  await expect(page.locator(".px-sys__cards .px-skel").first()).toBeVisible();
  await expect(page.getByRole("button", { name: "Copy report" })).toBeDisabled();
  release();
  await expect(card(page, "Daemon")).toBeVisible();
});

test("12 Daemon unreachable: shell error page", async ({ fake, page }) => {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  fake.down(true);
  await page.goto("/system");
  await expect(page.getByRole("heading", { name: "Can't reach pernixd" })).toBeVisible();
  await expect(page.locator(".px-sys__cards")).toHaveCount(0);
});

test("read failure keeps the last check with Retry (CL34)", async ({ fake, page }) => {
  await open(page, fake, systemHealthy, "installed");
  await page.route("**/api/system", (r) => r.abort());
  await advance(page, fake, 5_000);
  const b = banner(page, "Can't refresh system status");
  await expect(b).toContainText("Showing the check from 5 s ago.");
  await expect(kv(page, "Daemon", "Version")).toHaveText("0.1.0 · 3f9a01c");
  await page.unroute("**/api/system");
  await b.getByRole("button", { name: "Retry" }).click();
  await expect(b).toHaveCount(0);
});

test("poll (design gate ruling): every 5 s while visible and focused; none after hide or blur; resumes on return", async ({
  fake,
  page,
}) => {
  await open(page, fake, systemHealthy, "installed");
  const reads = () => fake.replies(SYSTEM);
  // fake.replies counts a reply when sent, but the page arms its next 5 s timer only after it
  // renders that reply. So each poll serves a new build and the test waits until it is shown.
  let build = 0;
  const next = () =>
    fake.setSystem({ ...systemHealthy, daemon: { ...systemHealthy.daemon, build: `p${++build}` } });
  const shown = () => expect(kv(page, "Daemon", "Version")).toHaveText(`0.1.0 · p${build}`);
  await expect.poll(reads).toBeGreaterThanOrEqual(1);
  // live.ts reads /api/system once at ready; let that settle before counting.
  await advance(page, fake, 1);
  let n = reads();
  next();
  await advance(page, fake, 5_000);
  await expect.poll(reads).toBe(n + 1);
  await shown();
  next();
  await advance(page, fake, 5_000);
  await expect.poll(reads).toBe(n + 2);

  await page.evaluate(() => dispatchEvent(new Event("blur")));
  n = reads();
  await advance(page, fake, 20_000);
  expect(reads()).toBe(n);
  await page.evaluate(() => dispatchEvent(new Event("focus")));
  await expect.poll(reads).toBe(n + 1);

  const setVisibility = (state: "hidden" | "visible") =>
    page.evaluate((s) => {
      Object.defineProperty(document, "visibilityState", { configurable: true, get: () => s });
      document.dispatchEvent(new Event("visibilitychange"));
    }, state);
  await setVisibility("hidden");
  n = reads();
  await advance(page, fake, 20_000);
  expect(reads()).toBe(n);
  next();
  await setVisibility("visible");
  await expect.poll(reads).toBe(n + 1);
  await shown();
  next();
  await advance(page, fake, 5_000);
  await expect.poll(reads).toBe(n + 2);

  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Board" }).click();
  await expect(page).toHaveURL(/\/board$/);
  n = reads();
  await advance(page, fake, 20_000);
  expect(reads()).toBe(n);
});

test("Copy report copies the shown values only", async ({ fake, page }) => {
  await open(page, fake, systemAll);
  await page.getByRole("button", { name: "Copy report" }).click();
  await expect(toast(page)).toContainText("Report copied.");
  const text = await page.evaluate(() => navigator.clipboard.readText());
  for (const s of [
    "Daemon: Healthy",
    "Version: 0.1.0 · 3f9a01c",
    "In progress: 3 of 5 items",
    PUSH_REASON,
  ])
    expect(text).toContain(s);
  expect(text).not.toMatch(/orca-install|\/scratch\/clones|embedded|pernix_session|cookie/i);
  expect(text).not.toContain(PUSH_COMMAND);
  expect(text).toContain("Push needs your login");
});

test("Copy report failure toast", async ({ fake, page }) => {
  await open(page, fake, systemHealthy);
  await page.evaluate(() => {
    navigator.clipboard.writeText = () => Promise.reject(new Error("denied"));
    document.execCommand = () => false;
  });
  await page.getByRole("button", { name: "Copy report" }).click();
  await expect(toast(page)).toContainText("Couldn't copy the report.");
});

test("in-progress limit row absent without inProgress", async ({ fake, page }) => {
  await open(page, fake, { ...systemHealthy, inProgress: undefined }, "fixed", "/settings");
  await expect(page.getByRole("textbox", { name: "Cards per column" })).toBeEnabled();
  await expect(limitField(page)).toHaveCount(0);
});

test("F5: a Settings read failure after a good read shows the check age, not a load error (R6)", async ({
  fake,
  page,
}) => {
  await open(page, fake, systemHealthy, "installed", "/settings");
  await expect(limitRow(page)).toContainText("Now: 3.");
  await page.route("**/api/system", (r) => r.abort());
  await advance(page, fake, 5_000);
  const b = limitRow(page).getByRole("alert");
  await expect(b).toHaveText("Can't refresh the limit.");
  await expect(limitRow(page)).toContainText("Showing the check from 5 s ago.");
  await expect(limitRow(page)).toContainText("Now: 3.");
  await expect(limitField(page)).toHaveValue("5");
  await page.unroute("**/api/system");
  await limitRow(page).getByRole("button", { name: "Retry in-progress limit" }).click();
  await expect(b).toHaveCount(0);
});

test("R7.5: the limit row shows each read's count and limit (F11)", async ({ fake, page }) => {
  await open(page, fake, systemHealthy, "installed", "/settings");
  await expect(limitRow(page)).toContainText("Now: 3.");
  await land(page, fake, { ...systemHealthy, inProgress: { count: 4, limit: 6 } });
  await expect(limitRow(page)).toContainText("Now: 4.");
  await expect(limitField(page)).toHaveValue("6");
});

test("Checked <age> keeps counting while the poll is paused (F5)", async ({ fake, page }) => {
  await open(page, fake, systemHealthy, "installed");
  await expect(page.locator(".px-sys__meta")).toContainText("Checked 0 s ago");
  await page.evaluate(() => dispatchEvent(new Event("blur")));
  await advance(page, fake, 60_000);
  await expect(page.locator(".px-sys__meta")).toContainText(/Checked (59 s|1 min) ago/);
});

test("12 mobile repo rows: Never pushed, Push failed <age> (F9)", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(!isMobile, "mobile list only");
  await open(page, fake, systemAll);
  const rows = page.getByRole("region", { name: /^Repos/ }).locator("li");
  await expect(rows.filter({ hasText: "acme/gadgets" })).toContainText("Never pushed · fetched");
  await expect(rows.filter({ hasText: /^acme\/push(?!login)/ })).toContainText(
    "Push failed 40 s ago · fetched",
  );
  await expect(rows.first()).toContainText("Pushed 40 s ago · fetched");
  await expect(page.locator("main")).not.toContainText("Pushed Not pushed");
});

const footer = (page: Page) => page.getByRole("region", { name: "Footprint", exact: true });
const SLOWED = "Reading Orca less often since 14:31 to stay under target";
const RESTORED = "Reading Orca at the normal rate again since 15:02";

test("footprint footer: DS12 rows below the repos, in the copy report", async ({ fake, page }) => {
  await open(page, fake, systemFootprint("normal"));
  const f = footer(page);
  await expect(f.locator("dt")).toHaveText(["CPU", "Memory", "Idle tick", "In memory"]);
  await expect(f.locator("dd")).toHaveText([
    "0.04 % of a core",
    "21 MB",
    "0 allocations",
    "174 items · cold scan 38 ms",
  ]);
  const repos = await page.getByRole("region", { name: /^Repos/ }).boundingBox();
  const box = await f.boundingBox();
  expect(box && repos && box.y >= repos.y + repos.height).toBe(true);
  await page.getByRole("button", { name: "Copy report" }).click();
  await expect(toast(page)).toContainText("Report copied.");
  // Chromium on Windows turns LF into CRLF on clipboard write. The report itself uses LF.
  const text = (await page.evaluate(() => navigator.clipboard.readText())).replace(/\r\n/g, "\n");
  expect(text).toContain("\nFootprint\nCPU: 0.04 % of a core · target under 0.20 %\n");
});

test("footprint footer absent for a daemon that does not send it", async ({ fake, page }) => {
  await open(page, fake, systemHealthy);
  await expect(page.getByRole("region", { name: /^Repos/ })).toBeVisible();
  await expect(footer(page)).toHaveCount(0);
});

for (const [fp, cpu, rate] of [
  ["slowed", "0.21", SLOWED],
  ["restored", "0.04", RESTORED],
] as const)
  test(`footprint footer ${fp}: measurements only, the copy report keeps targets and rate`, async ({
    fake,
    page,
  }) => {
    await open(page, fake, systemFootprint(fp));
    await expect(footer(page)).toHaveText(
      `FootprintCPU${cpu} % of a coreMemory21 MBIdle tick0 allocationsIn memory174 items · cold scan 38 ms`,
    );
    await expect(page.locator(".px-banner")).toHaveCount(0);
    await page.getByRole("button", { name: "Copy report" }).click();
    await expect(toast(page)).toContainText("Report copied.");
    const text = await page.evaluate(() => navigator.clipboard.readText());
    expect(text).toContain(`CPU: ${cpu} % of a core · target under 0.20 %`);
    expect(text).toContain(rate);
  });

test("Listening on: added addresses read-only with states, no controls (R7.2)", async ({
  fake,
  page,
}) => {
  await open(page, fake, {
    ...systemHealthy,
    daemon: {
      ...systemHealthy.daemon,
      listen: [
        {
          addr: "100.101.102.103",
          url: "http://100.101.102.103:4417",
          iface: "utun4 Tailscale",
          tailscale: true,
          allowUnencrypted: false,
          state: "serving",
        },
        {
          addr: "192.168.1.20",
          url: "http://192.168.1.20:4417",
          iface: "en0",
          tailscale: false,
          allowUnencrypted: true,
          state: "addr-in-use",
        },
        notTailscaleEntry,
      ],
    },
  });
  const list = card(page, "Listening on");
  await expect(list.locator("li")).toHaveText([
    "100.101.102.103:4417utun4 Tailscale · Serving",
    "192.168.1.20:4417en0 · Port in use, retrying",
    `100.101.102.103:4417en0 · ${NOT_TAILSCALE}`,
  ]);
  await expect(list.getByRole("button")).toHaveCount(0);
  await expect(list.getByRole("textbox")).toHaveCount(0);
});

test("Listening on is absent when no address is added", async ({ fake, page }) => {
  await open(page, fake, systemHealthy);
  await expect(card(page, "Listening on")).toHaveCount(0);
});
