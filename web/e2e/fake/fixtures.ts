import type {
  Applied,
  Board,
  BoardEntry,
  EventKind,
  EventView,
  Flag,
  Health,
  ItemView,
  LoginBound,
  MoveView,
  Notes,
  OwnLogins,
  PushPolicy,
  Rendered,
  SectionAge,
  Staged,
  SystemStatus,
} from "../../src/api";

const T0 = 1_795_000_000_000;

const waiting = {
  kind: "waiting-human",
  reason: { "doc-approval": "requirements" },
  raisedAt: T0,
} satisfies Flag;

export const entry = (n: number, flags: Flag[] = []) =>
  ({
    id: `item-${n}`,
    type: "one-off",
    title: `Fixture item ${n}`,
    status: "in-progress",
    statusSince: T0,
    assignee: "human",
    agent: null,
    model: null,
    repo: "repo-1",
    project: "pernix",
    login: "octo",
    gates: null,
    seal: "match",
    flags,
    writable: true,
    error: null,
  }) satisfies BoardEntry;

/** 7 entries flagged `waiting-human` (Needs you badge = 7) plus 2 unflagged. */
export const board = {
  entries: [1, 2, 3, 4, 5, 6, 7].map((n) => entry(n, [waiting])).concat([entry(8), entry(9)]),
  at: T0,
} satisfies Board;

const section = (s: string) => ({ section: s, path: "socket", ageMs: 0 }) satisfies SectionAge;

export const system = {
  daemon: {
    version: "0.0.0-fake",
    build: "fake",
    uptimeMs: 1000,
    uiAddr: "127.0.0.1:0",
    ui: "ok",
    cliSocket: "/tmp/pernix-fake.sock",
    startsAtLogin: null,
    orcaInstallDir: null,
  },
  orca: {
    state: { connected: { appVersion: "1.0.0", runtimeId: "rt-1", protocol: 1, lastRead: T0 } },
    lastGoodRead: T0,
    terminals: 0,
    projects: 1,
    sections: [
      section("repos"),
      section("worktrees"),
      section("terminals"),
      section("tabs"),
      section("panes"),
      section("agents"),
      section("projects"),
      section("dispatch"),
      section("status"),
    ],
  },
  sync: {
    reposScanned: 1,
    lastPush: T0,
    lastFetch: T0,
    commitsWaiting: 0,
    ownLogins: ["octo"],
  },
  repos: [
    {
      repo: "repo-1",
      name: "pernix",
      path: "/scratch/clones/pernix",
      project: "pernix",
      login: "octo",
      lastPush: T0,
      lastFetch: T0,
      items: 9,
      state: "in-sync",
    },
  ],
} satisfies SystemStatus;

const move = { to: "done", verdict: "unreachable" } satisfies MoveView;

export const item = (id: string) =>
  ({
    id,
    type: "one-off",
    status: "in-progress",
    statusSince: T0,
    title: `Fixture ${id}`,
    description: "",
    descriptionHtml: "",
    project: "pernix",
    repo: "repo-1",
    login: "octo",
    agent: null,
    model: null,
    effort: null,
    assignee: "human",
    deps: [],
    skips: [],
    autoApprove: [],
    autoMerge: false,
    docs: null,
    branch: null,
    head: null,
    review: { rounds: [], rejections: 0, overrides: 0, heldSince: null, lastReviewed: null },
    qa: {
      phase: "cases",
      caseAuthor: null,
      cases: null,
      caseReviewer: null,
      caseVerdict: null,
      runs: [],
      rejections: 0,
      overrides: 0,
      heldSince: null,
    },
    pr: null,
    assignments: [],
    attachments: [],
    threads: [],
    notes: [],
    submissions: [],
    actors: ["human"],
    createdBy: "human",
    humanGo: false,
    relatesTo: [],
    outcome: null,
    history: [],
    moves: [move, move, move, move, move, move, move, move, move],
    flags: [],
    seal: "match",
    writable: true,
  }) satisfies ItemView;

export const applied = (id: string) =>
  ({ item: id, replayed: false, events: [], itemView: item(id) }) satisfies Applied;

export const staged = {
  hash: `sha256:${"0".repeat(64)}`,
  size: 0,
  lines: 0,
  media: "markdown",
} satisfies Staged;

export const rendered = { html: "<p>fixture</p>", lines: 1 } satisfies Rendered;
export const renderedPreview = { html: "<p>fixture</p>" } satisfies Rendered;
export const notes = (at: string) =>
  ({ attachment: at, file: "doc.md", notes: [] }) satisfies Notes;
export const pushPolicy = (repo: string) => ({ repo, push: true }) satisfies PushPolicy;
export const loginBound = (repo: string) =>
  ({ repo, login: "octo", ownLogins: ["octo"] }) satisfies LoginBound;
export const ownLogins = { ownLogins: ["octo"] } satisfies OwnLogins;
export const health = (boot: string) =>
  ({ app: "pernixd", version: "0.0.0-fake", protocol: 1, pid: 1, boot, ui: "ok" }) satisfies Health;

/** An event; the fake overwrites `pos` and `boot` on `emit`. */
export const event = (item = "item-1", kind: EventKind = "status") =>
  ({
    id: { item, key: `key-${item}`, group: 0 },
    pos: 0,
    boot: "",
    at: T0,
    actor: "human",
    channel: "ui",
    kind,
    summary: `${item} ${kind}`,
    detail: { op: { status: { from: "planned", to: "in-progress", reason: null, quote: null } } },
  }) satisfies EventView;
