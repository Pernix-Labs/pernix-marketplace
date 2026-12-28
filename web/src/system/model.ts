import type {
  CiStatusView,
  MatrixSource,
  OrcaView,
  ProjectRow,
  RepoRow,
  RepoState,
  StartsAtLogin,
  SystemStatus,
} from "../api";
import type { Result } from "../client/http";
import { projectLabel } from "../text/labels";
import { assertNever } from "../text/never";
import { hhmm } from "../time";

export type Tone = "ok" | "info" | "warn" | "bad" | "muted";
export type Word = { word: string; tone: Tone; detail?: string; command?: string };
export type Row = { k: string; v: string; mono?: boolean; tone?: Tone; sub?: string };
export type Section = { title: string; word: string; tone: Tone; caption?: string; rows: Row[] };

/** DS14: a network loss retries once with the same key. */
export async function retryOnce<T>(send: () => Promise<Result<T>>): Promise<Result<T>> {
  const r = await send();
  return !r.ok && r.fail.type === "network" ? send() : r;
}

export const POLL_MS = 5_000;
export const LIMIT_ERROR = "Enter a whole number from 1 to 99.";
const RUN = "Run this in a terminal:";

// assign/model dayTimeText, same en-GB text ("Sept"): importing it pulls text/rules into this chunk; time.ts adds 43 B to the entry (DV).
const dayTimeText = (t: number) =>
  `${new Date(t).toLocaleDateString("en-GB", { day: "numeric", month: "short" })} ${hhmm(t)}`;
export const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
const span = (ms: number) => {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  return h < 24 ? `${h} h` : `${Math.floor(h / 24)} d`;
};
export const ago = (t: number, now: number) => `${span(now - t)} ago`;
const duration = (ms: number) => {
  const h = Math.floor(ms / 3_600_000);
  if (h < 24) return h ? `${h} h ${Math.floor(ms / 60_000) % 60} min` : span(ms);
  return `${Math.floor(h / 24)} d ${h % 24} h`;
};
const agoOr = (t: number | null, now: number, none: string) => (t === null ? none : ago(t, now));

export function repoText(s: RepoState, repo: string): Word {
  if (s === "in-sync") return { word: "In sync", tone: "ok" };
  if (s === "local-commits-only") return { word: "Local commits only", tone: "info" };
  if (s === "skipped-not-git") return { word: "Skipped: not a git repo", tone: "muted" };
  if (s === "needs-login")
    return {
      word: "Not on the board",
      tone: "warn",
      detail: `Bind a GitHub login: pernix repo login ${repo}`,
    };
  if ("push-failing" in s)
    return { word: "Push failing", tone: "bad", detail: s["push-failing"].reason };
  if ("push-needs-credentials" in s)
    return {
      word: "Push needs your login",
      tone: "bad",
      detail: RUN,
      command: s["push-needs-credentials"].command,
    };
  if ("fetch-failing" in s)
    return {
      word: "Fetch failing",
      tone: "bad",
      detail: `${s["fetch-failing"].reason}. You don't see changes from your other machine.`,
    };
  if ("fetch-needs-credentials" in s)
    return {
      word: "Fetch needs your login",
      tone: "bad",
      detail: RUN,
      command: s["fetch-needs-credentials"].command,
    };
  if ("unreadable" in s)
    return { word: "Can't read this repo", tone: "bad", detail: s.unreadable.reason };
  return { word: assertNever(s, "Unknown state"), tone: "muted" };
}

/** DS11, F1: the project whose Orca key is exactly `p`, else null (never another project). */
export const projectOf = (ps: ProjectRow[], p: string | null): ProjectRow | null =>
  ps.find((x) => x.key === p) ?? null;

/** DS11 repo state: `in-sync` reads "Synced <age> ago" from the newer of the last push and fetch. */
export function syncWord(r: RepoRow, now: number): Word {
  const w = repoText(r.state, r.repo);
  const t = Math.max(r.lastPush ?? -1, r.lastFetch ?? -1);
  return r.state === "in-sync" && t >= 0 ? { ...w, word: `Synced ${ago(t, now)}` } : w;
}

const ciWord = (ci: CiStatusView): string => {
  switch (ci.state) {
    case "polling":
      return "checking";
    case "offline":
      return "GitHub not reachable";
    case "rate-limited":
      return ci.until === null ? "paused by GitHub" : `paused by GitHub until ${hhmm(ci.until)}`;
    case "auth-failed":
      return "can't sign in";
    case "gh-stalled":
      return "GitHub CLI did not answer";
    case "gh-missing":
      return "GitHub CLI missing";
    case "no-access":
      return "some PRs not visible";
    case "bad-output":
      return "unreadable answer from GitHub";
    default:
      return assertNever(ci.state, "unknown");
  }
};

export function ciText(ci: CiStatusView, now: number): string {
  const next = ci.next === null ? "" : ` · next in ${span(ci.next - now)}`;
  return `CI ${ciWord(ci)} · ${plural(ci.items, "item")} · last read ${agoOr(ci.lastOk, now, "never")}${next}`;
}

export type OrcaText = Word & { caption?: string; socket: Row; read: Row; terminals: string };

export function orcaText(o: OrcaView, now: number): OrcaText {
  const s = o.state;
  const good: Row = { k: "Last good read", v: agoOr(o.lastGoodRead, now, "Never") };
  const at = o.socket ? `${o.socket} · ` : "";
  const answering: Row = { k: "Runtime socket", v: `${at}Answering`, mono: !!o.socket };
  const terminals =
    o.terminalsWithItems != null
      ? `${o.terminals} · ${o.terminalsWithItems} with Pernix items`
      : String(o.terminals);
  if ("connected" in s || "degraded" in s) {
    const { lastRead, unreadHosts } = "connected" in s ? s.connected : s.degraded;
    const read = { k: "Last read", v: ago(lastRead, now) };
    // CL30: a slower read path still reads "Connected"; a list Orca cut short (terminal-list, worktree-ps, worker-list) does not.
    const cut =
      "degraded" in s ? s.degraded.partial.map((p) => `the ${p.method.split("-")[0]} list`) : [];
    // Ruling 2026-12-04 O2: hosts Orca did not read leave the state Connected, with one plain line.
    const hosts = unreadHosts
      ? `Terminals on ${unreadHosts} other host${unreadHosts === 1 ? "" : "s"} were not read.`
      : "";
    const caption =
      [cut.length ? `Orca sent only part of ${cut.join(" and ")}.` : "", hosts]
        .filter(Boolean)
        .join(" ") || undefined;
    return cut.length
      ? { word: "Some lists incomplete", tone: "warn", caption, socket: answering, read, terminals }
      : { word: "Connected", tone: "ok", caption, socket: answering, read, terminals };
  }
  if ("unsupported" in s) {
    const v = s.unsupported.appVersion;
    return {
      word: "Needs an update",
      tone: "warn",
      caption: `Orca${v ? ` ${v}` : ""} lacks what Pernix reads. Update Orca; the board and the CLI keep working.`,
      socket: answering,
      read: good,
      terminals,
    };
  }
  if ("unavailable" in s)
    return {
      word: "Not reachable",
      tone: "bad",
      socket: {
        k: "Runtime socket",
        v: `${at}No answer since ${hhmm(s.unavailable.since)}`,
        mono: !!o.socket,
        tone: "bad",
      },
      read: good,
      terminals: "Unknown",
    };
  return {
    word: assertNever(s, "Unknown"),
    tone: "muted",
    socket: answering,
    read: good,
    terminals,
  };
}

const starts = (s: StartsAtLogin | null): string => {
  if (s === null) return "No";
  switch (s.manager) {
    case "launchd":
      return "Yes · launchd";
    case "systemd":
      return "Yes · systemd";
    case "task-scheduler":
      return "Yes · Task Scheduler";
    case "run-key":
      return "Yes · at sign-in";
    default:
      return assertNever(s.manager, "Yes");
  }
};

// CL5 copy of assign/matrix.ts notice(): importing it splits matrix into a shared chunk (+92 B entry, ~+100 B every route); model.test.ts pins them equal.
export function notice(
  source: MatrixSource,
  reason: string | null,
): { tone: "info" | "warning"; title: string; body: string } | null {
  const d = reason ? ` Details: ${reason}` : "";
  switch (source) {
    case "orca":
      return null;
    case "agents-only":
      return {
        tone: "info",
        title: "Orca did not list models for every agent",
        body: `Those agents start without a model or effort choice.${d}`,
      };
    case "stale":
      return {
        tone: "warning",
        title: "Showing the agent list from the last Orca read",
        body: `Orca is not answering. Start requests wait until it answers.${d}`,
      };
    case "unavailable":
      return {
        tone: "warning",
        title: "No agent list from Orca yet",
        body: `You can save the item without an agent and pick one once Orca answers.${d}`,
      };
  }
}

const failing = (r: RepoRow) => typeof r.state === "object";

/** `readAt` is the time of the read that gave `uptimeMs`: the start is fixed by it, the duration grows with `now`. */
export function sections(s: SystemStatus, now: number, readAt: number): Section[] {
  const d = s.daemon;
  const started = readAt - d.uptimeMs;
  const sameBuild = d.build === d.version || d.build === `v${d.version}`;
  const o = orcaText(s.orca, now);
  const agents = s.agents && notice(s.agents.source, s.agents.reason);
  const unavailable = "unavailable" in s.orca.state;
  const bad = s.repos.filter(failing).length;
  const skipped = s.repos.filter((r) => r.state === "skipped-not-git").length;
  const login = s.repos.filter((r) => r.state === "needs-login").length;
  const scanned = s.sync.reposScanned;
  // Never "Up to date" when nothing, or not everything, was synced.
  const sync: [string, Tone] = bad
    ? [`${plural(bad, "repo")} failing`, "bad"]
    : scanned > 0 && login
      ? [
          `${plural(scanned, "repo")} up to date, ${login} need${login === 1 ? "s" : ""} a GitHub login`,
          "warn",
        ]
      : scanned > 0
        ? ["Up to date", "ok"]
        : login
          ? ["Needs a GitHub login", "warn"]
          : ["Nothing to sync", "muted"];
  return [
    {
      title: "Daemon",
      word: "Healthy",
      tone: "ok",
      rows: [
        { k: "Version", v: sameBuild ? d.version : `${d.version} · ${d.build}`, mono: true },
        { k: "Up since", v: `${dayTimeText(started)} · ${duration(now - started)}` },
        { k: "Web UI", v: d.uiAddr, mono: true },
        { k: "CLI socket", v: d.cliSocket, mono: true },
        { k: "Starts at login", v: starts(d.startsAtLogin) },
      ],
    },
    {
      title: "Orca",
      word: o.word,
      tone: o.tone,
      caption: o.caption,
      rows: [
        o.socket,
        o.read,
        { k: "Terminals", v: o.terminals, tone: unavailable ? "muted" : undefined },
        {
          k: "Projects",
          v: unavailable ? `${s.orca.projects} · from the last read` : String(s.orca.projects),
        },
        ...(agents
          ? [
              {
                k: "Agent list",
                v: agents.title,
                sub: agents.body,
                tone: agents.tone === "info" ? ("info" as const) : ("warn" as const),
              },
            ]
          : []),
      ],
    },
    {
      title: "Sync",
      word: sync[0],
      tone: sync[1],
      rows: [
        {
          k: "Repos scanned",
          v: `${s.sync.reposScanned} of ${s.repos.length} · ${skipped} skipped`,
        },
        { k: "Last push", v: agoOr(s.sync.lastPush, now, "Never") },
        { k: "Last fetch", v: agoOr(s.sync.lastFetch, now, "Never") },
        { k: "Waiting to push", v: plural(s.sync.commitsWaiting, "commit") },
        { k: "Your logins", v: s.sync.ownLogins.join(", ") || "None", mono: true },
      ],
    },
  ];
}

export type RepoCells = {
  name: string;
  project: string;
  user: string;
  push: string;
  fetch: string;
  items: string;
  state: Word;
  ci: string | null;
  pushed: string;
};

export function repoCells(r: RepoRow, s: SystemStatus, now: number): RepoCells {
  const push = agoOr(r.lastPush, now, "Not pushed");
  const failed = typeof r.state === "object" && "push-failing" in r.state;
  return {
    name: r.name,
    project: r.project ? projectLabel(r.project, s) : "—",
    user: r.login ?? "—",
    push,
    pushed: r.lastPush === null ? "Never pushed" : `${failed ? "Push failed" : "Pushed"} ${push}`,
    fetch: agoOr(r.lastFetch, now, "—"),
    items: String(r.items),
    state: repoText(r.state, r.repo),
    ci: r.ci ? ciText(r.ci, now) : null,
  };
}

export function ciBanners(repos: RepoRow[]): { title: string; command: string | null }[] {
  const by = new Map<string | null, string[]>();
  for (const r of repos)
    if (r.ci?.command) by.set(r.ci.command, [...(by.get(r.ci.command) ?? []), r.name]);
  return [...by].map(([command, names]) => ({
    title: `CI checks can't be read for ${names.join(", ")}`,
    command,
  }));
}

export const limitValue = (s: string): number | null =>
  /^\d{1,2}$/.test(s) && Number(s) >= 1 ? Number(s) : null;

/** Copy report: the shown values only (R11.6); never install dir, journal damage, web state or repo paths (so no credentials command). */
export function reportText(s: SystemStatus, now: number, readAt: number): string {
  const out = [`pernixd system status, checked ${dayTimeText(now)}`];
  for (const c of sections(s, now, readAt)) {
    out.push("", `${c.title}: ${c.word}`);
    if (c.caption) out.push(c.caption);
    for (const r of c.rows) out.push(`${r.k}: ${r.v}${r.sub ? `. ${r.sub}` : ""}`);
  }
  if (s.inProgress)
    out.push("", `In progress: ${s.inProgress.count} of ${s.inProgress.limit} items`);
  out.push("", `Repos (${s.repos.length})`);
  for (const r of s.repos) {
    const c = repoCells(r, s, now);
    const line = [c.name, c.project, `data user ${c.user}`, `push ${c.push}`, `fetch ${c.fetch}`];
    line.push(`${plural(r.items, "item")}`, c.state.word);
    out.push(line.join(" · "));
    // An unreadable detail is store text and can hold a local repo path: the page only (R11.6).
    const unreadable = typeof r.state === "object" && "unreadable" in r.state;
    if (c.state.detail && !c.state.command && !unreadable) out.push(`  ${c.state.detail}`);
    if (c.ci) out.push(`  ${c.ci}`);
  }
  return `${out.join("\n")}\n`;
}
