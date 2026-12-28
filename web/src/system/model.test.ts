import { describe, expect, test } from "vitest";
import {
  ciView,
  FETCH_COMMAND,
  ORCA_STATES,
  PUSH_COMMAND,
  PUSH_REASON,
  REPO_STATES,
  SYS_COMMAND,
  SYS_NOW,
  systemAll,
  systemHealthy,
  systemProjects,
} from "../../e2e/fake/fixtures";
import type { CiRecState, MatrixSource, RepoRow, SystemStatus } from "../api";
import { notice as matrixNotice } from "../assign/matrix";
import { dayTimeText } from "../assign/model";
import {
  ciBanners,
  ciText,
  LIMIT_ERROR,
  limitValue,
  notice,
  orcaText,
  projectOf,
  repoCells,
  reportText,
  repoText,
  sections,
  syncWord,
} from "./model";

const NOW = SYS_NOW;
const SOURCES: Record<MatrixSource, true> = {
  orca: true,
  "agents-only": true,
  stale: true,
  unavailable: true,
};
const MODES = Object.keys(SOURCES) as MatrixSource[];

describe("repoText", () => {
  test("every RepoState (CL23-CL27 and framed states)", () => {
    expect(REPO_STATES.map((r) => repoText(r.state, r.repo))).toEqual([
      { word: "In sync", tone: "ok" },
      { word: "Local commits only", tone: "info" },
      { word: "Push failing", tone: "bad", detail: PUSH_REASON },
      {
        word: "Push needs your login",
        tone: "bad",
        detail: "Run this in a terminal:",
        command: PUSH_COMMAND,
      },
      {
        word: "Fetch failing",
        tone: "bad",
        detail: "network unreachable. You don't see changes from your other machine.",
      },
      {
        word: "Fetch needs your login",
        tone: "bad",
        detail: "Run this in a terminal:",
        command: FETCH_COMMAND,
      },
      {
        word: "Not on the board",
        tone: "warn",
        detail: "Bind a GitHub login: pernix repo login acme/nologin",
      },
      { word: "Skipped: not a git repo", tone: "muted" },
      { word: "Can't read this repo", tone: "bad", detail: "index.json is not valid JSON" },
    ]);
  });
});

describe("ciText", () => {
  test("every CiRecState (CL28)", () => {
    const words: Record<CiRecState, string> = {
      polling: "checking",
      offline: "GitHub not reachable",
      "rate-limited": "paused by GitHub until 14:55",
      "auth-failed": "can't sign in",
      "gh-stalled": "GitHub CLI did not answer",
      "gh-missing": "GitHub CLI missing",
      "no-access": "some PRs not visible",
      "bad-output": "unreadable answer from GitHub",
    };
    const until = new Date(2026, 10, 13, 14, 55).getTime();
    for (const [state, word] of Object.entries(words))
      expect(ciText(ciView(state as CiRecState, { until }), NOW)).toBe(
        `CI ${word} · 4 items · last read 2 min ago · next in 30 s`,
      );
  });
  test("never read, no next poll, one item, rate limit without an end", () => {
    expect(ciText(ciView("rate-limited", { lastOk: null, next: null, items: 1 }), NOW)).toBe(
      "CI paused by GitHub · 1 item · last read never",
    );
  });
});

describe("orcaText", () => {
  const o = (state: SystemStatus["orca"]["state"]) =>
    orcaText({ ...systemHealthy.orca, state }, NOW);
  test("connected and degraded read as Connected, socket answering (CL30, CL31)", () => {
    for (const s of [ORCA_STATES.connected, ORCA_STATES.degraded]) {
      const t = o(s);
      expect(t.word).toBe("Connected");
      expect(t.caption).toBeUndefined();
      expect(t.socket.v).toBe("Answering");
      expect(t.read.k).toBe("Last read");
      expect(t.terminals).toBe("14");
    }
    expect(o(ORCA_STATES.connected).read.v).toBe("1 s ago");
  });
  test("a cut-short list is not Connected: says which lists, in plain words", () => {
    const partial = [
      { method: "terminal-list", reason: "partial", shown: 5, total: 40 },
      { method: "worktree-ps", reason: "partial", shown: 3, total: null },
    ];
    const t = o({ degraded: { ...ORCA_STATES.degraded.degraded, partial } });
    expect(t.word).toBe("Some lists incomplete");
    expect(t.tone).toBe("warn");
    expect(t.caption).toBe("Orca sent only part of the terminal list and the worktree list.");
    expect(t.read).toEqual({ k: "Last read", v: "2 s ago" });
    const one = o({ degraded: { ...ORCA_STATES.degraded.degraded, partial: [partial[0]] } });
    expect(one.caption).toBe("Orca sent only part of the terminal list.");
  });
  test("hosts whose terminals were not read: still Connected, one plain line (ruling O2)", () => {
    const two = o({ connected: { ...ORCA_STATES.connected.connected, unreadHosts: 2 } });
    expect(two).toMatchObject({ word: "Connected", tone: "ok" });
    expect(two.caption).toBe("Terminals on 2 other hosts were not read.");
    expect(o(ORCA_STATES.connected).caption).toBeUndefined();
    const partial = [{ method: "terminal-list", reason: "partial", shown: 5, total: 40 }];
    const cut = o({ degraded: { ...ORCA_STATES.degraded.degraded, partial, unreadHosts: 1 } });
    expect(cut.word).toBe("Some lists incomplete");
    expect(cut.caption).toBe(
      "Orca sent only part of the terminal list. Terminals on 1 other host were not read.",
    );
    const slow = o({ degraded: { ...ORCA_STATES.degraded.degraded, unreadHosts: 1 } });
    expect(slow).toMatchObject({
      word: "Connected",
      caption: "Terminals on 1 other host were not read.",
    });
  });
  test("unsupported needs an update and names the version", () => {
    const t = o(ORCA_STATES.unsupported);
    expect(t.word).toBe("Needs an update");
    expect(t.caption).toBe(
      "Orca 0.9.0 lacks what Pernix reads. Update Orca; the board and the CLI keep working.",
    );
    expect(t.read).toEqual({ k: "Last good read", v: "0 s ago" });
    expect(o({ unsupported: { appVersion: null, reasons: [] } }).caption).toMatch(/^Orca lacks/);
  });
  test("unavailable: not reachable, no answer since HH:MM, terminals unknown", () => {
    const t = o(ORCA_STATES.unavailable);
    expect(t.word).toBe("Not reachable");
    expect(t.socket.v).toBe("No answer since 14:31");
    expect(t.terminals).toBe("Unknown");
    expect(
      orcaText({ ...systemHealthy.orca, state: ORCA_STATES.unavailable, lastGoodRead: null }, NOW)
        .read.v,
    ).toBe("Never");
  });
  test("R4.2, R4.3: socket path and terminals with items, present and absent, every state", () => {
    const sock = "/scratch/orca.sock";
    const want = {
      connected: ["Answering", "14 · 5 with Pernix items"],
      degraded: ["Answering", "14 · 5 with Pernix items"],
      unsupported: ["Answering", "14 · 5 with Pernix items"],
      unavailable: ["No answer since 14:31", "Unknown"],
    } as const;
    for (const [k, [socket, terminals]] of Object.entries(want)) {
      const state = ORCA_STATES[k as keyof typeof want];
      const t = orcaText(
        { ...systemHealthy.orca, state, socket: sock, terminalsWithItems: 5 },
        NOW,
      );
      expect(t.socket.v).toBe(`${sock} · ${socket}`);
      expect(t.socket.mono).toBe(true);
      expect(t.terminals).toBe(terminals);
      const bare = o(state);
      expect(bare.socket.v).toBe(socket);
      expect(bare.socket.mono).toBe(false);
      expect(bare.terminals).toBe(k === "unavailable" ? "Unknown" : "14");
    }
  });
});

describe("sections", () => {
  test("Up since matches assign/model dayTimeText (F15: Sept, not Sep)", () => {
    const sept = new Date(2026, 8, 14, 9, 5).getTime();
    const d = { ...systemHealthy.daemon, uptimeMs: 3_600_000 };
    const s = sections({ ...systemHealthy, daemon: d }, sept + d.uptimeMs, sept + d.uptimeMs);
    expect(s[0].rows.find((r) => r.k === "Up since")?.v).toBe(`${dayTimeText(sept)} · 1 h 0 min`);
    expect(dayTimeText(sept)).toBe("14 Sept 09:05");
  });
  test("Up since stays at the read's start and the duration grows with the clock", () => {
    const d = { ...systemHealthy.daemon, uptimeMs: 3_600_000 };
    const upSince = (now: number) =>
      sections({ ...systemHealthy, daemon: d }, now, NOW)[0].rows.find((r) => r.k === "Up since")
        ?.v;
    expect(upSince(NOW)).toBe(`${dayTimeText(NOW - 3_600_000)} · 1 h 0 min`);
    expect(upSince(NOW + 7_200_000)).toBe(`${dayTimeText(NOW - 3_600_000)} · 3 h 0 min`);
  });
  test("Version shows the build only when it says more than v plus the version", () => {
    const version = (build: string) =>
      sections({ ...systemHealthy, daemon: { ...systemHealthy.daemon, build } }, NOW, NOW)[0]
        .rows[0].v;
    expect(version("v0.1.0")).toBe("0.1.0");
    expect(version("0.1.0")).toBe("0.1.0");
    expect(version("dev")).toBe("0.1.0 · dev");
    expect(version("3f9a01c")).toBe("0.1.0 · 3f9a01c");
  });
  test("12 Healthy cards", () => {
    const [d, o, s] = sections(systemHealthy, NOW, NOW);
    expect(d.word).toBe("Healthy");
    expect(d.rows.map((r) => [r.k, r.v])).toEqual([
      ["Version", "0.1.0 · 3f9a01c"],
      ["Up since", expect.stringMatching(/^\d+ [A-Z][a-z]{2} \d\d:\d\d · 3 d 4 h$/)],
      ["Web UI", "127.0.0.1:4417"],
      ["CLI socket", "/scratch/pernixd.sock"],
      ["Starts at login", "Yes · launchd"],
    ]);
    expect(o.rows.map((r) => r.k)).toEqual([
      "Runtime socket",
      "Last read",
      "Terminals",
      "Projects",
    ]);
    expect(s.word).toBe("Up to date");
    expect(s.rows.map((r) => r.v)).toEqual([
      "2 of 3 · 1 skipped",
      "40 s ago",
      "3 min ago",
      "0 commits",
      "octo, octo-work",
    ]);
  });
  test("failing repos count on the Sync card; Orca down reads from the last read", () => {
    const all = { ...systemAll, orca: { ...systemAll.orca, state: ORCA_STATES.unavailable } };
    const [, o, s] = sections(all, NOW, NOW);
    expect(s.word).toBe("5 repos failing");
    expect(s.rows[3].v).toBe("7 commits");
    expect(o.rows.find((r) => r.k === "Projects")?.v).toBe("3 · from the last read");
  });
  test("Sync never says Up to date when nothing was synced; plain words, no state names", () => {
    const repos = systemHealthy.repos.map((r) => ({ ...r, state: "needs-login" as const }));
    const none = { ...systemHealthy.sync, reposScanned: 0, lastPush: null, lastFetch: null };
    const login = sections({ ...systemHealthy, sync: none, repos }, NOW, NOW)[2];
    expect(login).toMatchObject({ word: "Needs a GitHub login", tone: "warn" });
    const empty = sections({ ...systemHealthy, sync: none, repos: [] }, NOW, NOW)[2];
    expect(empty).toMatchObject({ word: "Nothing to sync", tone: "muted" });
    // Some repos synced, others need a login: the headline names the gap.
    const mixed = systemHealthy.repos.map((r, i) =>
      i === 0 ? { ...r, state: "needs-login" as const } : r,
    );
    const some = { ...systemHealthy.sync, reposScanned: 2 };
    expect(sections({ ...systemHealthy, sync: some, repos: mixed }, NOW, NOW)[2]).toMatchObject({
      word: "2 repos up to date, 1 needs a GitHub login",
      tone: "warn",
    });
  });
  test("starts at login per service manager (CL32)", () => {
    const at = (startsAtLogin: SystemStatus["daemon"]["startsAtLogin"]) =>
      sections(
        { ...systemHealthy, daemon: { ...systemHealthy.daemon, startsAtLogin } },
        NOW,
        NOW,
      )[0].rows[4].v;
    expect(at(null)).toBe("No");
    expect(at({ manager: "systemd", crashRestart: true })).toBe("Yes · systemd");
    expect(at({ manager: "task-scheduler", crashRestart: true })).toBe("Yes · Task Scheduler");
    expect(at({ manager: "run-key", crashRestart: false })).toBe("Yes · at sign-in");
  });
  test("Agent list row only when degraded, daemon reason verbatim, never a mode name (CL5)", () => {
    const rows = (source: MatrixSource) =>
      sections(
        { ...systemHealthy, agents: { source, readAt: NOW, reason: "orca agents: exit 2" } },
        NOW,
        NOW,
      )[1].rows;
    expect(rows("orca").some((r) => r.k === "Agent list")).toBe(false);
    expect(sections({ ...systemHealthy, agents: undefined }, NOW, NOW)[1].rows).toHaveLength(4);
    for (const m of ["agents-only", "stale", "unavailable"] as const) {
      const row = rows(m).find((r) => r.k === "Agent list");
      expect(row?.sub).toMatch(/Details: orca agents: exit 2$/);
      expect(`${row?.v} ${row?.sub}`).not.toMatch(/\b(agents-only|stale|unavailable)\b/);
    }
  });
  test("the CL5 copy matches the pickers' notice for every source", () => {
    for (const m of MODES)
      for (const reason of [null, "why"])
        expect(notice(m, reason)).toEqual(matrixNotice(m, reason));
  });
});

test("repoCells: project name, missing values, CI line", () => {
  const c = repoCells(REPO_STATES[7], systemAll, NOW);
  expect(c).toMatchObject({ project: "—", user: "—", push: "Not pushed", fetch: "—", ci: null });
  expect(c.pushed).toBe("Never pushed");
  const failing = REPO_STATES.find((r) => typeof r.state === "object" && "push-failing" in r.state);
  const f = repoCells({ ...(failing as RepoRow), lastPush: NOW - 6 * 60_000 }, systemAll, NOW);
  expect(f.pushed).toBe("Push failed 6 min ago");
  expect(repoCells(REPO_STATES[0], systemAll, NOW).pushed).toBe("Pushed 40 s ago");
  expect(repoCells(REPO_STATES[0], systemAll, NOW)).toMatchObject({
    project: "Core Platform",
    push: "40 s ago",
    ci: "CI checking · 4 items · last read 2 min ago · next in 30 s",
  });
  expect(repoCells(REPO_STATES[0], { ...systemAll, projects: undefined }, NOW).project).toBe(
    "pernix",
  );
});

test("ciBanners: one per command for auth-failed / gh-missing, repos listed (CL29)", () => {
  expect(ciBanners(systemAll.repos)).toEqual([
    { title: "CI checks can't be read for acme/pushlogin, acme/fetch", command: SYS_COMMAND },
  ]);
  const other = {
    ...REPO_STATES[0],
    repo: "x",
    name: "x",
    ci: ciView("gh-missing", { command: "brew install gh" }),
  };
  expect(ciBanners([...systemAll.repos, other]).map((b) => b.command)).toEqual([
    SYS_COMMAND,
    "brew install gh",
  ]);
  expect(ciBanners(systemHealthy.repos)).toEqual([]);
  // One sign-in failure carries no command: nothing for the human to do yet.
  expect(ciBanners([{ ...other, ci: ciView("auth-failed") }])).toEqual([]);
});

test("limitValue: 1..=99 whole numbers only (R7.2, CL17)", () => {
  expect(limitValue("0")).toBeNull();
  expect(limitValue("1")).toBe(1);
  expect(limitValue("99")).toBe(99);
  expect(limitValue("100")).toBeNull();
  expect(limitValue("1.5")).toBeNull();
  expect(limitValue("")).toBeNull();
  expect(limitValue("07")).toBe(7);
  expect(limitValue(" 5")).toBeNull();
  expect(LIMIT_ERROR).toBe("Enter a whole number from 1 to 99.");
});

describe("reportText", () => {
  const t = reportText(
    { ...systemAll, agents: { source: "stale", readAt: NOW, reason: "orca agents: exit 2" } },
    NOW,
    NOW,
  );
  test("holds the shown values", () => {
    for (const s of [
      "Daemon: Healthy",
      "Version: 0.1.0 · 3f9a01c",
      "Orca: Connected",
      "Sync: 5 repos failing",
      "In progress: 3 of 5 items",
      "Repos (9)",
      PUSH_REASON,
      "Agent list: Showing the agent list from the last Orca read",
      "CI checking · 4 items",
      "acme/pushlogin · ",
      "Push needs your login",
    ])
      expect(t).toContain(s);
  });
  test("drops the credentials command and its lead-in; keeps the state word (F16)", () => {
    expect(t).not.toContain(PUSH_COMMAND);
    expect(t).not.toContain(FETCH_COMMAND);
    expect(t).not.toContain("git -C");
    expect(t).not.toContain("Run this in a terminal:");
    expect(t).toContain("Fetch needs your login");
  });
  test("holds no token, cookie, session, install dir, journal damage, web state or repo path", () => {
    expect(t).not.toMatch(/[A-Za-z0-9_-]{32,}/);
    expect(t).not.toMatch(/cookie|session|token|pernix_session/i);
    expect(t).not.toContain("/scratch/orca-install");
    expect(t).not.toContain("/scratch/clones");
    expect(t).not.toContain("/scratch/pernix/data");
    expect(t).not.toContain("embedded");
    expect(t).not.toContain("4096");
    expect(t).not.toMatch(/\b(agents-only|stale)\b/);
  });
});

describe("projectOf (DS11, F1)", () => {
  const ps = systemProjects.projects;
  test("?p= picks that project", () => expect(projectOf(ps, "delta")?.name).toBe("Delta Project"));
  test("no key, an unknown key or a name is null, never another project", () => {
    expect(projectOf(ps, null)).toBeNull();
    expect(projectOf([], null)).toBeNull();
    expect(projectOf(ps, "nope")).toBeNull();
    expect(projectOf(ps, "Alpha Project")).toBeNull();
  });
});

test("syncWord: in-sync reads Synced from the newer of push and fetch, else repoText", () => {
  const [a1, a2] = systemProjects.repos;
  expect(syncWord(a1, NOW)).toMatchObject({ word: "Synced 40 s ago", tone: "ok" });
  expect(syncWord({ ...a1, lastPush: null, lastFetch: null }, NOW).word).toBe("In sync");
  expect(syncWord(a2, NOW).word).toBe("Push failing");
});
