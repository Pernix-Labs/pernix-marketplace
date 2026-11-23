import type {
  Error as ApiError,
  Applied,
  AssigneeView,
  AttachmentView,
  Board,
  BoardEntry,
  DocGate,
  DocState,
  EventKind,
  EventView,
  Flag,
  FlagKind,
  FlagReason,
  Health,
  HistoryView,
  ImageReject,
  ItemView,
  LoginBound,
  MoveVerdictView,
  MoveView,
  Needs,
  Notes,
  Op,
  OwnLogins,
  PostView,
  Pre,
  PreFailure,
  PrState,
  PushPolicy,
  Rendered,
  RowId,
  RuleError,
  SectionAge,
  Stage,
  Staged,
  Status,
  SystemStatus,
  TextField,
  ThreadView,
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

export type ThreadOp = Extract<
  Op,
  { "thread-opened": unknown } | { post: unknown } | { "attachment-added": unknown }
>;

const KIND = {
  "thread-opened": "thread-open",
  post: "thread-post",
  "attachment-added": "attach",
} as const;

/** By id: no events, the fixture item. By view: one event per thread op, returning that view. */
export const applied = (x: string | ItemView, ops: ThreadOp[] = []) => {
  const v = typeof x === "string" ? item(x) : x;
  const events = ops.map((op, i) => {
    const kind = KIND[Object.keys(op)[0] as keyof typeof KIND];
    return {
      ...event(v.id, kind),
      id: { item: v.id, key: `key-${v.id}-${i}`, group: 0 },
      detail: { op },
    } satisfies EventView;
  });
  return { item: v.id, replayed: false, events, itemView: v } satisfies Applied;
};

export const post = (o: Partial<PostView> = {}) =>
  ({
    id: "po_0000000001",
    author: "human",
    at: T0,
    body: "Fixture post",
    bodyHtml: "<p>Fixture post</p>",
    needsReply: false,
    images: [],
    cites: [],
    ...o,
  }) satisfies PostView;

export const thread = (o: Partial<ThreadView> = {}): ThreadView => {
  const posts = o.posts ?? [post()];
  return {
    id: "th_0000000001",
    openedBy: posts[0]?.author ?? "human",
    at: posts[0]?.at ?? T0,
    state: "open",
    posts,
    ...o,
  };
};

const IMAGES = new Set<unknown>(["png", "jpeg", "gif", "webp"]);

export const attachment = (o: Partial<AttachmentView> = {}): AttachmentView => {
  const media = o.media ?? "markdown";
  return {
    id: "at_0000000001",
    name: "notes.md",
    media,
    size: 0,
    hash: `sha256:${"0".repeat(64)}`,
    lines: media === "markdown" ? 0 : null,
    kind: IMAGES.has(media) ? "image" : "file",
    origin: "item",
    by: "human",
    at: T0,
    ...o,
  };
};

export type Refusal =
  | "image-rejected"
  | { "image-rejected": ImageReject }
  | { "too-large": number }
  | "thread-resolved";

/** Daemon refusal replies (errors.rs): image 422 rule, body cap 413 too-large, resolved thread 409 rule. */
export const refusal = (r: Refusal): { status: number; body: ApiError } => {
  if (r === "thread-resolved") return { status: 409, body: ruleError("thread-resolved") };
  if (typeof r === "object" && "too-large" in r) {
    const limit = r["too-large"];
    return {
      status: 413,
      body: { kind: "too-large", detail: { "too-large": { limit } }, message: "body too large" },
    };
  }
  const reason = r === "image-rejected" ? "media-type" : r["image-rejected"];
  return { status: 422, body: ruleError({ "image-rejected": { reason } }) };
};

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

const STATUSES = [
  "draft",
  "planned",
  "specifying",
  "in-progress",
  "code-review",
  "qa",
  "pr",
  "done",
  "abandoned",
] as const satisfies readonly Status[];

const FLAGS = {
  tampered: "seal-mismatch",
  attention: "dispatch-lost",
  "waiting-human": { "doc-approval": "design" },
  "waiting-foreman": "proposal",
  blocked: { dependency: { target: "it_0000000001", until: "start", abandoned: false } },
  paused: "paused",
} as const satisfies Record<FlagKind, FlagReason>;
const FLAG_KINDS = Object.keys(FLAGS) as FlagKind[];

const ASSIGNEES = [
  { agent: { handle: "claude-1", agent: "claude", model: "opus" } },
  { agent: { handle: "codex-1", agent: "codex", model: "gpt-5" } },
  "human",
  "none",
] as const satisfies readonly AssigneeView[];

const GATES = [
  ["approved", "approved", "approved"],
  ["approved", "pending-review", "missing"],
  ["draft", "missing", "missing"],
  ["approved", "changes-requested", "draft"],
] as const satisfies readonly [DocGate, DocGate, DocGate][];

const PROJECTS = ["alpha", "beta", "gamma"];
const REPOS = ["repo-a1", "repo-a2", "repo-b1", "repo-b2", "repo-c1"];
const repoProject = (r: string) => PROJECTS["abc".indexOf(r[5])];
const HOUR = 3_600_000;

/** Distinct per (seed, i): multiplying by an odd constant is a bijection mod 2^40. */
const idOf = (i: number, seed: number) =>
  `it_${((((BigInt(seed) << 20n) + BigInt(i)) * 0x9e3779b97fn) % (1n << 40n)).toString(16).padStart(10, "0")}`;

function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
  };
}

/** Indexes cycle so every status, type, flag, assignee, project, repo appears once n >= 24. */
export function boardOf(n: number, seed = 1): Board {
  const r = rng(seed);
  const entries = Array.from({ length: n }, (_, i): BoardEntry => {
    const type = i % 2 === 0 ? "one-off" : "spec";
    const assignee = ASSIGNEES[i % ASSIGNEES.length];
    const agent = typeof assignee === "object" ? assignee.agent : null;
    const repo = REPOS[i % REPOS.length];
    const kind = FLAG_KINDS[Math.floor(i / 4) % FLAG_KINDS.length];
    const flags: Flag[] =
      i % 4 === 0
        ? [{ kind, reason: FLAGS[kind], raisedAt: T0 - Math.floor(r() * 72 * HOUR) }]
        : [];
    return {
      id: idOf(i, seed),
      type,
      title: `Board item ${i + 1}`,
      status: STATUSES[i % STATUSES.length],
      statusSince: T0 - Math.floor(r() * 240 * HOUR),
      assignee,
      agent: agent?.agent ?? null,
      model: agent?.model ?? null,
      repo,
      project: repoProject(repo),
      login: "octo",
      gates: type === "spec" ? [...GATES[Math.floor(i / 2) % GATES.length]] : null,
      seal: i % 7 === 3 ? "match" : "unchecked",
      flags,
      writable: true,
      error: n >= 50 && i === 49 ? "Couldn't read this item's files." : null,
    } satisfies BoardEntry;
  });
  return { entries, at: T0 } satisfies Board;
}

const NO_NEEDS = {
  reason: false,
  quote: false,
  override: false,
  confirmDrop: false,
  supersededBy: false,
  prRef: false,
} satisfies Needs;

export const ruleError = (rule: RuleError) =>
  ({ kind: "rule", detail: { rule }, message: "rule" }) satisfies ApiError;

const report = (primary: PreFailure, checked: Pre[], failed: Pre[], row: RowId = "T4") =>
  ({ preconditions: { row, checked, failed, primary } }) satisfies RuleError;

export type MoveScenario =
  | "allowed"
  | "assignee-required"
  | "preconditions"
  | "reason"
  | "confirm-drop"
  | "override"
  | "superseded-by";

/** Next status gets the scenario verdict, previous a move back, abandoned a reason; rest unreachable. */
export function movesFor(from: Status, scenario: MoveScenario = "allowed"): ItemView["moves"] {
  const at = STATUSES.indexOf(from);
  const allowed = (n: Partial<Needs> = {}): MoveVerdictView => ({
    allowed: { needs: { ...NO_NEEDS, ...n } },
  });
  const forward = (): MoveVerdictView => {
    switch (scenario) {
      case "allowed":
      case "superseded-by":
        return allowed();
      case "assignee-required":
        return {
          rejected: {
            error: report("assignee-required", ["assignee-resolved"], ["assignee-resolved"]),
            needs: NO_NEEDS,
          },
        };
      case "preconditions":
        return {
          rejected: {
            error: report(
              "description-missing",
              ["title-valid", "description-set", "agent-set", "model-set"],
              ["description-set", "model-set"],
            ),
            needs: NO_NEEDS,
          },
        };
      case "reason":
        return allowed({ reason: true });
      case "confirm-drop":
        return allowed({ confirmDrop: true });
      case "override":
        return allowed();
    }
  };
  // Engine: a code review hold rejects T7 (into Code Review) and T8 (back from it) with round-cap.
  const held = (row: RowId): MoveVerdictView => ({
    rejected: {
      error: report(
        { "round-cap-reached": { stage: "code-review" } },
        ["round-cap"],
        ["round-cap"],
        row,
      ),
      needs: { ...NO_NEEDS, override: true, reason: true },
    },
  });
  const verdict = (to: Status, i: number): MoveVerdictView => {
    if (to === from || from === "abandoned" || from === "done") return "unreachable";
    if (scenario === "override" && from === "in-progress" && to === "code-review")
      return held("T7");
    if (scenario === "override" && from === "code-review" && to === "in-progress")
      return held("T8");
    if (to === "abandoned")
      return allowed({ reason: true, supersededBy: scenario === "superseded-by" });
    if (i === at + 1) return forward();
    if (i === at - 1) return allowed({ confirmDrop: true, reason: true });
    return "unreachable";
  };
  const moves = STATUSES.map((to, i) => ({ to, verdict: verdict(to, i) }) satisfies MoveView);
  return moves as ItemView["moves"];
}

export const withEvents = (n: number, item = "item-1") =>
  Array.from(
    { length: n },
    (_, i) =>
      ({
        id: { item, key: `key-${i}`, group: i },
        at: T0 - (n - i) * 60_000,
        actor: i % 2 === 0 ? "human" : "system",
        channel: "ui",
        op: { title: { from: `Title ${i}`, to: `Title ${i + 1}` } },
      }) satisfies HistoryView,
  );

const doc = (gate: DocGate) =>
  ({ gate, current: null, submittedAt: null, approval: null, changesOn: null }) satisfies DocState;

const heldOn = (moves: ItemView["moves"], stage: Stage) =>
  moves.some((m) =>
    JSON.stringify(m.verdict).includes(`{"round-cap-reached":{"stage":"${stage}"}}`),
  )
    ? T0
    : null;

export function itemOf(
  e: BoardEntry,
  o: { moves?: ItemView["moves"]; history?: HistoryView[]; pr?: PrState | null } = {},
): ItemView {
  const base = item(e.id);
  const moves = o.moves ?? movesFor(e.status);
  return {
    ...base,
    review: { ...base.review, heldSince: heldOn(moves, "code-review") },
    qa: { ...base.qa, heldSince: heldOn(moves, "qa") },
    type: e.type,
    status: e.status,
    statusSince: e.statusSince,
    title: e.title,
    project: e.project,
    repo: e.repo,
    login: e.login,
    agent: e.agent,
    model: e.model,
    assignee: e.assignee,
    docs: e.gates ? [doc(e.gates[0]), doc(e.gates[1]), doc(e.gates[2])] : null,
    flags: e.flags,
    seal: e.seal,
    writable: e.writable,
    moves,
    history: o.history ?? [],
    pr: o.pr ?? null,
  } satisfies ItemView;
}

const PRIMARY: Partial<Record<Pre, PreFailure>> = {
  "title-valid": "title-invalid",
  "description-set": "description-missing",
  "agent-set": "agent-missing",
  "model-set": "model-missing",
};

/** Create refused (row T1) with every pre in `pres` failed; primary is the first one's failure. */
export const createRefused = (pres: Pre[]) =>
  ruleError(report(PRIMARY[pres[0]] ?? "title-invalid", pres, pres, "T1"));

export const textRefused = (field: TextField, kind: "too-short" | "too-long", n: number) =>
  ruleError({
    text:
      kind === "too-short" ? { "too-short": { field, min: n } } : { "too-long": { field, max: n } },
  });

export const itemFor = (status: Status, opts: Partial<ItemView> = {}) =>
  ({
    ...item(opts.id ?? `item-${status}`),
    status,
    moves: movesFor(status),
    ...opts,
  }) satisfies ItemView;

export const systemNullProjects = () =>
  ({ ...system, repos: system.repos.map((r) => ({ ...r, project: null })) }) satisfies SystemStatus;

export const renderPayload = `<script>window.__px=1</script><img src=x onerror="window.__px=2">`;
