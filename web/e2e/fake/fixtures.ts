import { readFileSync } from "node:fs";
import type {
  ActorView,
  AgentEntryView,
  AgentMatrixView,
  AgentSeen,
  AgentWait,
  Error as ApiError,
  Applied,
  AssigneeView,
  AssignmentView,
  AttachmentView,
  AutoApproveDefault,
  AutoMergeDefault,
  BlobInfo,
  Board,
  BoardEntry,
  CharterView,
  CiRecState,
  CiStatusView,
  ConsultSessionView,
  ConsultTurnView,
  ContextView,
  CopyView,
  DagView,
  Did,
  DocGate,
  DocKind,
  DocState,
  EventKind,
  EventView,
  ExpertDraft,
  ExpertEverywhere,
  ExpertSave,
  ExpertSaveCode,
  ExpertSaved,
  ExpertSaveRefusal,
  ExpertsAll,
  ExpertView,
  Field,
  Flag,
  FlagKind,
  FlagReason,
  Footprint,
  Health,
  HistoryView,
  ImageReject,
  ItemExperts,
  ItemView,
  ListenEntry,
  ListenRefusal,
  ListenView,
  LivenessState,
  LoginBound,
  LwwLoss,
  MatrixSource,
  MessageView,
  MoveVerdictView,
  MoveView,
  Needs,
  NoteView,
  Op,
  OrcaStateView,
  OwnLogins,
  PauseView,
  PostView,
  Pre,
  PreFailure,
  ProjectChange,
  ProjectEventView,
  ProjectRow,
  ProjectSaved,
  ProjectView,
  PrState,
  PushPolicy,
  Rendered,
  RepoRow,
  RepoState,
  Restored,
  RowId,
  RuleError,
  RulingView,
  SealChanges,
  SealPathView,
  SectionAge,
  Stage,
  Staged,
  StartAgent,
  Status,
  SystemStatus,
  TextField,
  ThreadView,
} from "../../src/api";
import { BREAKS, MIX_LINE_COUNT, MIX_LINES } from "./mix";

const T0 = 1_795_000_000_000;

const EFFORTS = ["low", "medium", "high"];
const LISTED: AgentEntryView[] = [
  {
    name: "claude",
    label: "Claude",
    isDefault: true,
    expert: true,
    own: null,
    models: [
      {
        id: "opus",
        label: "Opus",
        isDefault: true,
        efforts: EFFORTS,
        recommended: true,
        saved: false,
      },
      {
        id: "sonnet",
        label: "Sonnet",
        isDefault: false,
        efforts: EFFORTS,
        recommended: false,
        saved: false,
      },
    ],
  },
  {
    name: "codex",
    label: "Codex",
    isDefault: false,
    expert: true,
    own: null,
    models: [
      {
        id: "gpt-5",
        label: "GPT-5",
        isDefault: true,
        efforts: ["minimal", ...EFFORTS],
        recommended: false,
        saved: false,
      },
      {
        id: "gpt-5-mini",
        label: "GPT-5 mini",
        isDefault: false,
        efforts: [],
        recommended: false,
        saved: false,
      },
    ],
  },
  { name: "opencode", label: "OpenCode", isDefault: false, expert: true, own: null, models: [] },
];
const NO_MODELS = (name: string, label: string): AgentEntryView => ({
  name,
  label,
  isDefault: false,
  expert: true,
  own: null,
  models: [],
});
/** The four agents experts run on (it_4dffe2cdb3). Orca lists no models for the last three. */
export const expertMatrix = (): AgentMatrixView => ({
  ...agentMatrix(),
  agents: [
    LISTED[0],
    NO_MODELS("codex", "Codex"),
    NO_MODELS("opencode", "OpenCode"),
    NO_MODELS("antigravity", "Antigravity"),
  ],
});
export const ROLES = ["coordinator", "product", "architect", "teamlead", "qa"] as const;
export const ROLE_BUILT_IN = { agent: "claude", model: "opus", effort: "medium" };
export const AI_HELP_BUILT_IN = { agent: "claude", model: "haiku", effort: "low" };
export const MATRIX_REASON = "orca agents --json: exit status 2";

export function agentMatrix(source: MatrixSource = "orca"): AgentMatrixView {
  const reason = source === "orca" ? null : MATRIX_REASON;
  switch (source) {
    case "orca":
      return { source, readAt: T0, reason, agents: LISTED };
    case "agents-only":
      return { source, readAt: T0, reason, agents: LISTED.map((a) => ({ ...a, models: [] })) };
    case "stale":
      return { source, readAt: T0 - 600_000, reason, agents: LISTED };
    case "unavailable":
      return { source, readAt: null, reason, agents: [] };
  }
}

const waiting = {
  kind: "waiting-human",
  reason: { "doc-approval": "requirements" },
  raisedAt: T0,
} satisfies Flag;

export const entry = (n: number, flags: Flag[] = []) =>
  ({
    id: `item-${n}`,
    type: "task",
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
    listen: [] as ListenEntry[],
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
    type: "task",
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
  ["approved", "approved", "approved", "approved"],
  ["approved", "pending-review", "missing", "missing"],
  ["draft", "missing", "missing", "missing"],
  ["approved", "changes-requested", "missing", "draft"],
] as const satisfies readonly [DocGate, DocGate, DocGate, DocGate][];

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

/** The card's agent: the next start's entry for open items without an agent, the started agent otherwise. */
export const startAgentOf = (
  e: Pick<BoardEntry, "status" | "assignee">,
): StartAgent | undefined => {
  if (e.status === "draft" || e.status === "planned" || (open(e.status) && e.assignee === "none"))
    return { state: "planned", agent: "claude", model: "opus", effort: "medium" };
  if (typeof e.assignee === "object")
    return {
      state: "started",
      agent: e.assignee.agent.agent,
      model: e.assignee.agent.model,
      effort: "high",
    };
  return undefined;
};
const open = (s: Status) => s !== "done" && s !== "abandoned";

/** Indexes cycle so every status, type, flag, assignee, project, repo appears once n >= 24. */
export function boardOf(n: number, seed = 1): Board {
  const r = rng(seed);
  const entries = Array.from({ length: n }, (_, i): BoardEntry => {
    const type = i % 2 === 0 ? "task" : "spec";
    const assignee = ASSIGNEES[i % ASSIGNEES.length];
    const agent = typeof assignee === "object" ? assignee.agent : null;
    const repo = REPOS[i % REPOS.length];
    const kind = FLAG_KINDS[Math.floor(i / 4) % FLAG_KINDS.length];
    const flags: Flag[] =
      i % 4 === 0
        ? [{ kind, reason: FLAGS[kind], raisedAt: T0 - Math.floor(r() * 72 * HOUR) }]
        : [];
    const status = STATUSES[i % STATUSES.length];
    const startAgent = startAgentOf({ status, assignee });
    return {
      id: idOf(i, seed),
      type,
      title: `Board item ${i + 1}`,
      status,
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
      ...(startAgent && { startAgent }),
    } satisfies BoardEntry;
  });
  return { entries, at: T0 } satisfies Board;
}

export const LIVENESS = [
  "working",
  "idle",
  "blocked",
  "gone",
  "unknown",
] as const satisfies readonly LivenessState[];

export function withLiveness(b: Board): Board {
  let i = 0;
  return {
    ...b,
    entries: b.entries.map((e) =>
      typeof e.assignee === "object" ? { ...e, liveness: LIVENESS[i++ % LIVENESS.length] } : e,
    ),
  };
}

const NO_NEEDS = {
  reason: false,
  quote: false,
  override: false,
  confirmDrop: false,
  supersededBy: false,
  prRef: false,
} satisfies Needs;

export const listenView = (): ListenView => ({
  port: 4417,
  loopback: "127.0.0.1:4417",
  addrs: [],
  candidates: [
    { addr: "192.168.1.20", iface: "en0", tailscale: false },
    { addr: "100.100.1.2", iface: "en5", tailscale: false },
    { addr: "100.101.102.103", iface: "utun4 Tailscale", tailscale: true },
  ],
  desk: true,
});

/** An address held by a network that isn't Tailscale, added without the unencrypted permission (RL15). */
export const notTailscaleEntry: ListenEntry = {
  addr: "100.101.102.103",
  url: "http://100.101.102.103:4417",
  iface: "en0",
  tailscale: false,
  allowUnencrypted: false,
  state: "not-tailscale",
};

export const LISTEN_REFUSALS: Record<ListenRefusal, [number, string]> = {
  "already-on": [409, "Loopback is always on."],
  "loopback-fixed": [409, "Loopback can't be removed."],
  "invalid-address": [422, "Enter an IPv4 or IPv6 address, like 192.168.1.20."],
  "address-not-allowed": [422, "This address can't be used for listening."],
  duplicate: [409, "This address is already added."],
  "too-many": [409, "At most 16 addresses. Remove one first."],
  "unencrypted-not-allowed": [
    409,
    "Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read it and take over your session.",
  ],
  "loopback-only": [403, "Change network access from the computer running Pernix."],
  "not-serving": [409, "This address isn't serving now, so a phone can't reach it."],
  "not-configured": [404, "This address isn't added."],
};
export const listenRefusal = (code: ListenRefusal) => {
  const [status, message] = LISTEN_REFUSALS[code];
  return {
    status,
    body: { kind: "rule", detail: { rule: { listen: { code } } }, message } satisfies ApiError,
  };
};

/** Fixed 21×21 pairing QR rows (version 1 finder patterns); the fake never encodes. */
export const qrRows: string[] = Array.from({ length: 21 }, (_, y) =>
  Array.from({ length: 21 }, (_, x) => {
    const f = (a: number, b: number) =>
      a < 7 &&
      b < 7 &&
      (a === 0 || a === 6 || b === 0 || b === 6 || (a > 1 && a < 5 && b > 1 && b < 5));
    return f(x, y) || f(20 - x, y) || f(x, 20 - y) || (x > 7 && y > 7 && (x * y) % 3 === 0)
      ? "1"
      : "0";
  }).join(""),
);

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
    docs: e.gates ? [doc(e.gates[0]), doc(e.gates[1]), doc(e.gates[2]), doc(e.gates[3])] : null,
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

export const SPEC = "it_5bec000001";
export const ONE_OFF = "it_0ff0000001";
/** Same shape as SPEC; every rendered body and note carries `payload` (R16.6). */
export const PAYLOAD = "it_0000000bad";

export const AT = {
  requirements: "at_00000d0001",
  design: "at_00000d0002",
  tasks: "at_00000d0003",
  review1: "at_00000e0001",
  cases: "at_00000c0001",
  caseReview: "at_00000c0002",
  run1: "at_00000f0001",
  file: "at_00000a0001",
  image: "at_00000b0001",
} as const;

export const DOCS = [
  "requirements",
  "design",
  "test-cases",
  "tasks",
] as const satisfies readonly DocKind[];

export const hashOf = (at: string) => `sha256:${at.slice(3).padStart(64, "0")}`;

export const payload = `${renderPayload}<a href="javascript:window.__px=3">open</a>`;

const claude = {
  agent: { handle: "claude-1", agent: "claude", model: "opus", foreman: false },
} satisfies ActorView;
const codex = {
  agent: { handle: "codex-1", agent: "codex", model: "gpt-5", foreman: false },
} satisfies ActorView;

/** Daemon `markdown.rs` block shape without `data-sl` marks (`mix.ts` has them): one `<div data-l="from-to">` per depth-0 block; 12 lines. */
export const docBody = (title: string) =>
  [
    [1, 1, `<h1>${title}</h1>`],
    [3, 4, "<p>First paragraph<br />\nsecond line.</p>"],
    [6, 8, "<ul>\n<li>one</li>\n<li>two</li>\n<li>three</li>\n</ul>"],
    [10, 12, "<pre><code>code\n</code></pre>"],
  ]
    .map(([a, b, h]) => `<div data-l="${a}-${b}">\n${h}\n</div>\n`)
    .join("");

/** `n` one-line daemon blocks with a blank line between: lines 1, 3, 5, ... (2n - 1 lines). */
export const blocksDoc = (n: number) =>
  Array.from(
    { length: n },
    (_, i) => `<div data-l="${2 * i + 1}-${2 * i + 1}">\n<p>Block ${i + 1}</p>\n</div>\n`,
  ).join("");

const md = (
  id: string,
  name: string,
  kind: AttachmentView["kind"],
  at: number,
  by: ActorView = claude,
) => attachment({ id, name, kind, by, at, lines: 12, size: 400, hash: hashOf(id) });

const note = (id: string, number: number, file: string, o: Partial<NoteView> = {}): NoteView => ({
  id,
  number,
  file,
  lines: { start: 3, end: 4 },
  excerpt: "First paragraph",
  author: "human",
  at: T0,
  body: `Note ${number}`,
  bodyHtml: `<p>Note ${number}</p>`,
  state: "draft",
  submission: null,
  ...o,
});

export const flag = {
  docApproval: (d: DocKind = "design") =>
    ({ kind: "waiting-human", reason: { "doc-approval": d }, raisedAt: T0 }) satisfies Flag,
  mergePermission: {
    kind: "waiting-human",
    reason: "merge-permission",
    raisedAt: T0,
  } satisfies Flag,
  roundCap: (s: Stage = "code-review") =>
    ({ kind: "waiting-foreman", reason: { "round-cap": s }, raisedAt: T0 }) satisfies Flag,
};

export const merging: ItemView = itemFor("pr", {
  id: "it_ae00000001",
  title: "Merge fixture",
  pr: {
    number: 42,
    head: "abcdef0123456789",
    ci: "pending",
    ciAt: T0,
    conflict: false,
    verdict: "pending",
    verdictAt: null,
    permission: null,
    merged: null,
    cleanupDone: false,
  },
  flags: [flag.mergePermission],
});

const prWith = (id: string, permission: number | null, merged: string | null): ItemView =>
  itemFor("pr", {
    id,
    title: "Revoke fixture",
    pr: { ...(merging.pr as NonNullable<ItemView["pr"]>), permission, merged },
  });
export const prGranted = prWith("it_ae00000011", T0, null);
export const prUnset = prWith("it_ae00000012", null, null);
export const prMerged = prWith("it_ae00000013", T0, "fedcba9876543210");

export const capped = (status: Status = "code-review"): ItemView => {
  const v = itemFor(status, {
    id: "it_ae00000002",
    title: "Cap fixture",
    flags: [flag.roundCap()],
  });
  return { ...v, review: { ...v.review, rejections: 3, heldSince: T0 } };
};

export const spec: ItemView = {
  ...item(SPEC),
  type: "spec",
  autoMergeSetting: { own: null, default: false },
  status: "specifying",
  title: "Spec fixture",
  docs: [
    {
      gate: "approved",
      current: AT.requirements,
      submittedAt: T0,
      approval: {
        by: "human",
        via: "cli",
        quote: null,
        at: T0 + 1000,
        hash: hashOf(AT.requirements),
      },
      changesOn: null,
    },
    {
      gate: "pending-review",
      current: AT.design,
      submittedAt: T0 + 2000,
      approval: null,
      changesOn: null,
    },
    { gate: "missing", current: null, submittedAt: null, approval: null, changesOn: null },
    { gate: "draft", current: AT.tasks, submittedAt: null, approval: null, changesOn: null },
  ],
  attachments: [
    md(AT.requirements, "requirements.md", { "spec-doc": "requirements" }, T0),
    md(AT.design, "design.md", { "spec-doc": "design" }, T0 + 2000),
    md(AT.tasks, "tasks.md", { "spec-doc": "tasks" }, T0 + 3000),
    md(AT.review1, "review-1.md", { "review-report": 1 }, T0 + 4000, codex),
    md(AT.cases, "qa-cases.md", "qa-cases", T0 + 5000),
    md(AT.caseReview, "qa-case-review.md", "qa-case-review", T0 + 6000, codex),
    md(AT.run1, "qa-run-1.md", "qa-run", T0 + 7000),
  ],
  notes: [
    note("nt_0000000001", 1, "design.md", { state: "sent", submission: "rc_0000000001" }),
    note("nt_0000000002", 2, "design.md", { lines: { start: 6, end: 8 }, excerpt: "one" }),
  ],
  submissions: [
    {
      id: "rc_0000000001",
      by: "human",
      at: T0 + 1500,
      target: AT.design,
      notes: ["nt_0000000001"],
    },
  ],
  review: {
    rounds: [
      {
        n: 1,
        from: null,
        to: "aaaaaaa1",
        report: AT.review1,
        reviewer: codex,
        verdict: "changes-requested",
      },
      { n: 2, from: "aaaaaaa1", to: "bbbbbbb2", report: null, reviewer: codex, verdict: null },
    ],
    rejections: 1,
    overrides: 0,
    heldSince: null,
    lastReviewed: "aaaaaaa1",
  },
  qa: {
    phase: "execution",
    caseAuthor: claude,
    cases: AT.cases,
    caseReviewer: codex,
    caseVerdict: "pass",
    runs: [
      {
        attachment: AT.run1,
        by: claude,
        head: "bbbbbbb2cccc",
        at: T0 + 7000,
        cases: [
          { case: "cases/login.md", outcome: "pass", waiver: null },
          { case: "cases/upload.md", outcome: { fail: "code" }, waiver: null },
          { case: "cases/offline.md", outcome: "blocked", waiver: null },
          {
            case: "cases/env.md",
            outcome: { fail: "env" },
            waiver: { reason: "Staging is down", followUp: "it_0000000002" },
          },
        ],
      },
    ],
    rejections: 1,
    overrides: 0,
    heldSince: null,
  },
  flags: [flag.docApproval("design")],
};

export const oneOff: ItemView = {
  ...item(ONE_OFF),
  title: "One-off fixture",
  attachments: [
    md(AT.file, "plan.md", "file", T0, "human"),
    attachment({ id: AT.image, name: "shot.png", media: "png", hash: hashOf(AT.image) }),
  ],
  notes: [note("nt_0000000003", 1, "plan.md")],
};

export const payloadSpec: ItemView = {
  ...spec,
  id: PAYLOAD,
  notes: spec.notes.map((n) => ({ ...n, bodyHtml: payload })),
};

export const LINES = "it_0115e50001";
const LINE_DOCS: [string, Rendered][] = [
  ["mix.md", { html: MIX_LINES, lines: MIX_LINE_COUNT }],
  ...Object.entries(BREAKS).map(([k, r]): [string, Rendered] => [`break-${k}.md`, r]),
];
export const lines: ItemView = {
  ...item(LINES),
  title: "Line marks fixture",
  attachments: LINE_DOCS.map(([name, r], i) => ({
    ...md(`at_000015000${i + 1}`, name, "file", T0 + i, "human"),
    lines: r.lines ?? null,
  })),
};

/** Note id -> target attachment id (NoteView has only the file name). */
export const noteTarget: Record<string, string> = {
  nt_0000000001: AT.design,
  nt_0000000002: AT.design,
  nt_0000000003: AT.file,
};

export const renderedOf: Record<string, Rendered> = Object.fromEntries(
  [spec, oneOff, payloadSpec].flatMap((v) =>
    v.attachments
      .filter((a) => a.media === "markdown")
      .map((a) => [
        `${v.id}/${a.id}`,
        {
          html: v.id === PAYLOAD ? `<div data-l="1-12">\n${payload}\n</div>\n` : docBody(a.name),
          lines: a.lines ?? 0,
        },
      ]),
  ),
);
lines.attachments.forEach((a, i) => {
  renderedOf[`${LINES}/${a.id}`] = LINE_DOCS[i][1];
});

/** `markdown-all.md` as the daemon renders it; `crates/pernix-api/tests/markdown_fixture.rs` pins the bytes. */
const fixture = (name: string) =>
  readFileSync(new URL(`../fixtures/${name}`, import.meta.url), "utf8");
export const MD_ALL = "it_0d0ca11001";
export const MD_ALL_HTML = fixture("markdown-all.html");
const mdAllText = fixture("markdown-all.md");
/** SPEC-shaped item: the design doc and one thread post carry the fixture render. */
export const mdAll: ItemView = {
  ...spec,
  id: MD_ALL,
  title: "Markdown fixture",
  threads: [thread({ posts: [post({ body: mdAllText, bodyHtml: MD_ALL_HTML })] })],
};
renderedOf[`${MD_ALL}/${AT.design}`] = {
  html: MD_ALL_HTML,
  lines: mdAllText.split("\n").length - 1,
};

export const autoMergeDefault: AutoMergeDefault = { on: false };
export const autoApproveDefault: AutoApproveDefault = { on: true };
export const autoApproveHumanOnly = {
  status: 403,
  body: {
    kind: "rule",
    detail: { rule: { "human-only": { action: "set-auto-approve" } } },
    message: "only the human may perform SetAutoApprove",
  } satisfies ApiError,
};
export const autoMergeHumanOnly = {
  status: 403,
  body: {
    kind: "rule",
    detail: { rule: { "human-only": { action: "set-auto-merge" } } },
    message: "only the human may perform SetAutoMerge",
  } satisfies ApiError,
};

export type RestoreRefusal =
  | "human-only"
  | "not-tampered"
  | "seal-source-missing"
  | { unclean: string[] };

/** Daemon restore refusals: `Who::human_only(Override)` 403 rule; store codes 409 (store error.rs texts). */
export const restoreRefusal = (
  r: RestoreRefusal,
  item: string,
): { status: number; body: ApiError } => {
  if (r === "human-only")
    return {
      status: 403,
      body: {
        kind: "rule",
        detail: { rule: { "human-only": { action: "override" } } },
        message: "only the human may perform Override",
      },
    };
  const [code, message] =
    r === "not-tampered"
      ? [r, "this item is not tampered (never sealed, or it matches its seal); nothing to restore"]
      : r === "seal-source-missing"
        ? [
            r,
            "the commit that sealed this item is not in the pernix branch history; nothing changed",
          ]
        : [
            "unclean",
            `${r.unclean.length} local edit(s) in this item: ${r.unclean.join(", ")}. Commit or discard the local edit, or delete it if git ignores it, then restore.`,
          ];
  return {
    status: 409,
    body: { kind: "store", detail: { store: { code, item, path: null } }, message },
  };
};

export const searchRefused = (text: string) =>
  textRefused("body", text === "" ? "too-short" : "too-long", text === "" ? 1 : 200);

export const SEARCH_MAX = 200;

export const TAMPERED: SealPathView[] = [
  { path: "item.md", change: "changed" },
  { path: "notes/extra.md", change: "added" },
  { path: "shot.png", change: "changed" },
  { path: renderPayload, change: "removed" },
];

const blob = (size: number, n: number): BlobInfo => ({ size, oid: `${n}`.repeat(40).slice(0, 40) });

/** One diff per `TAMPERED` path: text, added, binary (`text: null`), markup path removed and truncated. */
export const sealChanges = (item: string) =>
  ({
    item,
    sealedCommit: "c0ffee0123456789abcdef0123456789abcdef01",
    paths: [
      {
        path: "item.md",
        change: "changed",
        text: `@@ -1,2 +1,2 @@\n-title: Sealed\n+title: Changed\n+${renderPayload}\n`,
        truncated: false,
        sealed: blob(120, 1),
        current: blob(140, 2),
      },
      {
        path: "notes/extra.md",
        change: "added",
        text: "@@ -0,0 +1 @@\n+new\n",
        truncated: false,
        sealed: null,
        current: blob(4, 3),
      },
      {
        path: "shot.png",
        change: "changed",
        text: null,
        truncated: false,
        sealed: blob(2048, 4),
        current: blob(4096, 5),
      },
      {
        path: renderPayload,
        change: "removed",
        text: `@@ -1 +0,0 @@\n-${renderPayload}\n`,
        truncated: true,
        sealed: blob(64, 6),
        current: null,
      },
    ],
  }) satisfies SealChanges;

export const restored = (item: string, paths: SealPathView[] = TAMPERED) =>
  ({ item, paths }) satisfies Restored;

export const tamperedItem = (id = "it_7a3e000001", paths: SealPathView[] = TAMPERED) =>
  itemFor("done", {
    id,
    title: "Tampered fixture",
    seal: "mismatch",
    tampered: paths,
    flags: [{ kind: "tampered", reason: "seal-mismatch", raisedAt: T0 }],
  });

/** web-nav F1: the last three keys differ from their names; `Claude-Forvox-PA` sorts before `pernix-e2e-sandbox`. */
export const NAV_PROJECTS = [
  { key: "orca-1", name: "pernix-e2e-sandbox" },
  { key: "orca-2", name: "Claude-Forvox-PA" },
  { key: "orca-3", name: "zeta-empty" },
];
export const PROJECT_ROWS = [
  { key: "pernix", name: "Core Platform" },
  { key: "alpha", name: "Alpha Project" },
  ...NAV_PROJECTS,
];

export const withProjects = (s: SystemStatus = system, projects = PROJECT_ROWS) =>
  ({ ...s, projects }) satisfies SystemStatus;

/** Entry with `moves` (opt-in); `needsAssignee` marks every allowed move `needs.assignee`. */
export const entryWithMoves = (
  e: BoardEntry,
  o: { moves?: ItemView["moves"]; needsAssignee?: boolean } = {},
): BoardEntry => {
  const moves = (o.moves ?? movesFor(e.status)).map((m) =>
    o.needsAssignee && typeof m.verdict === "object" && "allowed" in m.verdict
      ? { ...m, verdict: { allowed: { needs: { ...m.verdict.allowed.needs, assignee: true } } } }
      : m,
  ) as ItemView["moves"];
  return { ...e, moves };
};

export const LOCKS: Field[] = [
  "type",
  "project",
  "repo",
  "agent",
  "model",
  "effort",
  "assignee",
  "title",
  "description",
  "dependency",
  { skip: "qa" },
  { "auto-approve": "design" },
  "auto-merge",
];

export const PR_URL = "https://github.example/acme/widgets/pull/42";
export const RUN_URL = "https://github.example/acme/widgets/actions/runs/7";

export const CHECKS = [
  { name: "build", state: "pass", url: `${RUN_URL}/job/1`, at: T0 },
  { name: "test", state: "fail", url: `${RUN_URL}/job/2`, at: T0 + 1000 },
  { name: "lint", state: "running", at: T0 + 2000 },
] satisfies PrState["checks"];

export const withPrLinks = (v: ItemView = merging): ItemView => ({
  ...v,
  prUrl: PR_URL,
  pr: v.pr && { ...v.pr, checks: CHECKS, runUrl: RUN_URL },
});

export const MACHINES = { won: "mac-7f3a", lost: "linux-02c1" } as const;

/** An `lww` loss; `served` adds `fields`, `wonOn`, `lostOn` (opt-in). */
export const lwwLoss = (served = true, o: Partial<LwwLoss> = {}) =>
  ({
    wonAt: T0,
    lostAt: T0 - 60_000,
    itemMd: "---\ntitle: Lost title\n---\n",
    state: "{}",
    ...(served ? { fields: ["title"], wonOn: MACHINES.won, lostOn: MACHINES.lost } : {}),
    ...o,
  }) satisfies LwwLoss;

export const UNREAD = "it_00e0ad0001";
const unreadPosts = [
  post({ id: "po_00e0ad0001", unread: false }),
  post({ id: "po_00e0ad0002", author: claude, at: T0 + 1000, unread: true, needsReply: true }),
  post({ id: "po_00e0ad0003", author: claude, at: T0 + 2000, unread: true }),
];
export const unread: ItemView = {
  ...item(UNREAD),
  title: "Unread fixture",
  threads: [
    thread({
      id: "th_00e0ad0001",
      title: "Retry budget for flaky CI",
      unread: true,
      posts: unreadPosts,
    }),
    thread({
      id: "th_00e0ad0002",
      title: null,
      unread: false,
      posts: [post({ id: "po_00e0ad0004", at: T0 + 3000, unread: false })],
    }),
  ],
};
export const unreadAgent: ItemView = {
  ...unread,
  threads: unread.threads.map(({ unread: _, ...t }) => ({
    ...t,
    posts: t.posts.map(({ unread: _, ...p }) => p),
  })),
};

export const reviewed: ItemView = {
  ...spec,
  status: "code-review",
  flags: [],
  attachments: [
    ...spec.attachments,
    md("at_00000e0002", "review-2.md", { "review-report": 2 }, T0 + 4500, codex),
  ],
  review: {
    ...spec.review,
    rounds: [
      { ...spec.review.rounds[0], findings: 3 },
      {
        n: 2,
        from: "aaaaaaa1",
        to: "bbbbbbb2",
        report: "at_00000e0002",
        reviewer: codex,
        verdict: "changes-requested",
        findings: 1,
      },
      {
        n: 3,
        from: "bbbbbbb2",
        to: "ccccccc3",
        report: null,
        reviewer: codex,
        verdict: null,
        findings: null,
      },
    ],
    rejections: 2,
    lastReviewed: "bbbbbbb2",
    cap: 3,
  },
  qa: { ...item(SPEC).qa, cap: 3 },
};

export const caseReviewed: ItemView = {
  ...spec,
  status: "qa",
  flags: [],
  attachments: spec.attachments.filter((a) => a.id !== AT.run1),
  review: { ...spec.review, cap: 3 },
  qa: {
    ...spec.qa,
    phase: "cases",
    caseVerdict: "changes-requested",
    runs: [],
    cap: 3,
    caseReviews: [
      { case: "docs/test-cases/feature/login.md", verdict: "pass", note: null },
      { case: "docs/test-cases/feature/upload.md", verdict: "pass", note: null },
      {
        case: "docs/test-cases/feature/offline.md",
        verdict: "changes-requested",
        note: "Step 3 has no expected result",
      },
      { case: "docs/test-cases/product/onboarding.md", verdict: "pass", note: null },
      { case: "docs/test-cases/product/billing.md", verdict: "pass", note: null },
      { case: "cases/env.md", verdict: "pass", note: null },
    ],
  },
};

const invalid = (e: BoardEntry, to: Status): ItemView["moves"] =>
  movesFor(e.status).map((m) =>
    m.to === to
      ? {
          to,
          verdict: {
            rejected: {
              error: { "invalid-transition": { ty: e.type, from: e.status, to } },
              needs: NO_NEEDS,
            },
          },
        }
      : m,
  ) as ItemView["moves"];
const skipping = (n: number, status: Status, skips: Stage[], to: Status): BoardEntry => {
  const e = { ...entry(n), status, skips };
  return { ...e, moves: invalid(e, to) };
};
/** item-10 refused QA reads "Only after In Progress" given its skips. */
export const skipsBoard: Board = {
  ...board,
  entries: [
    ...board.entries,
    skipping(10, "planned", ["code-review"], "qa"),
    skipping(11, "in-progress", ["qa"], "pr"),
  ],
};

export const HANDLE = "term_8ca9cf0a-71d4-4b8e-9c5e-2f0a1b3c4d5e";
const AGENT = { handle: HANDLE, agent: "claude", model: "opus" };
/** p110 C9: an inline-code handle (a TermLink), the same text in prose and in a fenced block (plain). */
export const handlePost = post({
  id: "po_00e0ad0010",
  author: { agent: { ...AGENT, foreman: false } },
  body: `Ran in \`${HANDLE}\`, prose ${HANDLE}.`,
  bodyHtml: `<p>Ran in <code>${HANDLE}</code>, prose ${HANDLE}.</p><pre><code>${HANDLE}\n</code></pre>`,
});
export const assignment = (o: Partial<AssignmentView> = {}): AssignmentView => ({
  dispatch: "ctx_7b2b7c647a30",
  task: "task_1f07efe1b990",
  worktree: "/scratch/worktrees/pernix/watch-cursor",
  actor: { agent: { ...AGENT, foreman: false } },
  started: T0 - HOUR,
  end: null,
  lastPushed: "4e1b9c0aa11ce5f0",
  pause: null,
  worktreeFate: null,
  liveness: { state: "working", since: T0 - 12 * 60_000, heartbeat: T0, observedAgeMs: null },
  ...o,
});
const failed = assignment({
  dispatch: "ctx_0a1b2c3d4e5f",
  task: "task_0a1b2c3d4e5f",
  started: T0 - 20 * HOUR,
  end: { at: T0 - 19 * HOUR, reason: "failed", cause: "dispatch lost on restart" },
  lastPushed: "2f8e7aa0c0ffee00",
  liveness: undefined,
});
const live = (state: LivenessState, observedAgeMs: number | null = null) =>
  assignment({
    liveness: { state, since: T0 - 12 * 60_000, heartbeat: T0 - 6 * 60_000, observedAgeMs },
  });
const running = (
  id: string,
  state: LivenessState,
  flags: Flag[] = [],
  observedAgeMs: number | null = null,
): ItemView =>
  itemFor("in-progress", {
    id,
    title: `Watch cursor ${state}`,
    agent: "claude",
    model: "opus",
    effort: "medium",
    assignee: { agent: AGENT },
    branch: "watch-cursor",
    assignments: [failed, live(state, observedAgeMs)],
    flags,
  });
const dropMoves = () => {
  const drop = movesFor("in-progress", "confirm-drop").find((m) => m.to === "code-review");
  return movesFor("in-progress").map((m) =>
    m.to === "planned" && drop ? { ...m, verdict: drop.verdict } : m,
  ) as ItemView["moves"];
};
const ready = (id: string, o: Partial<ItemView> = {}) =>
  itemFor("planned", {
    id,
    title: "Ready to start",
    agent: "claude",
    model: "opus",
    effort: "medium",
    assignee: "none",
    ...o,
  });
export const ASSIGN = {
  ready: ready("it_a55e000001"),
  requested: ready("it_a55e000002", {
    title: "Start requested",
    startRequest: { by: "human", at: T0, restart: false },
  }),
  noModel: ready("it_a55e000003", {
    title: "Agent only",
    agent: "opencode",
    model: null,
    effort: null,
    startRequest: { by: "human", at: T0, restart: false },
  }),
  working: running("it_a55e000004", "working"),
  blocked: running("it_a55e000005", "blocked", [
    { kind: "waiting-human", reason: "agent-blocked", raisedAt: T0 - 12 * 60_000 },
  ]),
  gone: {
    ...running("it_a55e000006", "gone", [
      { kind: "attention", reason: "terminal-gone", raisedAt: T0 - 6 * 60_000 },
    ]),
    moves: dropMoves(),
  },
  frozen: running("it_a55e000007", "working", [], 240_000),
  human: itemFor("in-progress", {
    id: "it_a55e000008",
    title: "Run the repo add on the other machine",
    type: "spike",
    assignee: "human",
    skips: ["code-review", "qa", "pr"],
    spike: { report: null, accepted: null },
  }),
  done: { ...running("it_a55e000009", "working"), status: "done", writable: true },
  pushed: {
    ...running("it_a55e00000a", "working"),
    assignments: [
      { ...failed, pushedAt: T0 - 20 * HOUR },
      { ...live("working"), pushedAt: T0 - 5 * 60_000 },
    ],
  },
} satisfies Record<string, ItemView>;
ASSIGN.done.assignments = [
  failed,
  { ...assignment({ liveness: undefined }), end: { at: T0, reason: "done", cause: null } },
];

export const dagCapped: ItemView = itemFor("in-progress", {
  id: "it_dac0000001",
  type: "spec",
  flags: [{ kind: "waiting-foreman", reason: "dag-cap", raisedAt: T0 }],
  dag: {
    from: null,
    at: T0,
    approved: 1,
    total: 2,
    lost: [],
    coords: (["1", "2"] as const).map((coord, i) => ({
      coord,
      title: `Task ${coord}`,
      state: i ? "escalated" : "approved",
      round: 3,
      verdict: null,
      rework: 2,
      task: `task_${coord}`,
      reworkTask: null,
      removed: false,
      escalatedAt: i ? T0 : null,
    })),
  } satisfies DagView,
});

/** DAG override: coords 1 and 2 escalated, 3 escalated but removed, 4 approved. */
export const dagTwo: ItemView = {
  ...dagCapped,
  id: "it_dac0000003",
  title: "DAG override fixture",
  dag: {
    ...(dagCapped.dag as DagView),
    approved: 1,
    total: 3,
    coords: (["1", "2", "3", "4"] as const).map((coord) => ({
      coord,
      title: `Task ${coord}`,
      state: coord === "4" ? "approved" : "escalated",
      round: 3,
      verdict: null,
      rework: 2,
      task: `task_${coord}`,
      reworkTask: null,
      removed: coord === "3",
      escalatedAt: coord === "4" ? null : T0,
    })),
  },
};

export const startRefusal = (r: "nothing-held" | "assignment-open" | "actor-not-allowed") => ({
  status: 409,
  body: ruleError(
    r === "actor-not-allowed" ? { "actor-not-allowed": { role: "AG", action: "start" } } : r,
  ),
});

const DAG_STATES = ["approved", "approved", "awaiting-impl", "verifying", "escalated"] as const;
/** 04: coords 1-2 approved, 3 open, 4 removed, 5 escalated; 2 of 4 done. */
export const dagSpec: ItemView = {
  ...spec,
  id: "it_dac0000002",
  title: "DAG progress fixture",
  status: "in-progress",
  moves: movesFor("in-progress"),
  docs: spec.docs?.map((d, i) =>
    d.current === null
      ? d
      : {
          ...d,
          gate: "approved",
          approval: {
            by: "human",
            via: "cli",
            quote: null,
            at: T0 + 1000,
            hash: hashOf(AT[DOCS[i] as keyof typeof AT]),
          },
        },
  ) as ItemView["docs"],
  flags: [{ kind: "waiting-foreman", reason: "dag-cap", raisedAt: T0 }],
  dag: {
    from: "tasks.md",
    at: T0,
    approved: 2,
    total: 4,
    lost: [],
    coords: DAG_STATES.map((state, i) => ({
      coord: `${i + 1}`,
      title: `Task ${i + 1}`,
      state,
      round: state === "awaiting-impl" ? 0 : 1,
      verdict: state === "approved" ? "approve" : null,
      rework: state === "escalated" ? 2 : 0,
      task: `task_${i + 1}`,
      reworkTask: null,
      removed: i === 3,
      escalatedAt: state === "escalated" ? T0 : null,
    })),
  },
};

/** Move to Code Review refused: DAG tasks 3 and 5 open of 4. */
export const dagIncomplete = {
  status: 409,
  body: ruleError(
    report({ "dag-incomplete": { open: 2, total: 4 } }, ["dag-complete"], ["dag-complete"]),
  ),
};

export const NEEDS_NOW = T0;
export const message = (o: Partial<MessageView> = {}): MessageView => ({
  id: "ms_3f9a01c2d4",
  kind: "new-item",
  state: "waiting",
  at: T0 - 60_000,
  text: "The board jumps when I drag",
  textHtml: "<p>The board jumps when I drag</p>",
  images: [],
  asks: [],
  ...o,
});
export const question = (text = "Which column?"): Partial<MessageView> => ({
  state: "question",
  asks: [{ at: T0 - 30_000, text, html: `<p>${text}</p>` }],
});
const ago = (ms: number) => T0 - ms;
const needsRow = (
  id: string,
  title: string,
  status: Status,
  reason: FlagReason,
  ageMs: number,
  assignee: AssigneeView = "human",
) => ({
  ...entry(0, [{ kind: "waiting-human", reason, raisedAt: ago(ageMs) }]),
  id,
  title,
  status,
  statusSince: ago(ageMs),
  assignee,
});
const DAY = 24 * HOUR;
export const NEEDS = {
  merges: ["it_1c8f5b7e20", "it_4ac61e9b25", "it_8b21e0f7a3"],
  doc: "it_f08e3b1d67",
  proposal: "it_b7e41f02a8",
  thread: "it_29f7c4b0ea",
  blocked: "it_5d0a6c3e91",
} as const;
export const needsBoard = {
  at: T0,
  entries: [
    needsRow(
      NEEDS.merges[0],
      "Fix CI cache key on Windows",
      "pr",
      "merge-permission",
      2 * DAY,
      ASSIGNEES[1],
    ),
    needsRow(
      NEEDS.merges[1],
      "Embed the web app with ETag and CSP",
      "pr",
      "merge-permission",
      DAY,
      ASSIGNEES[0],
    ),
    needsRow(
      NEEDS.merges[2],
      "Copy install.sh with the per-marketplace ledger",
      "pr",
      "merge-permission",
      5 * HOUR,
      ASSIGNEES[0],
    ),
    needsRow(
      NEEDS.doc,
      "Release bootstrap with a checksum manifest: Design",
      "specifying",
      { "doc-approval": "design" },
      DAY + HOUR,
    ),
    needsRow(
      "it_3f9a01c2d4",
      "Watch command with cursor replay: Requirements",
      "specifying",
      { "doc-approval": "requirements" },
      3 * HOUR,
    ),
    needsRow(
      NEEDS.proposal,
      "Research an agent list command",
      "draft",
      "proposal",
      6 * HOUR,
      "none",
    ),
    needsRow(
      NEEDS.thread,
      "Migrate plan notes onto the board",
      "planned",
      { "thread-turn": "th_0a1b2c3d4e" },
      40 * 60_000,
    ),
    needsRow(
      NEEDS.blocked,
      "Watch doorbell wake",
      "in-progress",
      "agent-blocked",
      2 * HOUR,
      ASSIGNEES[0],
    ),
    entry(9),
  ],
} satisfies Board;

export const SYS_NOW = T0;
export const SYS_COMMAND = "gh auth login --hostname github.example";
export const PUSH_REASON = "GitHub refused the login octo (login expired)";
export const PUSH_COMMAND = "git -C /scratch/pernix/data/acme-pushlogin push origin pernix";
export const FETCH_COMMAND = "git -C /scratch/pernix/data/acme-fetchlogin fetch origin pernix";

export const ciView = (state: CiRecState, o: Partial<CiStatusView> = {}): CiStatusView => ({
  state,
  items: 4,
  headMismatch: 0,
  lastOk: T0 - 120_000,
  next: T0 + 30_000,
  until: null,
  command: null,
  ...o,
});

const repoRow = (repo: string, state: RepoState, o: Partial<RepoRow> = {}): RepoRow => ({
  repo,
  name: repo,
  path: `/scratch/clones/${repo}`,
  project: "pernix",
  login: "octo",
  lastPush: T0 - 40_000,
  lastFetch: T0 - 180_000,
  items: 12,
  state,
  ...o,
});

export const REPO_STATES: RepoRow[] = [
  repoRow("acme/widgets", "in-sync", { ci: ciView("polling") }),
  repoRow("acme/gadgets", "local-commits-only", { lastPush: null, ci: ciView("offline") }),
  repoRow(
    "acme/push",
    { "push-failing": { reason: PUSH_REASON } },
    {
      ci: ciView("rate-limited", { until: T0 + 25 * 60_000 }),
    },
  ),
  repoRow(
    "acme/pushlogin",
    { "push-needs-credentials": { command: PUSH_COMMAND } },
    {
      ci: ciView("auth-failed", { command: SYS_COMMAND }),
    },
  ),
  repoRow(
    "acme/fetch",
    { "fetch-failing": { reason: "network unreachable" } },
    {
      ci: ciView("gh-missing", { command: SYS_COMMAND, lastOk: null, next: null }),
    },
  ),
  repoRow(
    "acme/fetchlogin",
    { "fetch-needs-credentials": { command: FETCH_COMMAND } },
    {
      ci: ciView("no-access"),
    },
  ),
  repoRow("acme/nologin", "needs-login", { login: null, ci: ciView("bad-output") }),
  repoRow("notes", "skipped-not-git", {
    project: null,
    login: null,
    lastPush: null,
    lastFetch: null,
    items: 0,
  }),
  repoRow("acme/broken", { unreadable: { reason: "index.json is not valid JSON" } }),
];

export const ORCA_STATES = {
  connected: {
    connected: { appVersion: "1.4.0", runtimeId: "rt-1", protocol: 3, lastRead: T0 - 1_000 },
  },
  degraded: {
    degraded: {
      appVersion: "1.4.0",
      protocol: 3,
      cli: [],
      off: [],
      partial: [],
      lastRead: T0 - 2_000,
    },
  },
  unsupported: { unsupported: { appVersion: "0.9.0", reasons: [] } },
  unavailable: {
    unavailable: { reason: "connection refused", since: new Date(2026, 10, 13, 14, 31).getTime() },
  },
} satisfies Record<string, OrcaStateView>;

export const systemHealthy = {
  ...system,
  daemon: {
    ...system.daemon,
    version: "0.1.0",
    build: "3f9a01c",
    uptimeMs: (3 * 24 + 4) * 3_600_000,
    uiAddr: "127.0.0.1:4417",
    cliSocket: "/scratch/pernixd.sock",
    startsAtLogin: { manager: "launchd", crashRestart: true },
    orcaInstallDir: "/scratch/orca-install",
    watchJournal: { at: T0, bytes: 4096 },
    readMarks: { at: T0, bytes: 512 },
    web: "embedded",
  },
  orca: { ...system.orca, state: ORCA_STATES.connected, terminals: 14, projects: 3 },
  sync: {
    reposScanned: 2,
    lastPush: T0 - 40_000,
    lastFetch: T0 - 180_000,
    commitsWaiting: 0,
    ownLogins: ["octo", "octo-work"],
  },
  repos: [REPO_STATES[0], REPO_STATES[1], REPO_STATES[7]].map(({ ci, ...r }) => r),
  projects: [{ key: "pernix", name: "Core Platform" }],
  agents: { source: "orca", readAt: T0, reason: null },
  inProgress: { count: 3, limit: 5 },
} satisfies SystemStatus;

export const ORCA_SOCKET =
  "/scratch/orca/runtime-directory-with-a-long-name-for-wrapping/orca.sock";
export const systemFields = {
  ...systemHealthy,
  daemon: { ...systemHealthy.daemon, host: "build-mac" },
  orca: { ...systemHealthy.orca, socket: ORCA_SOCKET, terminalsWithItems: 5 },
} satisfies SystemStatus;

export const systemAll = {
  ...systemHealthy,
  sync: { ...systemHealthy.sync, reposScanned: 8, commitsWaiting: 7 },
  repos: REPO_STATES,
} satisfies SystemStatus;

/** 11 Project: rows out of name order; Delta Project has no repos or items on `boardOf(24)`. */
export const systemProjects = {
  ...systemHealthy,
  repos: [
    repoRow("repo-a1", "in-sync", {
      project: "alpha",
      lastPush: T0 - 180_000,
      lastFetch: T0 - 40_000,
    }),
    repoRow("repo-a2", { "push-failing": { reason: PUSH_REASON } }, { project: "alpha" }),
    repoRow("repo-b1", "local-commits-only", { project: "beta", lastPush: null }),
    repoRow("notes", "skipped-not-git", { project: null }),
  ],
  projects: [
    { key: "beta", name: "Beta Project" },
    { key: "alpha", name: "Alpha Project" },
    { key: "delta", name: "Delta Project" },
  ],
} satisfies SystemStatus;

/** W5 project: `?project=` and `ProjectView.project` carry the name (R1.1, D1); the name is key-shaped and differs from the key (R2.5). */
export const PROJECT_KEY = "sample";
export const projectRow = { key: PROJECT_KEY, name: "sample-web" } satisfies ProjectRow;

const peId = (tag: string, n: number) => `pe_${tag}${n.toString(16).padStart(9, "0")}`;

export const charterView = (version = 1, o: Partial<CharterView> = {}) =>
  ({
    rev: peId("c", version),
    version,
    text: `Charter version ${version}`,
    html: `<p>Charter version ${version}</p>`,
    by: "human",
    at: T0 + version * 1000,
    ...o,
  }) satisfies CharterView;

export const mdAllCharter = charterView(1, { text: mdAllText, html: MD_ALL_HTML });

export const rulingView = (n = 1, o: Partial<RulingView> = {}) =>
  ({
    id: peId("a", n),
    quote: `Ruling ${n}`,
    given: T0,
    source: "ui",
    by: "human",
    at: T0 + n * 1000,
    ...o,
  }) satisfies RulingView;

export const contextView = (n = 1, o: Partial<ContextView> = {}) =>
  ({
    id: peId("b", n),
    kind: "path",
    path: `docs/context-${n}.md`,
    why: `Context ${n}`,
    by: "human",
    at: T0 + n * 1000,
    ...o,
  }) satisfies ContextView;

export const projectView = (o: Partial<ProjectView> = {}) =>
  ({
    project: projectRow.name,
    charter: charterView(),
    conflicts: [],
    rulings: [rulingView()],
    context: [contextView()],
    repos: 2,
    unreadable: [],
    ...o,
  }) satisfies ProjectView;

export const projectEvents = (n: number): ProjectEventView[] =>
  Array.from({ length: n }, (_, i): ProjectEventView => {
    const k = n - i;
    const base = { id: peId("e", k), by: "human" as const, at: T0 + k * 1000 };
    if (k % 3 === 1) return { ...base, kind: "charter-saved", charter: charterView(k) };
    if (k % 3 === 2) return { ...base, kind: "ruling-added", ruling: rulingView(k) };
    return { ...base, kind: "context-added", context: contextView(k) };
  });

/** Expert lines for TC1: the foreman's add with reason and persona, a human edit, a removal. */
export const expertEvents = (): ProjectEventView[] => {
  const foreman = { agent: { handle: "fm-1", agent: "claude", model: "opus", foreman: true } };
  const expert = (o: Partial<ExpertView>): ExpertView =>
    ({
      id: peId("e", 1),
      rev: peId("e", 1),
      name: "PostgreSQL DBA",
      description: "Ask it about indexes and query plans",
      instructions: "You are a PostgreSQL DBA. Answer with the query plan and the index to add.",
      instructionsHidden: false,
      agent: "claude",
      model: "opus",
      effort: null,
      by: foreman,
      at: T0 + 1000,
      reason: "design needs a DBA",
      added: { by: foreman, at: T0 + 1000, reason: "design needs a DBA" },
      ...o,
    }) satisfies ExpertView;
  const edited = expert({
    instructions: "You are a PostgreSQL DBA. Answer with the query plan, the index and the risk.",
    rev: peId("e", 2),
    by: "human",
    at: T0 + 2000,
    reason: undefined,
  });
  return [
    { id: peId("e", 3), kind: "expert-removed", by: "human", at: T0 + 3000, expert: edited },
    { id: peId("e", 2), kind: "expert-edited", by: "human", at: T0 + 2000, expert: edited },
    { id: peId("e", 1), kind: "expert-added", by: foreman, at: T0 + 1000, expert: expert({}) },
  ];
};

/** Experts of the Settings group: the foreman's with a reason, and the human's without one. */
export const settingsExperts = (): ExpertView[] => {
  const foreman = { agent: { handle: "fm-1", agent: "claude", model: "opus", foreman: true } };
  const dba = {
    id: peId("s", 1),
    rev: peId("s", 1),
    name: "PostgreSQL DBA",
    description: "Ask it about indexes and query plans",
    instructions: "You are a PostgreSQL DBA. Answer with the query plan and the index to add.",
    instructionsHidden: false,
    agent: "claude",
    model: "opus",
    effort: null,
    by: foreman,
    at: T0 + 1000,
    reason: "design needs a DBA",
    added: { by: foreman, at: T0 + 1000, reason: "design needs a DBA" },
  } satisfies ExpertView;
  const notes = {
    id: peId("s", 2),
    rev: peId("s", 2),
    name: "Release Notes",
    description: "Ask it about release notes",
    instructions: "You write release notes in plain words.",
    instructionsHidden: false,
    agent: "claude",
    model: null,
    effort: null,
    by: "human",
    at: T0 + 2000,
    added: { by: "human", at: T0 + 2000 },
  } satisfies ExpertView;
  return [dba, notes];
};

/** Item experts: one assigned, one removed from the project, one suggested, one more to pick. */
export const EXPERTS = "it_e7e0000001";
export const itemExperts = (o: Partial<ItemExperts> = {}): ItemExperts => ({
  assigned: [
    {
      expert: peId("x", 1),
      name: "PostgreSQL DBA",
      description: "Ask it about indexes and query plans",
      agent: "claude",
      model: "opus",
      part: "design",
      by: "human",
      at: T0,
      state: "here",
      // As pernixd sends it: a role only for the coordinator, every asker in `lastBy`.
      asked: {
        count: 2,
        lastBy: { agent: { handle: "fm-1", agent: "claude", model: "opus", foreman: true } },
        lastRole: null,
        lastAt: T0 + 60_000,
      },
      required: false,
      answered: false,
    },
    {
      expert: peId("x", 3),
      name: "Search helper",
      description: "Ask it about search",
      agent: "claude",
      model: null,
      part: "whole",
      by: "human",
      at: T0,
      state: "removed-project",
      asked: { count: 0, lastBy: null, lastRole: null, lastAt: null },
      required: false,
      answered: false,
    },
  ],
  suggested: [
    {
      expert: peId("x", 2),
      name: "Mongo DBA",
      agent: "claude",
      reason: { word: "MongoDB", in: "description" },
    },
  ],
  choices: [
    { expert: peId("x", 2), name: "Mongo DBA", agent: "claude", model: "opus" },
    { expert: peId("x", 4), name: "Cache expert", agent: "claude", model: null },
  ],
  parts: ["whole", "requirements", "design", "test-cases", "tasks"],
  ...o,
});
/** Experts for all projects on this computer. "PostgreSQL DBA" takes the name of settingsExperts()[0]. */
export const settingsGlobalExperts = (): ExpertView[] => {
  const foreman = { agent: { handle: "fm-1", agent: "claude", model: "opus", foreman: true } };
  const dba = {
    id: peId("g", 1),
    rev: peId("g", 1),
    name: "PostgreSQL DBA",
    description: "Ask it about indexes and query plans",
    instructions: "You are a PostgreSQL DBA. Answer with the query plan and the index to add.",
    instructionsHidden: false,
    agent: "claude",
    model: "opus",
    effort: null,
    by: foreman,
    at: T0 + 3000,
    added: { by: foreman, at: T0 + 3000 },
  } satisfies ExpertView;
  const mongo = {
    id: peId("g", 2),
    rev: peId("g", 2),
    name: "Mongo DBA",
    description: "Ask it about document models",
    instructions: "You are a MongoDB DBA. Answer with the document shape to use.",
    instructionsHidden: false,
    agent: "claude",
    model: "opus",
    effort: null,
    by: foreman,
    at: T0 + 4000,
    added: { by: foreman, at: T0 + 4000 },
  } satisfies ExpertView;
  return [dba, mongo];
};

export const copyView = (project: string, git: boolean, o: Partial<CopyView> = {}): CopyView => ({
  project,
  here: true,
  git,
  state: "in-step",
  reason: null,
  by: "human",
  at: T0 + 1000,
  textInRepo: true,
  ...o,
});

export const expertsAll = (): ExpertsAll => {
  const foreman = { agent: { handle: "fm-1", agent: "claude", model: "opus", foreman: true } };
  const expert = (n: number, name: string, o: Partial<ExpertEverywhere>): ExpertEverywhere => ({
    id: peId("s", n),
    rev: peId("s", n),
    name,
    description: `Ask it about ${name.toLowerCase()}`,
    instructions: `You are ${name}.`,
    instructionsHidden: false,
    agent: "claude",
    model: "opus",
    effort: null,
    by: foreman,
    at: T0 + 1000 * n,
    added: { by: foreman, at: T0 + 1000 * n },
    global: false,
    copies: [],
    left: [],
    ...o,
  });
  return {
    experts: [
      expert(1, "PostgreSQL DBA", {
        description: "Ask it about indexes and query plans",
        instructions: "You are a PostgreSQL DBA. Answer with the query plan and the index to add.",
        reason: "design needs a DBA",
        added: { by: foreman, at: T0 + 1000, reason: "design needs a DBA" },
        copies: [copyView("alpha", true), copyView("beta", false)],
      }),
      expert(2, "Release Notes", {
        description: "Ask it about release notes",
        instructions: "You write release notes in plain words.",
        model: null,
        by: "human",
        copies: [copyView("alpha", false)],
      }),
      expert(3, "Mongo DBA", {
        description: "Ask it about document models",
        instructions: "You are a MongoDB DBA. Answer with the document shape to use.",
        agent: "codex",
        model: "gpt-5",
        by: "human",
        copies: [copyView("beta", true, { state: "later", textInRepo: false })],
        left: [{ project: "delta", place: "off", computer: "build-mac", textInRepo: true }],
      }),
      expert(4, "Cache expert", {
        description: "Ask it about cache keys",
        instructions: "You are a cache expert.",
        copies: [
          copyView("alpha", false, {
            state: "name-taken",
            textInRepo: false,
            reason: {
              code: "name-taken",
              repo: null,
              text: `Another expert here is named "Cache expert" (${peId("s", 9)}).`,
            },
          }),
        ],
      }),
      expert(5, "Ops Runbook", {
        description: "Ask it about the runbook",
        instructions: "You know the runbook.",
        global: true,
      }),
    ],
    projects: [
      { project: "alpha", reason: null },
      { project: "beta", reason: null },
      {
        project: "delta",
        reason: {
          code: "repo-closed",
          repo: "repo-d1",
          text: "Its repo isn't open on this computer.",
        },
      },
    ],
    unreadable: [
      {
        project: "gamma",
        reason: {
          code: "data-unreadable",
          repo: "repo-g1",
          text: "Its project data can't be read.",
        },
      },
      {
        project: "gamma",
        reason: {
          code: "repo-read-only",
          repo: "repo-g2",
          text: "Its data is from a newer Pernix.",
        },
      },
    ],
    defaultGit: false,
    facts: {
      itemRecords: ["name", "agent", "computer", "questions", "answers"],
      gitOffRecords: ["name"],
      computer: "build-mac",
    },
  };
};

export const NEW_EXPERT = peId("n", 1);

export const newExpert = (id: string): ExpertEverywhere => ({
  id,
  rev: id,
  name: "",
  description: "",
  instructions: "",
  instructionsHidden: false,
  agent: "claude",
  model: null,
  effort: null,
  by: "human",
  at: T0 + 9000,
  added: { by: "human", at: T0 + 9000 },
  global: false,
  copies: [],
  left: [],
});

export const expertRemoved = (e: ExpertEverywhere): ExpertSaved => ({
  expert: e.id,
  complete: true,
  editSaved: null,
  projects: e.copies.map((c) => ({
    project: c.project,
    did: "removed",
    code: "done",
    reason: null,
    git: null,
    textInRepo: c.textInRepo,
    held: 1,
    repos: 1,
    computer: null,
  })),
});

export const expertSaved = (body: ExpertSave): ExpertSaved => {
  if (body.kind === "remove")
    return { expert: body.expert, complete: true, editSaved: null, projects: [] };
  const did = (op: ProjectChange): Did =>
    op.op === "add" ? "added" : op.op === "remove" ? "removed" : op.git ? "git-on" : "git-off";
  return {
    expert: body.expert ?? NEW_EXPERT,
    complete: true,
    editSaved: body.expert ? true : null,
    projects: body.projects.map(
      (op): ProjectSaved => ({
        project: op.project,
        did: did(op),
        code: "done",
        reason: null,
        git: op.op === "remove" ? null : op.git,
        textInRepo: op.op !== "remove",
        held: 0,
        repos: 1,
        computer: "build-mac",
      }),
    ),
  };
};

const SAVE_STATUS: Record<ExpertSaveCode, number> = {
  "name-taken": 409,
  "not-writable": 503,
  "no-project": 409,
  "nothing-saved": 503,
  "no-new-global": 409,
  "not-in-project": 409,
};

export const expertSaveRefused = (
  code: ExpertSaveCode,
  projects: ExpertSaveRefusal["projects"] = [],
): { status: number; body: ApiError } => ({
  status: SAVE_STATUS[code],
  body: {
    kind: "expert-save",
    detail: { "expert-save": { code, projects } },
    message: "Nothing was saved.",
  } satisfies ApiError,
});

/** What a run for a new expert answers, for the fake draft route. */
export const expertDraft = {
  name: "Release Notes",
  description: "Ask it about release notes",
  instructions: "You write release notes in plain words.",
  agent: "claude",
  model: "haiku",
} satisfies ExpertDraft;

/** test-cases.md Preconditions "Screens": clock 2026-12-25 14:10 local, item `it_x` and `it_y`. */
export const CHATS_NOW = new Date(2026, 11, 25, 14, 10).getTime();
export const CHATS = "it_c4a7000001";
export const NO_CHATS = "it_c4a7000002";
export const CHAT_TERMINAL = "term_5d0c0000-0000-4000-8000-000000000004";
const at = (h: number, m: number) => new Date(2026, 11, 25, h, m).getTime();
const architect = {
  agent: { handle: "term_arch", agent: "claude", model: "opus", foreman: false },
};
const coordinator = {
  agent: { handle: "term_coord", agent: "claude", model: "opus", foreman: false },
};
const turn = (o: Partial<ConsultTurnView>): ConsultTurnView => ({
  turn: 1,
  at: at(14, 2),
  asker: architect,
  askerRole: "architect",
  q: "Which index makes the board query fast?",
  endedAt: null,
  answer: null,
  cut: false,
  failed: null,
  ...o,
});
const session = (o: Partial<ConsultSessionView>): ConsultSessionView => ({
  id: "cs_0000000000",
  expertName: "PostgreSQL DBA",
  expertAgent: "claude",
  machine: "this-mac",
  expertModel: "opus",
  turns: [],
  live: null,
  ...o,
});
export const chats = {
  a: session({
    id: "cs_3f9a12bc04",
    turns: [
      turn({
        q: "Which index makes the board query fast? It filters on project and status, sorts by update time and reads two million rows on every board load, so the page takes four seconds on the largest project. The plan shows a sequential scan.",
        files: [{ name: "design.md", bytes: 62_464 }],
        endedAt: at(14, 5),
        answer: "Use a partial index on (project, status) WHERE status <> 'done'.",
      }),
      turn({
        turn: 2,
        at: at(14, 6),
        q: "Does it help the sort too?",
        endedAt: at(14, 7),
        answer: "Yes. Add updated_at as the last column of the index.",
        cut: true,
        changedWhileWorking: ["a.txt"],
      }),
    ],
  }),
  b: session({
    id: "cs_3f9a12bc05",
    turns: [
      turn({
        asker: coordinator,
        askerRole: "coordinator",
        at: at(13, 40),
        q: "Is the migration safe to run live?",
        endedAt: at(13, 40),
        failed: "closed",
      }),
    ],
  }),
  c: session({
    id: "cs_3f9a12bc06",
    turns: [turn({ at: at(14, 8), q: "Should the cache key include the login?" })],
    live: "answering",
    terminal: "term_5d0c0000-0000-4000-8000-000000000003",
  }),
  d: session({
    id: "cs_3f9a12bc07",
    turns: [turn({ at: at(14, 9), q: "Can you run the slow-query report?" })],
    live: "waiting",
    terminal: CHAT_TERMINAL,
  }),
};
/** S-c after the streamed `ended failed: stopped` by the human. */
export const chatStopped = (): ConsultSessionView => ({
  ...chats.c,
  live: null,
  terminal: undefined,
  turns: [{ ...chats.c.turns[0], endedAt: CHATS_NOW, failed: "stopped", stoppedBy: "human" }],
});
/** Codex expert, no model (P3): the chat of `chats.a` with its agent. Not in the default list. */
export const chatCodex = session({
  ...chats.a,
  id: "cs_3f9a12bc08",
  expertAgent: "codex",
  expertModel: undefined,
});
/** OpenCode expert whose last turn ended without an answer, terminal still open (P4). */
export const chatNoAnswer = session({
  id: "cs_3f9a12bc09",
  expertAgent: "opencode",
  expertModel: undefined,
  turns: [
    turn({
      asker: coordinator,
      askerRole: "coordinator",
      at: at(13, 40),
      q: "Is the migration safe to run live?",
      endedAt: at(13, 40),
      failed: "no-answer",
    }),
  ],
  terminal: CHAT_TERMINAL,
});
export const chatsItem = (): ItemView => ({
  ...item(CHATS),
  title: "Board query speed",
  flags: [{ kind: "waiting-human", reason: { "expert-waiting": chats.d.id }, raisedAt: at(14, 9) }],
});
export const chatEnded = (): ConsultSessionView => ({
  ...chats.d,
  live: null,
  terminal: undefined,
  turns: [
    {
      ...chats.d.turns[0],
      endedAt: CHATS_NOW,
      answer: "Run the slow-query report on the replica.",
    },
  ],
});
export const chatsItemEnded = (): ItemView => ({ ...chatsItem(), flags: [] });
export const chatsBoard = (flags: Flag[] = chatsItem().flags): Board => ({
  at: CHATS_NOW,
  entries: [{ ...entry(0, flags), id: CHATS, title: "Board query speed" }],
});

/** W5 system with only the key-shaped sample project and one member repo. */
export const systemSample = {
  ...systemHealthy,
  repos: [repoRow("repo-s1", "local-commits-only", { project: projectRow.name, lastPush: null })],
  projects: [projectRow],
} satisfies SystemStatus;

/** Footprint states (footprint-soak task 6). Local 14:31 and 15:02 so the footer reads the same in any time zone. */
export const FP_SLOWED_AT = new Date(2026, 10, 13, 14, 31).getTime();
export const FP_RESTORED_AT = new Date(2026, 10, 13, 15, 2).getTime();
const fpNormal = {
  cpuPpm15: 400,
  cpuSpanMs: 900_000,
  cpuPpm1: 300,
  rssBytes: 21 * 2 ** 20,
  rssPeakBytes: 22 * 2 ** 20,
  sampleAgeMs: 12_000,
  limits: { cpuPpm: 2000, rssBytes: 40 * 2 ** 20 },
  cpu: {},
  rss: {},
  idleTickAllocs: 0,
  items: 174,
  coldScanMs: 38,
} satisfies Footprint;
export const FOOTPRINTS = {
  normal: fpNormal,
  slowed: {
    ...fpNormal,
    cpuPpm15: 2100,
    cpu: { overSince: FP_SLOWED_AT, peak: 2300 },
    slowed: { rungs: 3, since: FP_SLOWED_AT },
  },
  restored: {
    ...fpNormal,
    cpu: { last: { start: FP_SLOWED_AT, end: FP_RESTORED_AT - 900_000, peak: 2300 } },
    restoredAt: FP_RESTORED_AT,
  },
} satisfies Record<string, Footprint>;
export const systemFootprint = (f: keyof typeof FOOTPRINTS) =>
  ({ ...systemHealthy, footprint: FOOTPRINTS[f] }) satisfies SystemStatus;

// Pause QA screens (pause-agents test-cases.md Preconditions "Screens"): page clock 2026-12-25 14:10 local.
export const PAUSE_NOW = new Date(2026, 11, 25, 14, 10).getTime();
export const PAUSE_PROJECTS: ProjectRow[] = ["alpha", "beta", "gamma"].map((name) => ({
  key: `orca-${name}`,
  name,
}));
export const pauseSystem = {
  ...withProjects(system, PAUSE_PROJECTS),
  repos: PAUSE_PROJECTS.map(({ name }) => ({
    ...system.repos[0],
    repo: `repo-${name}`,
    name,
    project: name,
  })),
} satisfies SystemStatus;
export const PAUSES = {
  alpha: { project: "alpha", name: "alpha", reason: "Orca Restart", by: "human", at: at(14, 0) },
  beta: { project: "beta", name: "beta", by: "foreman", at: at(14, 5) },
  gamma: { project: "gamma", name: "gamma", by: "human", at: at(14, 8) },
} satisfies Record<string, PauseView>;
const pausedFlag = (raisedAt: number) =>
  ({ kind: "paused", reason: "paused", raisedAt }) satisfies Flag;
const pauseEntry = (
  id: string,
  project: string,
  title: string,
  o: Partial<BoardEntry> = {},
): BoardEntry => ({
  ...entry(0),
  id,
  title,
  project,
  repo: `repo-${project}`,
  assignee: { agent: AGENT },
  agent: "claude",
  model: "opus",
  liveness: "working",
  ...o,
});
// A1's own assignment pause (13:30) is older than alpha's project pause, so its flag keeps 13:30 (R6.1).
const A1_PAUSE = at(13, 30);
const pauseEntries = {
  A1: pauseEntry("it_a100000001", "alpha", "Restart notes", {
    type: "spec",
    gates: ["approved", "approved", "approved", "approved"],
    flags: [
      { kind: "attention", reason: "agent-unreachable", raisedAt: at(13, 50) },
      pausedFlag(A1_PAUSE),
    ],
  }),
  A2: pauseEntry("it_a200000001", "alpha", "Pause dialog copy", {
    status: "planned",
    assignee: "none",
    liveness: undefined,
    flags: [{ kind: "waiting-foreman", reason: "start-requested", raisedAt: at(13, 55) }],
  }),
  B1: pauseEntry("it_b100000001", "beta", "Board filters", { flags: [pausedFlag(at(14, 5))] }),
  G1: pauseEntry("it_c100000001", "gamma", "Import cleanup"),
};
export const PAUSE_ITEMS = {
  A1: {
    ...itemOf(pauseEntries.A1),
    assignments: [assignment({ pause: { at: A1_PAUSE, sha: null, note: null } })],
  },
  A2: {
    ...itemOf(pauseEntries.A2),
    startRequest: { by: "human", at: at(13, 55), restart: false },
  },
  B1: { ...itemOf(pauseEntries.B1), assignments: [assignment()] },
  G1: { ...itemOf(pauseEntries.G1), assignments: [assignment()] },
} satisfies Record<string, ItemView>;
export const pauseBoard: Board = {
  entries: Object.values(pauseEntries),
  at: PAUSE_NOW,
  pauses: [PAUSES.alpha, PAUSES.beta],
  restart: [],
};
const A1 = pauseEntries.A1.title;
export const restartStates = {
  S2: [
    { project: "alpha", who: "agent", title: A1, state: "working" },
    { project: "alpha", who: "worker", title: A1, state: "working" },
  ],
  S1: [{ project: "alpha", who: "agent", title: A1, state: "working" }],
  SW: [{ project: "alpha", who: "worker", title: A1, state: "waiting" }],
  SU: [{ who: "other", state: "unseen" }],
  SO: [{ who: "agent", title: pauseEntries.G1.title, state: "working" }],
  SS: [],
  // Every paused project still has a working agent (TC2 steps 3-6, alpha, beta and gamma paused).
  SA: [
    { project: "alpha", who: "agent", title: A1, state: "working" },
    { project: "beta", who: "agent", title: pauseEntries.B1.title, state: "working" },
    { project: "gamma", who: "agent", title: pauseEntries.G1.title, state: "working" },
  ],
} satisfies Record<string, AgentSeen[]>;

/** Items with agents that wait for the person (wait-permission, test-cases Preconditions and TC1). */
export const WAITS = {
  one: "it_3288000001",
  two: "it_3288000002",
  other: "it_3288000003",
} as const;
const WAIT_TERMINAL = {
  architect: "term_3288a001-0000-4000-8000-00000000000a",
  expert: "term_3288e001-0000-4000-8000-00000000000e",
  coordinator: "term_3288c001-0000-4000-8000-00000000000c",
} as const;
const architectWait = {
  role: "architect",
  agent: "claude",
  model: "claude-opus-5-5",
  kind: "permission",
  since: ago(2 * HOUR),
  terminal: WAIT_TERMINAL.architect,
} satisfies AgentWait;
const expertWait = {
  role: "expert",
  name: "PostgreSQL DBA",
  agent: "agy",
  kind: "trust",
  since: ago(30 * 60_000),
  terminal: WAIT_TERMINAL.expert,
} satisfies AgentWait;
const coordinatorWait = {
  role: "coordinator",
  agent: "claude",
  model: "claude-opus-5-5",
  kind: "other",
  since: ago(HOUR),
  terminal: WAIT_TERMINAL.coordinator,
} satisfies AgentWait;
const waitingFlag = (raisedAt: number) =>
  ({ kind: "waiting-human", reason: "agent-blocked", raisedAt }) satisfies Flag;
export const WAIT_SETS = {
  one: { flags: [waitingFlag(architectWait.since)], waits: [architectWait] },
  two: {
    flags: [waitingFlag(architectWait.since)],
    waits: [expertWait, architectWait],
  },
  other: { flags: [waitingFlag(coordinatorWait.since)], waits: [coordinatorWait] },
} satisfies Record<string, Pick<ItemView, "flags" | "waits">>;
/** Needs you with the blocked row's entry carrying the architect wait (BoardEntry.wait). */
export const needsWithWait = (): Board => ({
  ...needsBoard,
  entries: needsBoard.entries.map((e) =>
    e.id === NEEDS.blocked ? { ...e, wait: architectWait } : e,
  ),
});
/** The moves of a Draft that lacks what `failed` names. */
export const refusedPlanned = (failed: string[]) =>
  movesFor("draft", "preconditions").map((m) =>
    m.to === "planned" && typeof m.verdict === "object" && "rejected" in m.verdict
      ? {
          ...m,
          verdict: {
            rejected: {
              error: {
                preconditions: {
                  row: "T3",
                  checked: ["title-valid", "description-set", "agent-set", "model-set"],
                  failed,
                  primary: {
                    "description-set": "description-missing",
                    "agent-set": "agent-missing",
                    "model-set": "model-missing",
                  }[failed[0]],
                },
              },
              needs: m.verdict.rejected.needs,
            },
          },
        }
      : m,
  ) as unknown as ItemView["moves"];
