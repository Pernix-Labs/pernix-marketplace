import { createHash, randomBytes } from "node:crypto";
import { readFile } from "node:fs/promises";
import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import { type AddressInfo, isIP } from "node:net";
import { extname, join, normalize, sep } from "node:path";
import type {
  AgentMatrixView,
  AgentRole,
  AgentSeen,
  AiHelpSet,
  AiHelpState,
  AiHelpView,
  AnswerMessage,
  Error as ApiError,
  AssignedExpert,
  AttachmentView,
  AuthReason,
  AutoApproveDefault,
  AutoMergeDefault,
  Board,
  CharterView,
  CommandKind,
  ConsultSessionView,
  DocKind,
  DocState,
  Effort,
  EventView,
  ExpertEverywhere,
  ExpertSave,
  ExpertSaved,
  ExpertsAll,
  ExpertView,
  Flag,
  FlagReason,
  ItemExperts,
  ItemPart,
  ItemView,
  ListenEntry,
  ListenView,
  LoginRequest,
  MarkRead,
  MediaType,
  Messages,
  MessageView,
  NoteView,
  OwnModelChange,
  PairLink,
  PauseRequest,
  PauseView,
  Pre,
  ProjectCommand,
  ProjectEventView,
  ProjectView,
  ProjectWriteResult,
  ReadMark,
  Rendered,
  ResumeRequest,
  RoleAgent,
  RoleAgentSet,
  RoleAgents,
  RoleAgentView,
  RuleError,
  SearchHits,
  SetAiHelp,
  SetRoleAgent,
  Staged,
  Status,
  SubmitMessage,
  SystemStatus,
} from "../../src/api";
import * as fx from "./fixtures";

/** "destroy" drops the socket without a reply (network failure). */
export type CommandReply = { status: number; body?: unknown } | "destroy";

export type DraftRun = {
  started: Promise<void>;
  closed: Promise<void>;
  /** Writes `line` as the last JSON line, or nothing (connection lost), and ends the body. */
  end(line?: unknown): void;
};

export type Mutation = {
  method: string;
  path: string;
  key: string | null;
  body: unknown;
  /** Only on an added listener. */
  origin?: string;
};

type Refused = { status: number; body: ApiError };

export type CommandLog = { item: string; key: string | null; body: CommandKind | null };

export type MarkLog = { item: string; thread: string; upTo: string | null };

export type Fake = {
  url: string;
  /** `proxy.server` for a context that reaches `addedUrl` through this fake. */
  proxy: string;
  /** `http://<addr>:4417`, an added listener when `addr` is in `startFake`'s `added`. */
  addedUrl(addr: string): string;
  requests: string[];
  issueToken(): string;
  endSessions(): void;
  setBoard(b: Board): void;
  setSystem(s: SystemStatus): void;
  setItem(v: ItemView): void;
  /** `Board.pauses` (empty: no project paused, `restart` dropped too); pushes the daemon's resync. */
  setPauses(pauses: PauseView[]): void;
  setRestart(state: AgentSeen[]): void;
  onCommand(fn: (id: string, body: unknown) => CommandReply): void;
  /** Default `grant-merge` / `revoke-merge` reply for `id`; null restores the 200. */
  refuseMerge(id: string, reply: CommandReply | null): void;
  onCreate(fn: (body: unknown, key: string | null) => CommandReply): void;
  onRender(fn: (body: unknown) => CommandReply): void;
  onUpload(
    fn: (id: string, media: MediaType, bytes: Buffer, key: string | null) => CommandReply,
  ): void;
  /** `GET /api/items/{id}`; default the stored or fixture item. */
  onItem(fn: (id: string) => CommandReply): void;
  /** `GET /api/agents`; default `fx.agentMatrix()` (read from Orca normally). */
  onAgents(fn: () => CommandReply): void;
  /** Form help setting as another client: sets the entry (`null` clears it) and emits resync. */
  setAiHelp(entry: RoleAgent | null): void;
  /** Sign-in and install state per Form help agent; agents not listed are `ok`. */
  aiHelpStates(states: Partial<Record<string, AiHelpState["state"]>>): void;
  /** `GET /api/settings/form-help`: a failure, or undefined to answer normally. */
  onAiHelpRead(fn: () => CommandReply | undefined): void;
  /** `GET /api/settings/form-help/state`: a failure, or undefined to answer normally. */
  onAiHelpStateRead(fn: () => CommandReply | undefined): void;
  /** `PUT /api/settings/form-help`: a refusal, or undefined to save. */
  onAiHelpSave(fn: (body: SetAiHelp) => CommandReply | undefined): void;
  onLimit(fn: (method: string, body: unknown) => CommandReply): void;
  onLogin(fn: (body: LoginRequest) => CommandReply): void;
  onAutoMergeDefault(fn: (method: string, body: unknown) => CommandReply): void;
  onAutoApproveDefault(fn: (method: string, body: unknown) => CommandReply): void;
  onListen(fn: (method: string, path: string, body: unknown) => CommandReply | undefined): void;
  /** `POST /api/terminal/focus`: 204, or the daemon's 503 `unavailable` when `ok` is false. */
  focusTerminal(ok: boolean): void;
  /** `GET /api/items/{item}/consultations` from now on, streamed as a `consultation` event. */
  setConsults(item: string, sessions: ConsultSessionView[]): void;
  /** The next `"METHOD /path"` request is recorded, then answered with two Content-Length headers: a fetch error Chromium does not resend, as it does a reused socket closed before any byte. */
  dropNext(route: string): void;
  replies(route: string): number;
  /** `GET /api/board/search?text=`; default matches id, title or item description. */
  onSearch(fn: (text: string) => CommandReply): void;
  /** `GET /api/items/{id}/seal`; default `fx.sealChanges(id)`. */
  onSeal(fn: (id: string) => CommandReply): void;
  /** `POST /api/items/{id}/seal/restore`; default 200 `Restored`, item back to `seal: match`. */
  onRestore(fn: (id: string) => CommandReply): void;
  onMarkRead(fn: (id: string, th: string, body: unknown) => CommandReply): void;
  markReads(): MarkLog[];
  /** Serves `bytes` at `GET /api/items/{item}/attachments/{view.id}` with daemon headers. */
  addAttachment(item: string, view: AttachmentView, bytes: Uint8Array): void;
  /** Mutating API requests the fake received, in order; body is parsed JSON or null. */
  mutations(): Mutation[];
  /** Matching `/api/*` requests wait until the returned release runs. */
  hold(pathPrefix: string): () => void;
  /** POST .../commands the fake received, in order, with their Idempotency-Key. */
  commands(): CommandLog[];
  /** New current version of `doc` (same gate, new id, hash and HTML); returns it. */
  swapDoc(doc: DocKind, item?: string): AttachmentView;
  setRendered(item: string, at: string, r: Rendered): void;
  emit(e: EventView): void;
  setProject(name: string, view: ProjectView, events?: ProjectEventView[]): void;
  /** `POST /api/project/commands` reply; undefined falls through to the stateful default. */
  onProjectCommand(fn: (name: string, body: unknown) => CommandReply | undefined): void;
  /** Global experts (global-experts D4): read by `GET /api/experts?scope=global`, written by `POST /api/experts/commands`. */
  setGlobalExperts(list: ExpertView[]): void;
  /** `GET /api/experts/availability`: the agents' states; default every agent `ok`. */
  onExpertAvailability(fn: () => CommandReply): void;
  /** `GET` and `POST /api/items/{id}/experts`: the stored view (default none), and a reply that overrides it, undefined to fall through. */
  setItemExperts(item: string, v: ItemExperts): void;
  onItemExperts(fn: (id: string, method: string, body: unknown) => CommandReply | undefined): void;
  /** `POST /api/experts/draft` before its run starts: a refusal, or undefined to run. */
  onExpertDraft(fn: () => CommandReply | undefined): void;
  /** `GET /api/experts/all`: the view served. Default: the experts of `setProject` and `setGlobalExperts`. */
  setExpertsAll(v: ExpertsAll): void;
  /** `POST /api/experts/save` before its default: a refusal or a partial result, undefined to answer `fx.expertSaved` or to remove the expert. */
  onExpertSave(fn: (body: ExpertSave) => CommandReply | undefined): void;
  /** The reply line a draft run without a hold ends with: an error, or null for the draft (default). */
  setDraftLine(line: { error: string; agent: string } | null): void;
  /** The next draft run sends one blank line and waits for `end`; default `{draft: fx.expertDraft}`. */
  holdDraft(): DraftRun;
  emitProject(name: string): void;
  setMessages(m: Partial<Messages>): void;
  onMessage(
    fn: (path: string, body: unknown, key: string | null) => CommandReply | undefined,
  ): void;
  /** Sync-arrived charter: higher `(version, rev)` becomes current (A), else a conflict (B); emits. */
  addConflict(name: string, charter: CharterView): void;
  resync(): void;
  newBoot(): void;
  dropStreams(): void;
  keepalive(): Promise<void>;
  streams(): number;
  down(on: boolean): void;
  close(): Promise<void>;
};

const SECURITY = {
  "Content-Security-Policy": "default-src 'self'; img-src 'self' blob:",
  "X-Content-Type-Options": "nosniff",
  "Referrer-Policy": "no-referrer",
  "X-Frame-Options": "DENY",
};

const TYPES: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".ico": "image/x-icon",
  ".woff2": "font/woff2",
};

// Daemon `upload::media`: Content-Type essence -> MediaType; null = 400 content-type.
const mediaOf = (ct: string | undefined): MediaType | null => {
  const e = (ct ?? "").split(";")[0].trim().toLowerCase();
  if (!e) return null;
  const known: Record<string, MediaType> = {
    "image/png": "png",
    "image/jpeg": "jpeg",
    "image/gif": "gif",
    "image/webp": "webp",
    "text/markdown": "markdown",
    "text/x-markdown": "markdown",
  };
  return known[e] ?? { other: e };
};

// Daemon `attachment` route (routes.rs:765-789): Content-Type and disposition per media.
const fileHeaders = (m: MediaType) =>
  typeof m === "object"
    ? { "Content-Type": m.other, "Content-Disposition": "attachment" }
    : {
        "Content-Type": m === "markdown" ? "text/plain; charset=utf-8" : `image/${m}`,
        "Content-Disposition": "inline",
      };

// Store `line_count`: newlines, plus one for a trailing partial line.
const lineCount = (b: Buffer) =>
  b.filter((c) => c === 10).length + (b.length > 0 && b[b.length - 1] !== 10 ? 1 : 0);

const RING = 2048;
const hex = () => randomBytes(8).toString("hex");
const id10 = (prefix: string) => `${prefix}_${randomBytes(5).toString("hex")}`;
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
const esc = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
// Mirrors parse_project_key (crates/pernix-model/src/text.rs): 1-64 bytes of repo_char.
const PROJECT_KEY = /^[A-Za-z0-9._:/-]{1,64}$/;
const badRequest = (field: string): Refused => ({
  status: 400,
  body: { kind: "bad-request", detail: { "bad-request": { field } }, message: "bad request" },
});
const nameTaken = (): Refused => ({
  status: 400,
  body: {
    kind: "bad-request",
    detail: {
      "bad-request": { field: "name", reason: "Another expert already has this name." },
    },
    message: "bad request",
  },
});
const takenName = (v: { experts?: ExpertView[] }, name: string, self?: string): boolean =>
  (v.experts ?? []).some((x) => x.id !== self && x.name.toLowerCase() === name.toLowerCase());
// Engine project.rs `summary` (D5 step 6).
const savedIn = (held: number, repos: number) =>
  held === repos
    ? repos === 1
      ? "Saved."
      : repos === 2
        ? "Saved in both repos of the project."
        : `Saved in all ${repos} repos of the project.`
    : `Saved in ${held} of ${repos} repos; the rest get it at the next sync.`;
const staleCharter = (c: CharterView | undefined): Refused => ({
  status: 409,
  body: {
    kind: "store",
    detail: { store: { code: "stale-charter", item: null, path: null } },
    message: `the charter changed since you opened it; ${c ? `current version ${c.version} (${c.rev})` : "no charter is saved"}`,
  },
});

export async function startFake(opts: {
  dist: string;
  keepaliveMs?: number;
  added?: string[];
}): Promise<Fake> {
  const dist = normalize(opts.dist);
  const tokens = new Set<string>();
  const issue = () => {
    const t = hex();
    tokens.add(t);
    return t;
  };
  const sessions = new Set<string>();
  const remote = new Set<string>();
  const open = new Set<ServerResponse>();
  const requests: string[] = [];
  let board: Board = fx.board;
  let system: SystemStatus = fx.system;
  let boot = hex();
  let next = 1;
  let ring: { pos: number; frame: string }[] = [];
  // shortcut: command events never reach the stream, so their log positions keep their own counter; share `next` once they do.
  let logPos = 0;
  const stamp = (x: CommandReply): CommandReply => {
    const body = x !== "destroy" && x.status === 200 ? (x.body as { events?: EventView[] }) : null;
    if (x === "destroy" || !Array.isArray(body?.events)) return x;
    return {
      ...x,
      body: { ...body, events: body.events.map((e) => ({ ...e, pos: ++logPos, boot })) },
    };
  };
  let isDown = false;
  const items = new Map<string, ItemView>(
    [
      fx.spec,
      fx.oneOff,
      fx.payloadSpec,
      fx.unread,
      fx.lines,
      fx.dagCapped,
      fx.dagSpec,
      fx.dagTwo,
      fx.prGranted,
      fx.prUnset,
      fx.prMerged,
      fx.chatsItem(),
      ...Object.values(fx.ASSIGN),
      ...Object.values(fx.PAUSE_ITEMS),
    ].map((v) => [v.id, v]),
  );
  const consults = new Map<string, ConsultSessionView[]>([[fx.CHATS, Object.values(fx.chats)]]);
  let amDefault: AutoMergeDefault = fx.autoMergeDefault;
  let aaDefault: AutoApproveDefault = fx.autoApproveDefault;
  const roleSets: RoleAgentSet[] = [];
  const aiSets: AiHelpSet[] = [];
  const aiStates: Partial<Record<string, AiHelpState["state"]>> = {};
  let onAiRead = (): CommandReply | undefined => undefined;
  let onAiStateRead = (): CommandReply | undefined => undefined;
  let onAiSave = (_b: SetAiHelp): CommandReply | undefined => undefined;
  const aiEntry = (): RoleAgent | null => aiSets.at(-1)?.entry ?? null;
  const aiView = (): AiHelpView => ({
    entry: aiEntry(),
    builtIn: fx.AI_HELP_BUILT_IN,
    agents: ["claude", "codex"],
    history: aiSets,
  });
  const lastSet = (r: AgentRole) => roleSets.filter((s) => s.role === r).at(-1);
  const roleAgents = (): RoleAgents => ({
    roleAgents: fx.ROLES.flatMap((r) => lastSet(r) ?? []),
    history: roleSets,
    builtIn: fx.ROLE_BUILT_IN,
  });
  const rolesOf = (v: ItemView): RoleAgentView[] =>
    fx.ROLES.map((role): RoleAgentView => {
      const item =
        role === "coordinator"
          ? v.agent && { agent: v.agent, model: v.model, effort: v.effort }
          : v.roleAgents?.find((r) => r.role === role && r.level === "item")?.entry;
      if (item) return { role, entry: item, level: "item" };
      const p = projects.get(v.project)?.view.roleAgents?.find((r) => r.role === role)?.entry;
      if (p) return { role, entry: p, level: "project" };
      const g = lastSet(role)?.entry;
      return g
        ? { role, entry: g, level: "global" }
        : { role, entry: fx.ROLE_BUILT_IN, level: "built-in" };
    });
  const resolved = (v: ItemView): ItemView => {
    const own = v.autoMergeSetting ? v.autoMergeSetting.own : v.autoMerge;
    const merge = {
      ...v,
      roleAgents: rolesOf(v),
      autoMerge: own ?? amDefault.on,
      autoMergeSetting: { own, default: amDefault.on },
    };
    if (v.type === "spike") return merge;
    // A Task fixture without a setting is unset, as the daemon stores a new Task (P119 R3.6).
    const docs = v.autoApproveSetting
      ? v.autoApproveSetting.own
      : v.type === "spec"
        ? v.autoApprove
        : null;
    const all: DocKind[] = v.type === "spec" ? [...fx.DOCS] : ["test-cases"];
    return {
      ...merge,
      autoApprove: docs ?? (aaDefault.on ? all : []),
      autoApproveSetting: { own: docs, default: aaDefault.on },
    };
  };
  const view = (id: string) => resolved(items.get(id) ?? fx.item(id));
  const applied = (id: string) => ({ ...fx.applied(id), itemView: view(id) });
  const rendered = new Map<string, Rendered>(Object.entries(fx.renderedOf)); // `${item}/${at}`
  const noteAt = new Map<string, string>(Object.entries(fx.noteTarget)); // note id -> attachment id
  const done = new Map<string, unknown>(); // Idempotency-Key -> 200 body
  const move = (id: string, to: Status): CommandReply => {
    const v = items.get(id) ?? fx.item(id);
    const moved = { ...v, status: to };
    items.set(id, moved);
    board = {
      ...board,
      entries: board.entries.map((e) => (e.id === id ? { ...e, status: to } : e)),
    };
    const ev = {
      ...fx.event(id, "status"),
      id: { item: id, key: hex(), group: 0 },
      detail: { op: { status: { from: v.status, to, reason: null, quote: null } } },
    } satisfies EventView;
    setTimeout(() => emit(ev), 0);
    return { status: 200, body: { ...fx.applied(id), events: [ev], itemView: moved } };
  };
  // Engine check_override/commit_override: lift the hold; only in the held stage also move back (T8/T10).
  const override = (id: string): CommandReply => {
    const v = items.get(id) ?? fx.item(id);
    const { status, review, qa } = v;
    const stage =
      status === "qa" && qa.heldSince !== null
        ? "qa"
        : review.heldSince !== null
          ? "code-review"
          : qa.heldSince !== null
            ? "qa"
            : null;
    if (!stage) return { status: 409, body: fx.ruleError("nothing-held") };
    const lifted = {
      heldSince: null,
      overrides: v[stage === "qa" ? "qa" : "review"].overrides + 1,
    };
    const flags = unflag(v, { "round-cap": stage });
    items.set(
      id,
      stage === "qa"
        ? { ...v, flags, qa: { ...qa, ...lifted } }
        : { ...v, flags, review: { ...review, ...lifted } },
    );
    return stage === status ? move(id, "in-progress") : { status: 200, body: applied(id) };
  };
  const unflag = (v: ItemView, r: FlagReason) => v.flags.filter((f) => !same(f.reason, r));
  const save = (v: ItemView): CommandReply => {
    items.set(v.id, v);
    return { status: 200, body: fx.applied(resolved(v)) };
  };
  // Engine status per rule (errors.rs rule_status): text/line-range 422, unknown id 404, rest 409.
  const rule = (r: RuleError, status = 409): Refused => ({ status, body: fx.ruleError(r) });
  const missing = (id: string): Refused => ({ status: 404, body: notFound(id) });
  const tooShort = (field: "reason" | "body") =>
    rule({ text: { "too-short": { field, min: 1 } } }, 422);
  const withDoc = (v: ItemView, i: number, d: Partial<DocState>) =>
    v.docs?.map((x, j) => (j === i ? { ...x, ...d } : x)) as ItemView["docs"];
  const markdown = (v: ItemView, at: string): Refused | AttachmentView => {
    const a = v.attachments.find((x) => x.id === at);
    if (!a) return missing(at);
    return a.media === "markdown" ? a : rule("not-markdown");
  };
  const draft = (v: ItemView, id: string): Refused | NoteView => {
    const n = v.notes.find((x) => x.id === id);
    if (!n) return missing(id);
    return n.state === "sent" ? rule("note-sent") : n;
  };
  const isReply = (x: object): x is Refused => "status" in x;
  // custom-models D15, K2-K5: the own-model rows of `own_model.rs`, and the names saved in Settings.
  const OWN: Record<
    string,
    {
      placeholder: string;
      hint: string;
      pattern: string;
      efforts: string[];
      max: number;
      ok: RegExp;
    }
  > = {
    opencode: {
      placeholder: "provider/model",
      hint: "provider/model",
      pattern: "<provider>/<model>",
      efforts: [],
      max: 128,
      ok: /^[a-z0-9][a-z0-9-]*\/[A-Za-z0-9._:@/-]+$/,
    },
    codex: {
      placeholder: "model",
      hint: "A-Z, a-z, 0-9, . _ : / and -",
      pattern: "[A-Za-z0-9][A-Za-z0-9._:/-]*",
      efforts: ["low", "medium", "high", "xhigh", "max"],
      max: 128,
      ok: /^[A-Za-z0-9][A-Za-z0-9._:/-]*$/,
    },
    antigravity: {
      placeholder: "model",
      hint: "a-z, 0-9, . and -",
      pattern: "[a-z0-9][a-z0-9.-]*",
      efforts: ["low", "medium", "high", "xhigh"],
      max: 64,
      ok: /^[a-z0-9][a-z0-9.-]*$/,
    },
  };
  const ownSaved = new Map<string, string[]>();
  const ownView = () => ({
    agents: Object.keys(OWN).map((agent) => ({ agent, names: ownSaved.get(agent) ?? [] })),
  });
  const withOwn = (m: AgentMatrixView): AgentMatrixView => ({
    ...m,
    agents: m.agents.map((a) => {
      const row = OWN[a.name];
      if (!row) return a;
      const names = ownSaved.get(a.name) ?? [];
      const efforts = row.efforts as Effort[];
      const saved = names.map((id) => ({
        id,
        label: id,
        isDefault: false,
        efforts,
        recommended: false,
        saved: true,
      }));
      const listed = a.models.filter((x) => !names.includes(x.id));
      const own = { placeholder: row.placeholder, hint: row.hint, pattern: row.pattern, efforts };
      return { ...a, own, models: [...saved, ...listed] };
    }),
  });
  const ownModels = (method: string, body: unknown): CommandReply => {
    if (method === "GET") return { status: 200, body: ownView() };
    const { agent, name } = body as OwnModelChange;
    const row = OWN[agent];
    if (method === "POST") {
      if (!row?.ok.test(name) || name.length > row.max)
        return rule({ "own-model": { pattern: { agent } } });
      const names = ownSaved.get(agent) ?? [];
      if (!names.includes(name)) ownSaved.set(agent, [...names, name]);
    } else
      ownSaved.set(
        agent,
        (ownSaved.get(agent) ?? []).filter((n) => n !== name),
      );
    return { status: 200, body: ownView() };
  };
  const matrix = (): AgentMatrixView => {
    const r = onAgents();
    return typeof r === "object" && r.status === 200
      ? withOwn(r.body as AgentMatrixView)
      : fx.agentMatrix("unavailable");
  };
  // Matrix::check (matrix.rs:121-138): primary failure or null.
  const check = (
    m: AgentMatrixView,
    agent: string | null,
    model: string | null,
    e: Effort | null,
    atStart: boolean,
  ): "agent-missing" | "model-missing" | null => {
    if (!agent) return null;
    const a = m.agents.find((x) => x.name === agent);
    if (!a) return m.source === "unavailable" ? null : "agent-missing";
    if (!model || a.models.length === 0) return null;
    const fresh = m.source === "orca";
    const listed = a.models.find((x) => x.id === model);
    if (!listed) return atStart && !fresh ? null : "model-missing";
    return e && fresh && !listed.efforts.includes(e) ? "model-missing" : null;
  };
  const pre = (
    v: ItemView,
    checked: Pre[],
    failed: Pre[],
    primary: "agent-missing" | "model-missing",
  ) => rule({ preconditions: { row: v.type === "spec" ? "T4" : "T5", checked, failed, primary } });
  const inMatrix = (v: ItemView, agent: string | null, model: string | null, e: Effort | null) => {
    const f = check(matrix(), agent, model, e, false);
    return (
      f &&
      pre(v, ["agent-set", "model-set"], [f === "agent-missing" ? "agent-set" : "model-set"], f)
    );
  };
  // table.rs check_pre AgentSet/ModelSet for T4/T5 (start.rs check_request's evaluate).
  const startPres = (v: ItemView) => {
    const m = matrix();
    const agentOk = !!v.agent && check(m, v.agent, null, null, true) === null;
    const required = !!m.agents.find((a) => a.name === v.agent)?.models.length;
    const modelOk = (!!v.model || !required) && check(m, v.agent, v.model, v.effort, true) === null;
    if (agentOk && modelOk) return null;
    const checked: Pre[] = ["agent-set", "model-set", "assignee-resolved", "start-edges"];
    if (v.type === "task") checked.push("implement-edges");
    checked.push("capacity");
    const failed: Pre[] = [
      ...(agentOk ? [] : ["agent-set" as const]),
      ...(modelOk ? [] : ["model-set" as const]),
    ];
    return pre(v, checked, failed, agentOk ? "model-missing" : "agent-missing");
  };

  const review = (id: string, b: CommandKind): CommandReply => {
    const v = view(id);
    switch (b.kind) {
      case "approve-doc": {
        const i = fx.DOCS.indexOf(b.doc);
        const d = v.docs?.[i];
        if (!d) return rule({ "spec-only": { action: "approve-doc" } });
        if (d.gate !== "pending-review")
          return rule({ "doc-gate-invalid": { doc: b.doc, gate: d.gate } });
        if (b.hash !== v.attachments.find((a) => a.id === d.current)?.hash)
          return rule({ "doc-hash-mismatch": { doc: b.doc } });
        const approval = {
          by: "human",
          via: "ui",
          quote: null,
          at: Date.now(),
          hash: b.hash,
        } as const;
        return save({
          ...v,
          docs: withDoc(v, i, { gate: "approved", approval }),
          flags: unflag(v, { "doc-approval": b.doc }),
        });
      }
      case "set-auto-approve":
        return save(
          v.type === "spec"
            ? { ...v, autoApproveSetting: { own: b.set, default: aaDefault.on } }
            : { ...v, autoApprove: b.set ?? [] },
        );
      case "set-auto-merge":
        return save({ ...v, autoMergeSetting: { own: b.on, default: amDefault.on } });
      case "declare-qa":
        if (v.type !== "task") return rule({ "task-only": { action: "declare-qa" } });
        return save({ ...v, needsQa: b.needs });
      case "accept-spike":
        if (!v.spike?.report)
          return rule({ "wrong-stage": { action: "accept-spike", status: v.status } });
        return save({
          ...v,
          spike: {
            ...v.spike,
            accepted: { by: "human", at: Date.now(), noFollowUp: b.noFollowUp },
          },
          flags: unflag(v, "spike-review"),
        });
      case "grant-merge":
        return save({
          ...v,
          pr: v.pr && { ...v.pr, permission: Date.now(), mergeRefused: undefined },
          flags: unflag(v, "merge-permission").filter((f) => f.reason !== "merge-refused"),
        });
      // R8.2, R8.7: a request clears a standing refusal; the daemon merges when ready.
      case "request-merge":
        if (v.pr?.merged) return rule({ "already-merged": { action: "request-merge" } });
        return save({
          ...v,
          pr: v.pr && {
            ...v.pr,
            mergeRequest: { by: "human", at: Date.now() },
            mergeRefused: undefined,
          },
          flags: unflag(v, "merge-refused"),
        });
      // D10: the daemon refuses once the PR merged (design gate ruling).
      case "revoke-merge":
        if (v.pr?.merged) return rule({ "already-merged": { action: "revoke-merge" } });
        return save({
          ...v,
          pr: v.pr && { ...v.pr, permission: null, mergeRefused: undefined },
          flags: unflag(v, "merge-refused"),
          history: [
            ...v.history,
            {
              id: { item: id, key: `revoke-${v.history.length}`, group: 0 },
              at: Date.now(),
              actor: "human",
              channel: "ui",
              op: "merge-revoked",
            },
          ],
        });
      case "dag": {
        const { coord, reason } = b.override;
        const c = v.dag?.coords.find((x) => x.coord === coord);
        if (!v.dag || !c) return rule({ dag: { "unknown-coord": { coord } } });
        if (c.removed) return rule({ dag: { "coord-removed": { coord } } });
        if (c.escalatedAt === null) return rule({ dag: { "not-escalated": { coord } } });
        if (!reason.trim()) return tooShort("reason");
        const coords = v.dag.coords.map((x) => (x === c ? { ...x, escalatedAt: null } : x));
        const left = coords.some((x) => x.escalatedAt !== null && !x.removed);
        return save({
          ...v,
          dag: { ...v.dag, coords },
          flags: left ? v.flags : unflag(v, "dag-cap"),
        });
      }
      case "override":
        return b.reason?.trim() ? override(id) : tooShort("reason");
      case "add-note": {
        if (b.target === undefined) {
          const src = v.description.split("\n");
          const { start, end } = b.lines;
          if (start < 1 || end < start || end > src.length) return rule("line-range-invalid", 422);
          if (!b.body.trim()) return tooShort("body");
          const mine = v.notes.filter((n) => !n.target && n.file === "description");
          const quote = b.quote ?? src.slice(start - 1, end).join("\n");
          const n: NoteView = {
            id: id10("nt"),
            number: Math.max(0, ...mine.map((x) => x.number)) + 1,
            file: "description",
            lines: b.lines,
            excerpt: src.slice(start - 1, end).join("\n"),
            quote,
            author: "human",
            at: Date.now(),
            body: b.body,
            bodyHtml: `<p>${esc(b.body)}</p>`,
            state: "draft",
            submission: null,
          };
          return save({ ...v, notes: [...v.notes, n] });
        }
        const a = markdown(v, b.target);
        if (isReply(a)) return a;
        const { start, end } = b.lines;
        if (start < 1 || end < start || end > (a.lines ?? 0))
          return rule("line-range-invalid", 422);
        if (!b.body.trim()) return tooShort("body");
        const mine = v.notes.filter((n) => noteAt.get(n.id) === a.id);
        const n: NoteView = {
          id: id10("nt"),
          number: Math.max(0, ...mine.map((x) => x.number)) + 1,
          file: a.name,
          lines: b.lines,
          excerpt: "",
          author: "human",
          at: Date.now(),
          body: b.body,
          bodyHtml: `<p>${esc(b.body)}</p>`,
          state: "draft",
          submission: null,
        };
        noteAt.set(n.id, a.id);
        return save({ ...v, notes: [...v.notes, n] });
      }
      case "edit-note": {
        const n = draft(v, b.note);
        if (isReply(n)) return n;
        if (!b.body.trim()) return tooShort("body");
        const e = { ...n, body: b.body, bodyHtml: `<p>${esc(b.body)}</p>` };
        return save({ ...v, notes: v.notes.map((x) => (x === n ? e : x)) });
      }
      case "delete-note": {
        const n = draft(v, b.note);
        return isReply(n) ? n : save({ ...v, notes: v.notes.filter((x) => x !== n) });
      }
      case "request-changes": {
        if (b.target === undefined) {
          const drafts = v.notes.filter(
            (n) =>
              n.state === "draft" &&
              !n.target &&
              n.file === "description" &&
              (!b.note || n.id === b.note),
          );
          if (drafts.length === 0) return rule("no-notes");
          const sub = id10("rc");
          return save({
            ...v,
            notes: v.notes.map((n) =>
              drafts.includes(n) ? { ...n, state: "sent", submission: sub } : n,
            ),
            submissions: [
              ...v.submissions,
              { id: sub, by: "human", at: Date.now(), notes: drafts.map((n) => n.id) },
            ],
          });
        }
        const a = markdown(v, b.target);
        if (isReply(a)) return a;
        const drafts = v.notes.filter(
          (n) => n.state === "draft" && noteAt.get(n.id) === a.id && (!b.note || n.id === b.note),
        );
        if (drafts.length === 0) return rule("no-notes");
        const sub = id10("rc");
        const i = v.docs?.findIndex((d) => d.current === a.id) ?? -1;
        return save({
          ...v,
          notes: v.notes.map((n) =>
            drafts.includes(n) ? { ...n, state: "sent", submission: sub } : n,
          ),
          submissions: [
            ...v.submissions,
            { id: sub, by: "human", at: Date.now(), target: a.id, notes: drafts.map((n) => n.id) },
          ],
          docs: i < 0 ? v.docs : withDoc(v, i, { gate: "changes-requested", changesOn: a.id }),
        });
      }
      case "move":
        return b.to ? move(id, b.to) : { status: 200, body: applied(id) };
      // start.rs check_request (restart::check_target's matrix check is not modelled).
      case "request-start": {
        const at = Date.now();
        const held: ItemView = v;
        if (v.status === "specifying" || v.status === "in-progress")
          return held.startRequest
            ? fx.startRefusal("assignment-open")
            : save({ ...v, startRequest: { by: "human", at, restart: true } });
        const to = v.type === "spec" ? "specifying" : "in-progress";
        if (v.status !== "planned")
          return rule({ "invalid-transition": { ty: v.type, from: v.status, to } });
        if (held.startRequest || v.assignments.some((a) => a.end === null))
          return fx.startRefusal("assignment-open");
        return startPres(v) ?? save({ ...v, startRequest: { by: "human", at, restart: false } });
      }
      case "cancel-start-request": {
        const held: ItemView = v;
        if (!held.startRequest) return fx.startRefusal("nothing-held");
        return save({ ...held, startRequest: undefined });
      }
      case "edit-agent-model":
        return (
          inMatrix(v, b.agent, b.model, v.effort) ?? save({ ...v, agent: b.agent, model: b.model })
        );
      case "set-role-agent": {
        if (b.entry && check(matrix(), b.entry.agent, null, null, false))
          return inMatrix(v, b.entry.agent, null, null) as CommandReply;
        if (b.role === "coordinator")
          return save({ ...v, ...(b.entry ?? { agent: null, model: null, effort: null }) });
        const rest = (v.roleAgents ?? []).filter((r) => r.role !== b.role && r.level === "item");
        const { role, entry } = b;
        return save({
          ...v,
          roleAgents: entry ? [...rest, { role, entry, level: "item" }] : rest,
        });
      }
      case "edit-effort":
        return inMatrix(v, v.agent, v.model, b.effort) ?? save({ ...v, effort: b.effort });
      case "edit-type":
        return save({ ...v, type: b.type, size: b.size ?? (b.type === "task" ? "tiny" : v.size) });
      case "edit-priority":
        return save({ ...v, priority: b.priority });
      case "edit-size":
        return save({ ...v, size: b.size });
      case "edit-category":
        return save({ ...v, category: b.category });
      case "set-skips":
        return save({ ...v, skips: b.skips });
      default:
        return { status: 200, body: applied(id) };
    }
  };
  const mergeRefusals = new Map<string, CommandReply>();
  let onCommand = (id: string, body: unknown): CommandReply => {
    if (!body || typeof body !== "object" || !("kind" in body))
      return { status: 200, body: applied(id) };
    const b = body as CommandKind;
    const refusal = mergeRefusals.get(id);
    if (refusal && (b.kind === "grant-merge" || b.kind === "revoke-merge")) return refusal;
    return review(id, b);
  };
  const projects = new Map<string, { view: ProjectView; events: ProjectEventView[] }>([
    [fx.projectRow.name, { view: fx.projectView(), events: fx.projectEvents(3) }],
    // Claude-Forvox-PA's only repo is not git, so it has no readable repo.
    ...fx.NAV_PROJECTS.map(({ name }): [string, { view: ProjectView; events: [] }] => [
      name,
      {
        view: fx.projectView({ project: name, repos: name === "Claude-Forvox-PA" ? 0 : 1 }),
        events: [],
      },
    ]),
    // The project of the Settings fixture (systemHealthy) reads as an Orca project too.
    ...fx.systemHealthy.projects.map(({ name }): [string, { view: ProjectView; events: [] }] => [
      name,
      { view: fx.projectView({ project: name, repos: 1 }), events: [] },
    ]),
  ]);
  const projectDone = new Map<string, { body: unknown; result: ProjectWriteResult }>();
  let onProjectCommand = (_name: string, _body: unknown): CommandReply | undefined => undefined;
  let globalExperts: ExpertView[] = [];
  let onExpertAvailability = (): CommandReply => ({ status: 200, body: { claude: "ok" } });
  const experts = new Map<string, ItemExperts>();
  let onItemExperts = (_id: string, _method: string, _body: unknown): CommandReply | undefined =>
    undefined;
  const expertsOf = (id: string): ItemExperts =>
    experts.get(id) ?? { assigned: [], suggested: [], choices: [], parts: ["whole"] };
  function expertPost(id: string, body: unknown): CommandReply {
    const b = body as {
      op?: string;
      expert?: string;
      from?: string;
      to?: string;
      part?: ItemPart;
      required?: boolean;
    } | null;
    const op = b?.op;
    if (op !== "assign" && op !== "change" && op !== "unassign") return badRequest("op");
    if (["done", "abandoned"].includes(view(id).status))
      return { status: 409, body: fx.ruleError("expert-item-closed") };
    const v = expertsOf(id);
    const was = v.assigned.find((a) => a.expert === (op === "change" ? b?.from : b?.expert));
    if (op !== "assign" && !was)
      return {
        status: 409,
        body: fx.ruleError({ "expert-not-assigned": { name: b?.from ?? b?.expert ?? "" } }),
      };
    if (op === "assign" && was)
      return { status: 409, body: fx.ruleError({ "expert-already-assigned": { name: was.name } }) };
    if (op !== "unassign" && !v.parts.includes(b?.part as ItemPart))
      return { status: 409, body: fx.ruleError("part-not-on-item") };
    const to = op === "change" ? b?.to : b?.expert;
    const pick = v.choices.find((c) => c.expert === to);
    const part = b?.part as ItemPart;
    // Absent on change keeps the mark the row had (required-consult D2).
    const required = b?.required ?? was?.required ?? false;
    let row: AssignedExpert | null = null;
    if (op !== "unassign") {
      if (was && was.expert === to) row = { ...was, part, required };
      else if (pick)
        row = {
          ...pick,
          description: "",
          part,
          by: "human",
          at: Date.now(),
          state: "here",
          asked: { count: 0, lastBy: null, lastRole: null, lastAt: null },
          required,
          answered: false,
        };
      else return { status: 409, body: fx.ruleError("expert-removed") };
    }
    const kept = v.assigned.filter((a) => a !== was);
    const next: ItemExperts = {
      ...v,
      assigned: row ? [...kept, row] : kept,
      suggested: v.suggested.filter((x) => x.expert !== to),
      choices: [
        ...v.choices.filter((c) => c.expert !== to),
        ...(was && was.expert !== to && was.state === "here" ? [was] : []).map((a) => ({
          expert: a.expert,
          name: a.name,
          agent: a.agent,
          model: a.model,
        })),
      ],
    };
    experts.set(id, next);
    emit(fx.event(id, "item-experts"));
    return { status: 200, body: next };
  }
  let onExpertDraft = (): CommandReply | undefined => undefined;
  let onExpertSave = (_body: ExpertSave): CommandReply | undefined => undefined;
  let expertsAll: ExpertsAll | null = null;
  const allExperts = (): ExpertsAll => {
    if (expertsAll) return expertsAll;
    const names = (system.projects ?? []).map((p) => p.name);
    const rows = new Map<string, ExpertEverywhere>(
      globalExperts.map((x) => [x.id, { ...x, global: true, copies: [], left: [] }]),
    );
    for (const project of names)
      for (const x of projects.get(project)?.view.experts ?? []) {
        const e = rows.get(x.id) ?? { ...x, global: false, copies: [], left: [] };
        rows.set(x.id, { ...e, copies: [...e.copies, fx.copyView(project, true)] });
      }
    return {
      ...fx.expertsAll(),
      experts: [...rows.values()],
      projects: names.map((project) => ({ project, reason: null })),
      unreadable: [],
    };
  };
  const storeSave = (b: Extract<ExpertSave, { kind: "save" }>, r: ExpertSaved) => {
    const all = allExperts();
    const old = all.experts.find((x) => x.id === r.expert);
    const { name, description, instructions, agent } = b;
    const text = r.editSaved === false ? {} : { name, description, instructions, ...agent };
    const e = { ...(old ?? fx.newExpert(r.expert)) };
    for (const [k, v] of Object.entries(text)) if (v !== undefined) Object.assign(e, { [k]: v });
    const done = r.projects.filter((x) => x.code === "done");
    e.copies = [
      ...e.copies.filter((c) => !done.some((x) => x.project === c.project)),
      ...done.flatMap((x) => (x.git === null ? [] : [fx.copyView(x.project, x.git)])),
    ].sort((x, y) => x.project.localeCompare(y.project));
    if (done.length > 0) e.global = false;
    const experts = old ? all.experts.map((x) => (x === old ? e : x)) : [...all.experts, e];
    expertsAll = { ...all, experts };
  };
  const expertSave = (b: ExpertSave): CommandReply => {
    if (b.kind !== "remove") return { status: 200, body: fx.expertSaved(b) };
    const all = allExperts();
    const gone = all.experts.find((x) => x.id === b.expert);
    return gone ? { status: 200, body: fx.expertRemoved(gone) } : missing("expert");
  };
  /** Also for an answer of `onExpertSave`: a copy goes when its project is done, the expert with its last copy. */
  const storeRemoval = (id: string, r: ExpertSaved) => {
    const all = allExperts();
    const done = r.projects.filter((x) => x.code === "done").map((x) => x.project);
    const left = (x: ExpertEverywhere) => x.copies.filter((c) => !done.includes(c.project));
    if (all.experts.some((x) => x.id === id && left(x).length > 0)) {
      const experts = all.experts.map((x) => (x.id === id ? { ...x, copies: left(x) } : x));
      expertsAll = { ...all, experts };
      return;
    }
    if (expertsAll) expertsAll = { ...all, experts: all.experts.filter((x) => x.id !== id) };
    for (const s of projects.values())
      s.view = { ...s.view, experts: s.view.experts?.filter((x) => x.id !== id) };
    globalExperts = globalExperts.filter((x) => x.id !== id);
  };
  const draftHolds: ((res: ServerResponse) => void)[] = [];
  let draftLine: { error: string; agent: string } | null = null;
  const project = (
    url: URL,
  ): Refused | { name: string; view: ProjectView; events: ProjectEventView[] } => {
    const name = url.searchParams.get("project") ?? "";
    if (!PROJECT_KEY.test(name)) return badRequest("project");
    const s = projects.get(name);
    return s ? { name, ...s } : missing("project");
  };
  const history = (url: URL, events: ProjectEventView[]): Refused | ProjectEventView[] => {
    const before = url.searchParams.get("before");
    const lim = url.searchParams.get("limit");
    const limit = lim === null ? 50 : /^\d+$/.test(lim) ? Number(lim) : 0;
    if (limit < 1 || limit > 200) return badRequest("limit");
    const at = before === null ? -1 : events.findIndex((e) => e.id === before);
    if (before !== null && at < 0) return badRequest("before");
    return events.slice(at + 1, at + 1 + limit);
  };
  const projectWrite = (name: string, b: ProjectCommand): Refused | ProjectWriteResult => {
    const s = projects.get(name) as { view: ProjectView; events: ProjectEventView[] };
    const v = s.view;
    const id = `pe_${randomBytes(5).toString("hex")}`;
    const at = Date.now();
    const by = "human" as const;
    let next: ProjectView;
    let ev: ProjectEventView;
    switch (b.kind) {
      case "save-charter": {
        if (b.base !== (v.charter?.rev ?? null)) return staleCharter(v.charter);
        const resolves = b.resolves ?? [];
        if (!resolves.every((r) => v.conflicts.some((c) => c.rev === r)))
          return badRequest("resolves");
        const charter: CharterView = {
          rev: id,
          version: (v.charter?.version ?? 0) + 1,
          text: b.text,
          html: `<p>${esc(b.text)}</p>`,
          by,
          at,
        };
        next = { ...v, charter, conflicts: v.conflicts.filter((c) => !resolves.includes(c.rev)) };
        ev = { id, kind: "charter-saved", by, at, charter, previous: v.charter };
        break;
      }
      case "add-ruling": {
        const ruling = {
          id,
          quote: b.quote,
          given: b.given ?? at,
          source: "ui",
          item: b.item,
          by,
          at,
        } as const;
        next = { ...v, rulings: [...v.rulings, ruling] };
        ev = { id, kind: "ruling-added", by, at, ruling };
        break;
      }
      case "retire-ruling": {
        const r = v.rulings.find((x) => x.id === b.id && !x.retiredAt);
        if (!r) return missing("ruling");
        next = { ...v, rulings: v.rulings.filter((x) => x !== r) };
        ev = { id, kind: "ruling-retired", by, at, ruling: { ...r, retiredBy: by, retiredAt: at } };
        break;
      }
      case "add-context": {
        const kind = b.path === undefined ? ("link" as const) : ("path" as const);
        const context = { id, kind, path: b.path, link: b.link, why: b.why, by, at };
        next = { ...v, context: [...v.context, context] };
        ev = { id, kind: "context-added", by, at, context };
        break;
      }
      case "remove-context": {
        const c = v.context.find((x) => x.id === b.id);
        if (!c) return missing("context");
        next = { ...v, context: v.context.filter((x) => x !== c) };
        ev = { id, kind: "context-removed", by, at, context: c };
        break;
      }
      case "add-note": {
        const { title, text, machine, replaces } = b;
        const context = { id, kind: "note" as const, text, machine, replaces, why: title, by, at };
        next = { ...v, context: [...v.context.filter((x) => x.id !== replaces), context] };
        ev = { id, kind: "context-added", by, at, context };
        break;
      }
      case "set-role-agent": {
        const roleAgent = { role: b.role, entry: b.entry, by, at, quote: null };
        const rest = (v.roleAgents ?? []).filter((r) => r.role !== b.role);
        next = { ...v, roleAgents: [...rest, roleAgent] };
        ev = { id, kind: "role-agent-set", by, at, roleAgent };
        break;
      }
      case "add-expert": {
        if (takenName(v, b.name)) return nameTaken();
        const expert: ExpertView = {
          id,
          rev: id,
          name: b.name,
          description: b.description,
          instructions: b.instructions,
          instructionsHidden: false,
          agent: b.agent?.agent ?? "claude",
          model: b.agent?.model ?? null,
          effort: b.agent?.effort ?? null,
          by,
          at,
          reason: b.reason,
          added: { by, at, reason: b.reason },
        };
        next = { ...v, experts: [...(v.experts ?? []), expert] };
        ev = { id, kind: "expert-added", by, at, expert };
        break;
      }
      case "edit-expert": {
        const cur = (v.experts ?? []).find((x) => x.id === b.expert);
        if (!cur) return missing("expert");
        if (b.name !== undefined && takenName(v, b.name, cur.id)) return nameTaken();
        const expert: ExpertView = {
          ...cur,
          rev: id,
          name: b.name ?? cur.name,
          description: b.description ?? cur.description,
          instructions: b.instructions ?? cur.instructions,
          agent: b.agent?.agent ?? cur.agent,
          model: b.agent ? b.agent.model : cur.model,
          effort: b.agent ? b.agent.effort : cur.effort,
          by,
          at,
          reason: b.reason,
        };
        next = { ...v, experts: (v.experts ?? []).map((x) => (x === cur ? expert : x)) };
        ev = { id, kind: "expert-edited", by, at, expert };
        break;
      }
      case "rm-expert": {
        const cur = (v.experts ?? []).find((x) => x.id === b.expert);
        if (!cur) return missing("expert");
        next = { ...v, experts: (v.experts ?? []).filter((x) => x !== cur) };
        ev = { id, kind: "expert-removed", by, at, expert: cur };
        break;
      }
    }
    s.view = next;
    s.events.unshift(ev);
    return { id, held: v.repos, repos: v.repos, summary: savedIn(v.repos, v.repos) };
  };
  const globalWrite = (b: ProjectCommand): Refused | ProjectWriteResult => {
    const id = `pe_${randomBytes(5).toString("hex")}`;
    const at = Date.now();
    const by = "human" as const;
    switch (b.kind) {
      case "add-expert": {
        if (takenName({ experts: globalExperts }, b.name)) return nameTaken();
        const expert: ExpertView = {
          id,
          rev: id,
          name: b.name,
          description: b.description,
          instructions: b.instructions,
          instructionsHidden: false,
          agent: b.agent?.agent ?? "claude",
          model: b.agent?.model ?? null,
          effort: b.agent?.effort ?? null,
          by,
          at,
          reason: b.reason,
          added: { by, at, reason: b.reason },
        };
        globalExperts = [...globalExperts, expert];
        break;
      }
      case "edit-expert": {
        const cur = globalExperts.find((x) => x.id === b.expert);
        if (!cur) return missing("expert");
        if (b.name !== undefined && takenName({ experts: globalExperts }, b.name, cur.id))
          return nameTaken();
        const expert: ExpertView = {
          ...cur,
          rev: id,
          name: b.name ?? cur.name,
          description: b.description ?? cur.description,
          instructions: b.instructions ?? cur.instructions,
          agent: b.agent?.agent ?? cur.agent,
          model: b.agent ? b.agent.model : cur.model,
          effort: b.agent ? b.agent.effort : cur.effort,
          by,
          at,
          reason: b.reason,
        };
        globalExperts = globalExperts.map((x) => (x === cur ? expert : x));
        break;
      }
      case "rm-expert": {
        const cur = globalExperts.find((x) => x.id === b.expert);
        if (!cur) return missing("expert");
        globalExperts = globalExperts.filter((x) => x !== cur);
        break;
      }
      default:
        return badRequest("kind");
    }
    setTimeout(resyncOpen, 0);
    return { id, held: 0, repos: 0, summary: savedIn(0, 0) };
  };
  let onCreate = (_body: unknown, _key: string | null): CommandReply => {
    const id = `it_${randomBytes(5).toString("hex")}`;
    items.set(id, fx.item(id));
    return { status: 200, body: applied(id) };
  };
  let onRender = (_body: unknown): CommandReply => ({ status: 200, body: fx.renderedPreview });
  const files = new Map<string, { media: MediaType; bytes: Buffer }>(); // `${item}/${at}` or hash
  let onUpload = (
    _id: string,
    media: MediaType,
    bytes: Buffer,
    _key: string | null,
  ): CommandReply => {
    const hash = `sha256:${createHash("sha256").update(bytes).digest("hex")}`;
    files.set(hash, { media, bytes });
    const lines = media === "markdown" ? lineCount(bytes) : null;
    return { status: 200, body: { hash, size: bytes.length, lines, media } satisfies Staged };
  };
  let onSearch = (text: string): CommandReply => {
    if (text === "" || [...text].length > fx.SEARCH_MAX)
      return { status: 422, body: fx.searchRefused(text) };
    const t = text.toLowerCase();
    const ids = board.entries
      .filter((e) =>
        [e.id, e.title, view(e.id).description].some((s) => s.toLowerCase().includes(t)),
      )
      .map((e) => e.id);
    return { status: 200, body: { ids, at: Date.now() } satisfies SearchHits };
  };
  const marks = new Map<string, string>(); // `${item}/${thread}` -> post id
  const markLog: MarkLog[] = [];
  // Daemon: posts at or before the viewer's mark read false; thread unread = any. Reading never marks.
  const marked = (v: ItemView): ItemView => ({
    ...v,
    threads: v.threads.map((t) => {
      const i = t.posts.findIndex((p) => p.id === marks.get(`${v.id}/${t.id}`));
      if (i < 0 || t.unread === undefined) return t;
      const posts = t.posts.map((p, j) => (j <= i && p.unread ? { ...p, unread: false } : p));
      return { ...t, posts, unread: posts.some((p) => p.unread === true) };
    }),
  });
  let onAgents = (): CommandReply => ({ status: 200, body: fx.agentMatrix() });
  const defaultLimit = (method: string, body: unknown): CommandReply => {
    const view = system.inProgress ?? { count: 0, limit: 3 };
    if (method === "GET") return { status: 200, body: view };
    const n = (body as { inProgressLimit?: unknown } | null)?.inProgressLimit;
    if (typeof n !== "number" || !Number.isInteger(n) || n < 1 || n > 99)
      return {
        status: 400,
        body: {
          kind: "bad-request",
          detail: { "bad-request": { field: "inProgressLimit" } },
          message: "bad request",
        } satisfies ApiError,
      };
    const next = { ...view, limit: n };
    system = { ...system, inProgress: next };
    return { status: 200, body: next };
  };
  let onLimit = defaultLimit;
  let cards = 7;
  const resyncOpen = () => {
    for (const res of open) res.write("event: resync\ndata: {}\n\n");
  };
  const setPauses = (pauses: PauseView[]) => {
    const { pauses: _p, restart, ...rest } = board;
    // Paused flag as the daemon derives it: open agent assignment in a paused project, the older pause wins.
    const flagged = <T extends { id: string; project: string; flags: Flag[] }>(x: T): T => {
      const v = items.get(x.id);
      if (!v) return x;
      const open = v.assignments.find((a) => a.end === null && typeof a.actor === "object");
      const ats = [open?.pause?.at, open && pauses.find((p) => p.project === x.project)?.at];
      const raisedAt = Math.min(...ats.filter((t): t is number => t != null));
      const flags = x.flags.filter((f) => f.kind !== "paused");
      if (Number.isFinite(raisedAt)) flags.push({ kind: "paused", reason: "paused", raisedAt });
      return { ...x, flags };
    };
    for (const v of items.values()) items.set(v.id, flagged(v));
    rest.entries = rest.entries.map(flagged);
    board = pauses.length ? { ...rest, pauses, restart: restart ?? [] } : rest;
    resyncOpen();
  };
  // Engine pause.rs `change` for the human: reason, projects, known projects, state, all or nothing.
  const changePauses = (paused: boolean, b: PauseRequest & ResumeRequest): CommandReply => {
    const reason = paused ? (b.reason ?? "") : "";
    if (Buffer.byteLength(reason) > 65536) return badRequest("reason");
    const keys = [...new Set(b.projects ?? [])].sort();
    if (!keys.length) return badRequest("projects");
    if (keys.some((k) => !system.projects?.some((p) => p.name === k)))
      return { status: 404, body: notFound("project") };
    const now = board.pauses ?? [];
    const wrong = keys.find((k) => now.some((p) => p.project === k) === paused);
    if (wrong) {
      const rule: RuleError = paused
        ? { "project-already-paused": { project: wrong } }
        : { "project-not-paused": { project: wrong } };
      const message = `project ${wrong} is ${paused ? "already" : "not"} paused`;
      return { status: 409, body: { kind: "rule", detail: { rule }, message } };
    }
    const r = reason.trim();
    const at = Date.now();
    const added = keys.map(
      (k): PauseView => ({ project: k, name: k, ...(r ? { reason: r } : {}), by: "human", at }),
    );
    setPauses(paused ? [...now, ...added] : now.filter((p) => !keys.includes(p.project)));
    return { status: 200, body: { pauses: board.pauses ?? [] } };
  };
  const setCards = (body: unknown): CommandReply => {
    const n = (body as { cardsPerColumn?: unknown } | null)?.cardsPerColumn;
    if (typeof n !== "number" || !Number.isInteger(n) || n < 1 || n > 99)
      return {
        status: 400,
        body: {
          kind: "bad-request",
          detail: { "bad-request": { field: "cardsPerColumn" } },
          message: "bad request",
        } satisfies ApiError,
      };
    cards = n;
    for (const res of open) res.write("event: resync\ndata: {}\n\n");
    return { status: 200, body: { cardsPerColumn: n } };
  };
  let onLogin = (b: LoginRequest): CommandReply => ({ status: 200, body: fx.loginBound(b.repo) });
  let onAutoMergeDefault = (method: string, body: unknown): CommandReply => {
    if (method === "GET") return { status: 200, body: amDefault };
    const on = (body as { on?: unknown } | null)?.on;
    if (typeof on !== "boolean")
      return {
        status: 400,
        body: {
          kind: "bad-request",
          detail: { "bad-request": { field: "on" } },
          message: "bad request",
        } satisfies ApiError,
      };
    amDefault = { on, changedAt: Date.now(), changedBy: "ui" };
    return { status: 200, body: amDefault };
  };
  let focusOk = true;
  const base = fx.listenView();
  let listenAddrs: ListenEntry[] = [];
  const listenView = (): ListenView => ({
    ...base,
    addrs: listenAddrs,
    candidates: base.candidates.filter((c) => !listenAddrs.some((a) => a.addr === c.addr)),
  });
  let onListen = (_m: string, _p: string, _b: unknown): CommandReply | undefined => undefined;
  const hostOf = (addr: string) => `${addr.includes(":") ? `[${addr}]` : addr}:${base.port}`;
  // An added listener: the browser reaches it through `proxy`, so only `Host` names the address.
  const isAdded = (req: IncomingMessage) =>
    (opts.added ?? []).some((a) => req.headers.host === hostOf(a));
  const listenDefault = (method: string, path: string, body: unknown): CommandReply => {
    const b = (body ?? {}) as { addr?: unknown; allowUnencrypted?: unknown };
    const addr = typeof b.addr === "string" ? b.addr : "";
    const have = listenAddrs.find((a) => a.addr === addr);
    if (path.endsWith("/pair")) {
      if (have?.state !== "serving") return fx.listenRefusal("not-serving");
      return {
        status: 200,
        body: {
          url: `${have.url}/open#t=${issue()}`,
          expiresAt: Date.now() + 60_000,
          qr: fx.qrRows,
        } satisfies PairLink,
      };
    }
    if (method === "GET") return { status: 200, body: listenView() };
    if (method === "DELETE") {
      if (!have) return fx.listenRefusal("not-configured");
      listenAddrs = listenAddrs.filter((a) => a !== have);
      return { status: 200, body: listenView() };
    }
    if (!isIP(addr) || addr.includes("%")) return fx.listenRefusal("invalid-address");
    if (have) return fx.listenRefusal("duplicate");
    const allow = b.allowUnencrypted === true;
    const cand = base.candidates.find((c) => c.addr === addr);
    // RL15: Tailscale only when the daemon marks the candidate, never by range alone.
    const tailscale = cand?.tailscale === true;
    if (!tailscale && !allow) return fx.listenRefusal("unencrypted-not-allowed");
    listenAddrs = [
      ...listenAddrs,
      {
        addr,
        url: `http://${hostOf(addr)}`,
        iface: cand?.iface ?? null,
        tailscale,
        allowUnencrypted: allow && !tailscale,
        state: cand ? "serving" : "absent",
      },
    ];
    return { status: 200, body: listenView() };
  };
  let onAutoApproveDefault = (method: string, body: unknown): CommandReply => {
    if (method === "GET") return { status: 200, body: aaDefault };
    const on = (body as { on?: unknown } | null)?.on;
    if (typeof on !== "boolean")
      return {
        status: 400,
        body: {
          kind: "bad-request",
          detail: { "bad-request": { field: "on" } },
          message: "bad request",
        } satisfies ApiError,
      };
    aaDefault = { on, changedAt: Date.now(), changedBy: "ui" };
    return { status: 200, body: aaDefault };
  };
  const drops = new Set<string>();
  const replied = new Map<string, number>();
  // required-consult D4: each waiting doc with its required rows that have no answer (`missingExperts`).
  const missingOf = (id: string) => {
    const v = view(id);
    const rows = experts.get(id)?.assigned ?? [];
    const out = fx.DOCS.flatMap((doc, i) => {
      const list = rows.filter(
        (r) =>
          v.docs?.[i]?.gate === "pending-review" &&
          r.required &&
          !r.answered &&
          (r.part === doc || r.part === "whole"),
      );
      return list.length
        ? [{ doc, experts: list.map((r) => ({ expert: r.expert, name: r.name })) }]
        : [];
    });
    return out.length ? out : undefined;
  };
  let onItem = (id: string): CommandReply => ({
    status: 200,
    body: marked({ ...view(id), missingExperts: missingOf(id) }),
  });
  // Daemon `thread_read`: mark = later of current and `upTo` (default newest post).
  let onMarkRead = (id: string, th: string, body: unknown): CommandReply => {
    // Daemon parses the body before the lookup: empty or non-JSON is `ApiError::Body`.
    if (typeof body !== "object" || body === null) {
      return {
        status: 400,
        body: {
          kind: "bad-request",
          detail: { "bad-request": { field: "body", reason: "invalid JSON" } },
          message: "bad request",
        } satisfies ApiError,
      };
    }
    const t = items.get(id)?.threads.find((x) => x.id === th);
    if (!items.has(id)) return missing(id);
    if (!t) return missing(th);
    const upTo = (body as MarkRead).upTo ?? t.posts.at(-1)?.id;
    const at = t.posts.findIndex((p) => p.id === upTo);
    if (at < 0) {
      return {
        status: 400,
        body: {
          kind: "bad-request",
          detail: { "bad-request": { field: "upTo" } },
          message: "bad request",
        } satisfies ApiError,
      };
    }
    const k = `${id}/${th}`;
    const mark =
      t.posts[
        Math.max(
          at,
          t.posts.findIndex((p) => p.id === marks.get(k)),
        )
      ].id;
    marks.set(k, mark);
    return { status: 200, body: { item: id, thread: th, upTo: mark } satisfies ReadMark };
  };
  let onSeal = (id: string): CommandReply => ({ status: 200, body: fx.sealChanges(id) });
  let onRestore = (id: string): CommandReply => {
    const { tampered, ...v }: ItemView = view(id);
    items.set(id, { ...v, seal: "match", flags: v.flags.filter((f) => f.kind !== "tampered") });
    board = {
      ...board,
      entries: board.entries.map((e) => (e.id === id ? { ...e, seal: "match" } : e)),
    };
    return { status: 200, body: fx.restored(id, tampered ?? []) };
  };
  let messages: Messages = { foreman: "running", messages: [] };
  const messageDone = new Map<string, { body: unknown; id: string }>();
  let onMessage = (_path: string, _body: unknown, _key: string | null): CommandReply | undefined =>
    undefined;
  const ORDER = { question: 0, waiting: 1, done: 2 };
  const putMessage = (m: MessageView) => {
    const list = [m, ...messages.messages.filter((x) => x.id !== m.id)];
    list.sort((a, b) => ORDER[a.state] - ORDER[b.state] || b.at - a.at);
    messages = { ...messages, messages: list };
    setTimeout(emitMessage, 0);
  };
  const messageWrite = (id: string | undefined, body: unknown, key: string): CommandReply => {
    const find = (x: string) => messages.messages.find((m) => m.id === x);
    const prior = messageDone.get(key);
    if (prior)
      return same(prior.body, body)
        ? { status: 200, body: find(prior.id) }
        : rule("idempotency-conflict");
    const { text } = body as SubmitMessage | AnswerMessage;
    if (!text.trim()) return tooShort("body");
    const at = Date.now();
    let next: MessageView;
    if (id === undefined) {
      const { kind, project, images } = body as SubmitMessage;
      if (images.some((i) => !files.has(i.hash))) return badRequest("upload-expired");
      next = {
        id: id10("ms"),
        kind,
        state: "waiting",
        at,
        ...(project && { project }),
        text,
        textHtml: `<p>${esc(text)}</p>`,
        images: images.map(({ name, media, size }, i) => ({ n: i + 1, name, media, size })),
        asks: [],
      };
      images.forEach((x, i) => {
        const f = files.get(x.hash);
        if (f) files.set(`${next.id}/${i + 1}`, f);
      });
    } else {
      const m = find(id);
      if (!m) return missing(id);
      const { ask } = body as AnswerMessage;
      if (m.state === "done") return rule({ message: { code: "done" } });
      if (m.state !== "question" || ask !== m.asks.length)
        return rule({ message: { code: "no-question" } });
      const asks = m.asks.map((a, i) => (i === ask - 1 ? { ...a, answer: { at, text } } : a));
      next = { ...m, state: "waiting", asks };
    }
    putMessage(next);
    messageDone.set(key, { body, id: next.id });
    return { status: 200, body: next };
  };
  const mutations: Mutation[] = [];
  const holds = new Set<{ prefix: string; gate: Promise<void> }>();

  const writeAll = (frame: string) =>
    Promise.all(
      [...open].map((res) => new Promise<void>((ok) => res.write(frame, () => ok()))),
    ).then(() => undefined);
  const dropStreams = () => {
    for (const res of open) res.socket?.destroy();
    open.clear();
  };

  function emit(e: EventView) {
    const pos = next++;
    const frame = `id: ${boot}-${pos}\nevent: ev\ndata: ${JSON.stringify({ ...e, pos, boot })}\n\n`;
    ring.push({ pos, frame });
    if (ring.length > RING) ring.shift();
    void writeAll(frame);
  }

  function emitProject(name: string) {
    void writeAll(`event: project\ndata: ${JSON.stringify({ project: name })}\n\n`);
  }

  function emitMessage() {
    void writeAll("event: message\ndata: {}\n\n");
  }

  const send = (res: ServerResponse, status: number, body?: unknown, headers = {}) => {
    res.writeHead(status, {
      ...SECURITY,
      "Cache-Control": "no-store",
      ...(body === undefined ? {} : { "Content-Type": "application/json" }),
      ...headers,
    });
    res.end(body === undefined ? undefined : JSON.stringify(body));
  };
  const authError = (auth: AuthReason): ApiError => ({
    kind: "auth",
    detail: { auth },
    message: auth === "link-invalid" ? "This link no longer works." : "Session ended.",
  });
  const notFound = (id: string): ApiError => ({
    kind: "not-found",
    detail: { "not-found": { id } },
    message: `Not found: ${id}`,
  });

  // Named per port like pernixd: browsers share cookies across ports.
  const cookieName = (req: IncomingMessage) =>
    `pernix_session_${isAdded(req) ? base.port : req.socket.localPort}`;
  const cookie = (req: IncomingMessage) =>
    (req.headers.cookie ?? "")
      .split(";")
      .map((kv) => kv.trim().split("="))
      .find(([k]) => k === cookieName(req))?.[1];

  const readBody = (req: IncomingMessage) =>
    new Promise<Buffer>((ok, fail) => {
      const parts: Buffer[] = [];
      req.on("data", (c: Buffer) => parts.push(c));
      req.on("end", () => ok(Buffer.concat(parts)));
      req.on("error", fail);
    });

  async function serveStatic(path: string, res: ServerResponse) {
    const file = normalize(join(dist, decodeURIComponent(path)));
    const asset = extname(path) !== "";
    if (asset && file.startsWith(dist + sep)) {
      try {
        const body = await readFile(file);
        res.writeHead(200, {
          ...SECURITY,
          "Content-Type": TYPES[extname(file)] ?? "application/octet-stream",
        });
        return res.end(body);
      } catch {}
    }
    if (asset) {
      res.writeHead(404, SECURITY);
      return res.end();
    }
    res.writeHead(200, { ...SECURITY, "Content-Type": TYPES[".html"] });
    res.end(await readFile(join(dist, "index.html")));
  }

  function events(url: URL, res: ServerResponse) {
    res.writeHead(200, {
      ...SECURITY,
      "Cache-Control": "no-store",
      "Content-Type": "text/event-stream",
    });
    const since = url.searchParams.get("since");
    const m = since ? /^([0-9a-f]+)-(\d+)$/.exec(since) : null;
    const pos = m ? Number(m[2]) : -1;
    // engine-api: same boot and pos >= ring.front().pos - 1 -> replay, else resync first.
    const replay = m !== null && m[1] === boot && pos >= (ring[0]?.pos ?? next) - 1;
    res.write(
      replay
        ? ring
            .filter((f) => f.pos > pos)
            .map((f) => f.frame)
            .join("")
        : "event: resync\ndata: {}\n\n",
    );
    open.add(res);
    res.on("close", () => open.delete(res));
  }

  async function api(req: IncomingMessage, res: ServerResponse, url: URL) {
    const { pathname: p } = url;
    const method = req.method ?? "GET";
    const raw = method === "GET" ? Buffer.alloc(0) : await readBody(req);
    const body = raw.toString("utf8");
    // Like pernixd gate_check: on an added listener a write needs Origin absent or its own page;
    // GET, HEAD and OPTIONS are exempt (#140 review F4, #141 review F3).
    const from = req.headers.origin;
    const safe = method === "GET" || method === "HEAD" || method === "OPTIONS";
    if (isAdded(req) && !safe && from !== undefined && from !== `http://${req.headers.host}`) {
      return send(res, 403, {
        kind: "auth",
        detail: { auth: "bad-origin" },
        message: "not authorized",
      });
    }
    if (method === "GET" && p === "/healthz") return send(res, 200, fx.health(boot));
    if (method === "POST" && p === "/api/session") {
      let token: unknown;
      try {
        token = JSON.parse(body).token;
      } catch {}
      if (typeof token !== "string" || !tokens.delete(token)) {
        return send(res, 401, authError("link-invalid"));
      }
      const id = hex();
      sessions.add(id);
      if (isAdded(req)) remote.add(id);
      return send(res, 204, undefined, {
        "Set-Cookie": `${cookieName(req)}=${id}; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000`,
      });
    }
    const session = cookie(req);
    if (session === undefined || !sessions.has(session)) {
      return send(res, 401, authError("session-ended"));
    }
    const json = () => JSON.parse(body || "{}") as { repo?: string };
    let parsed: unknown = null;
    try {
      parsed = JSON.parse(body);
    } catch {}
    const r = `${method} ${p}`;
    const key = req.headers["idempotency-key"];
    const k = typeof key === "string" ? key : null;
    if (method !== "GET" && r !== "POST /api/render") {
      const origin = isAdded(req) ? { origin: req.headers.origin } : {};
      mutations.push({ method, path: p, key: k, body: parsed, ...origin });
    }
    const reply = (x: CommandReply) =>
      x === "destroy" ? req.socket.destroy() : send(res, x.status, x.body);
    const isMutation =
      r === "POST /api/items" ||
      r === "POST /api/project/commands" ||
      r === "POST /api/messages" ||
      /^POST \/api\/messages\/[^/]+\/answer$/.test(r) ||
      r === "POST /api/experts/commands" ||
      r === "POST /api/experts/save" ||
      /^POST \/api\/items\/[^/]+\/commands$/.test(r);
    if (isMutation && !k) {
      return send(res, 400, {
        kind: "bad-request",
        detail: { "bad-request": { field: "idempotency-key" } },
        message: "bad request",
      } satisfies ApiError);
    }
    if (drops.delete(r))
      return req.socket.end("HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n");
    if (r === "GET /api/events") return events(url, res);
    if (r === "GET /api/board") {
      const n = messages.messages.filter((m) => m.state === "question").length;
      const questions = n ? { messageQuestions: n } : {};
      return send(res, 200, { ...board, cardsPerColumn: cards, ...questions });
    }
    if (r === "GET /api/board/search") return reply(onSearch(url.searchParams.get("text") ?? ""));
    replied.set(r, (replied.get(r) ?? 0) + 1);
    if (r === "GET /api/system") return send(res, 200, system);
    if (r === "POST /api/pauses" || r === "POST /api/pauses/resume")
      return reply(changePauses(r === "POST /api/pauses", parsed as PauseRequest & ResumeRequest));
    if (r === "GET /api/limit" || r === "PUT /api/limit") return reply(onLimit(method, parsed));
    if (r === "GET /api/settings/auto-merge" || r === "PUT /api/settings/auto-merge")
      return reply(onAutoMergeDefault(method, parsed));
    if (r === "GET /api/settings/auto-approve" || r === "PUT /api/settings/auto-approve")
      return reply(onAutoApproveDefault(method, parsed));
    if (r === "GET /api/settings/role-agents") return send(res, 200, roleAgents());
    if (r === "PUT /api/settings/role-agents") {
      const { role, entry } = parsed as SetRoleAgent;
      if (entry && check(matrix(), entry.agent, null, null, false))
        return reply(badRequest("agent"));
      roleSets.push({ role, entry, at: Date.now(), by: "human", quote: null });
      for (const res of open) res.write("event: resync\ndata: {}\n\n");
      return send(res, 200, roleAgents());
    }
    if (r === "GET /api/settings/form-help" || r === "PUT /api/settings/form-help") {
      const o = r === "GET /api/settings/form-help" ? onAiRead() : onAiSave(parsed as SetAiHelp);
      if (o) return reply(o);
      if (r === "PUT /api/settings/form-help") {
        const b = parsed as SetAiHelp;
        aiSets.push({ entry: b.entry, at: Date.now(), by: "human", quote: b.quote ?? null });
        for (const res of open) res.write("event: resync\ndata: {}\n\n");
      }
      return send(res, 200, aiView());
    }
    if (r === "GET /api/settings/form-help/state") {
      const o = onAiStateRead();
      if (o) return reply(o);
      const agent = aiEntry()?.agent ?? fx.AI_HELP_BUILT_IN.agent;
      return send(res, 200, { agent, state: aiStates[agent] ?? "ok" });
    }
    if (r === "GET /api/settings/cards-per-column")
      return send(res, 200, { cardsPerColumn: cards });
    if (r === "PUT /api/settings/cards-per-column") return reply(setCards(parsed));
    if (
      /^(GET|POST|DELETE) \/api\/settings\/listen$|^POST \/api\/settings\/listen\/pair$/.test(r)
    ) {
      const b = method === "DELETE" ? { addr: url.searchParams.get("addr") } : parsed;
      const desk = !isAdded(req) && !remote.has(session);
      const deskless = (): CommandReply =>
        method === "GET"
          ? { status: 200, body: { ...listenView(), desk: false } }
          : fx.listenRefusal("loopback-only");
      return reply(onListen(method, p, b) ?? (desk ? listenDefault(method, p, b) : deskless()));
    }
    if (r === "GET /api/agents") {
      const x = onAgents();
      return reply(
        x === "destroy" || x.status !== 200
          ? x
          : { ...x, body: withOwn(x.body as AgentMatrixView) },
      );
    }
    if (["GET", "POST", "DELETE"].includes(method) && r.endsWith(" /api/settings/models"))
      return reply(ownModels(method, parsed));
    if (r === "POST /api/terminal/focus")
      return focusOk
        ? send(res, 204, undefined)
        : send(res, 503, {
            kind: "unavailable",
            detail: { unavailable: { reason: "orca" } },
            message: "unavailable",
          } satisfies ApiError);
    if (r === "GET /api/project" || r === "GET /api/project/history") {
      const s = project(url);
      if (isReply(s)) return reply(s);
      if (r === "GET /api/project") return send(res, 200, s.view);
      const h = history(url, s.events);
      return isReply(h) ? reply(h) : send(res, 200, h);
    }
    if (r === "POST /api/project/commands") {
      const s = project(url);
      if (isReply(s)) return reply(s);
      const o = onProjectCommand(s.name, parsed);
      if (o) return reply(o);
      const dk = `${s.name}\n${k}`;
      const prior = projectDone.get(dk);
      if (prior)
        return same(prior.body, parsed)
          ? send(res, 200, prior.result)
          : reply(rule("idempotency-conflict"));
      if (!parsed || typeof parsed !== "object" || !("kind" in parsed))
        return reply(badRequest("body"));
      const w = projectWrite(s.name, parsed as ProjectCommand);
      if (isReply(w)) return reply(w);
      projectDone.set(dk, { body: parsed, result: w });
      setTimeout(() => emitProject(s.name), 0); // the daemon emits on every fold change (project-store D13)
      return send(res, 200, w);
    }
    if (r === "GET /api/experts" && url.searchParams.get("scope") === "global")
      return send(
        res,
        200,
        globalExperts.map((x) => ({ scope: "global", ...x })),
      );
    if (r === "POST /api/experts/commands") {
      if (!parsed || typeof parsed !== "object" || !("kind" in parsed))
        return reply(badRequest("body"));
      const w = globalWrite(parsed as ProjectCommand);
      return isReply(w) ? reply(w) : send(res, 200, w);
    }
    if (r === "GET /api/experts/availability") return reply(onExpertAvailability());
    if (r === "GET /api/experts/all") return send(res, 200, allExperts());
    if (r === "POST /api/experts/save") {
      if (!parsed || typeof parsed !== "object" || !("kind" in parsed))
        return reply(badRequest("body"));
      const b = parsed as ExpertSave;
      const x = onExpertSave(b) ?? expertSave(b);
      if (x !== "destroy" && x.status === 200) {
        if (b.kind === "save") storeSave(b, x.body as ExpertSaved);
        else storeRemoval(b.expert, x.body as ExpertSaved);
      }
      return reply(x);
    }
    if (r === "POST /api/experts/draft") {
      const o = onExpertDraft();
      if (o) return reply(o);
      res.writeHead(200, {
        ...SECURITY,
        "Cache-Control": "no-store",
        "Content-Type": "application/x-ndjson",
      });
      const held = draftHolds.shift();
      const edit = !!parsed && typeof parsed === "object" && "expert" in parsed;
      const line = draftLine ?? {
        draft: fx.expertDraft,
        ...(edit ? { changed: ["instructions"] } : {}),
      };
      if (!held) return res.end(`\n${JSON.stringify(line)}\n`);
      res.write("\n");
      return held(res);
    }
    if (r === "POST /api/items") return reply(onCreate(parsed, k));
    if (r === "POST /api/render") return reply(onRender(parsed));
    if (r === "POST /api/repos/push-policy")
      return send(res, 200, fx.pushPolicy(json().repo ?? ""));
    if (r === "POST /api/repos/sync" || r === "POST /api/orca/read-now") return send(res, 202);
    if (r === "POST /api/repos/login") return reply(onLogin(parsed as LoginRequest));
    if (r === "PUT /api/logins") return send(res, 200, fx.ownLogins);
    const seg = p.split("/").slice(1).map(decodeURIComponent); // api, items, id, ...
    if (r === "GET /api/messages") {
      const list = messages.messages.filter((m) => m.state !== "done");
      return send(res, 200, { ...messages, messages: list });
    }
    if (r === "POST /api/messages/uploads") {
      const media = mediaOf(req.headers["content-type"]);
      if (!media || typeof media === "object" || media === "markdown")
        return reply(badRequest("content-type"));
      return reply(onUpload("messages", media, raw, k));
    }
    if (
      method === "POST" &&
      k &&
      seg[1] === "messages" &&
      (seg.length === 2 || seg[3] === "answer")
    )
      return reply(onMessage(p, parsed, k) ?? messageWrite(seg[2], parsed, k));
    if (method === "GET" && seg[1] === "messages" && seg[3] === "images" && seg.length === 5) {
      const f = files.get(`${seg[2]}/${seg[4]}`);
      if (!f) return reply(missing(seg[2]));
      res.writeHead(200, { ...SECURITY, "Cache-Control": "no-store", ...fileHeaders(f.media) });
      return res.end(f.bytes);
    }
    if (seg[0] === "api" && seg[1] === "items" && seg[2]) {
      const [, , id, sub, at, leaf] = seg;
      if (sub === "experts" && !at && (method === "GET" || method === "POST")) {
        const o = onItemExperts(id, method, parsed);
        if (o) return reply(o);
        return method === "GET" ? send(res, 200, expertsOf(id)) : reply(expertPost(id, parsed));
      }
      if (method === "GET" && sub === undefined) return reply(onItem(id));
      if (method === "GET" && sub === "consultations" && !at)
        return send(res, 200, consults.get(id) ?? []);
      if (method === "POST" && sub === "consultations" && leaf === "stop" && seg.length === 6) {
        // pernixd writes `stop`; the end comes later through `setConsults`.
        const list = consults.get(id) ?? [];
        consults.set(
          id,
          list.map((c) => (c.id === at ? { ...c, live: "stopping" as const } : c)),
        );
        emit(fx.event(id, "consultation"));
        return send(res, 204, undefined);
      }
      if (method === "POST" && sub === "commands" && !at) {
        if (k && done.has(k)) return send(res, 200, { ...(done.get(k) as object), replayed: true });
        const x = stamp(onCommand(id, parsed));
        if (k && x !== "destroy" && x.status === 200) done.set(k, x.body);
        return reply(x);
      }
      if (method === "POST" && sub === "threads" && at && leaf === "read" && seg.length === 6) {
        markLog.push({ item: id, thread: at, upTo: (parsed as MarkRead | null)?.upTo ?? null });
        return reply(onMarkRead(id, at, parsed));
      }
      if (method === "GET" && sub === "seal" && !at) return reply(onSeal(id));
      if (method === "POST" && sub === "seal" && at === "restore" && !leaf)
        return reply(onRestore(id));
      if (method === "POST" && sub === "uploads" && !at) {
        const media = mediaOf(req.headers["content-type"]);
        if (!media) {
          return send(res, 400, {
            kind: "bad-request",
            detail: { "bad-request": { field: "content-type" } },
            message: "bad request",
          } satisfies ApiError);
        }
        return reply(onUpload(id, media, raw, k));
      }
      if (method === "GET" && sub === "description" && !leaf) {
        const v = view(id);
        if (at === "notes")
          return send(res, 200, {
            file: "description",
            notes: v.notes.filter((n) => !n.target && n.file === "description"),
          });
        if (at === "rendered") {
          const set = rendered.get(`${id}/description`);
          if (set) return send(res, 200, set);
          const src = v.description.split("\n");
          // shortcut: one paragraph per source line; the daemon's renderer is tested in Rust.
          // Headings and numbered items render as the daemon does: a whole block, an `<li>` line mark.
          const block = (l: string, n: number) => {
            const h = /^#{1,6} (.*)$/.exec(l);
            const li = /^\d+\. (.*)$/.exec(l);
            if (h) return `<h2>${esc(h[1])}</h2>`;
            if (li) return `<ol><li data-sl="${n}-${n}">${esc(li[1])}</li></ol>`;
            return `<p>${esc(l)}</p>`;
          };
          const html = src
            .map((l, i) =>
              l.trim() ? `<div data-l="${i + 1}-${i + 1}">${block(l, i + 1)}</div>\n` : "",
            )
            .join("");
          return send(res, 200, { html, lines: src.length });
        }
      }
      if (method === "GET" && sub === "attachments" && at) {
        if (leaf === "rendered" || leaf === "notes") {
          const v = view(id);
          const a = markdown(v, at);
          if (isReply(a)) return reply(a);
          if (leaf === "notes") {
            const notes = v.notes.filter((n) => noteAt.get(n.id) === at);
            return send(res, 200, { attachment: at, file: a.name, notes });
          }
          return send(
            res,
            200,
            rendered.get(`${id}/${at}`) ?? { ...fx.rendered, lines: a.lines ?? 0 },
          );
        }
        if (leaf === undefined) {
          const hash = items.get(id)?.attachments.find((a) => a.id === at)?.hash;
          const f = files.get(`${id}/${at}`) ??
            (hash ? files.get(hash) : undefined) ?? {
              media: "markdown" as const,
              bytes: Buffer.from("fixture\n"),
            };
          res.writeHead(200, { ...SECURITY, "Cache-Control": "no-store", ...fileHeaders(f.media) });
          return res.end(f.bytes);
        }
      }
    }
    send(res, 404, notFound(p));
  }

  const server = createServer((req, res) => {
    const url = new URL(req.url ?? "/", "http://127.0.0.1");
    const isApi = url.pathname === "/healthz" || url.pathname.startsWith("/api/");
    if (!isApi) {
      serveStatic(url.pathname, res).catch(() => res.destroy());
      return;
    }
    requests.push(`${req.method} ${req.url}`);
    if (isDown) return req.socket.destroy();
    const held = [...holds].filter((h) => url.pathname.startsWith(h.prefix));
    Promise.all(held.map((h) => h.gate))
      .then(() => api(req, res, url))
      .catch(() => send(res, 500));
  });
  await new Promise<void>((ok) => server.listen(0, "127.0.0.1", ok));
  const { port } = server.address() as AddressInfo;

  const keepalive = () => writeAll(":\n\n");
  const timer = opts.keepaliveMs ? setInterval(keepalive, opts.keepaliveMs) : undefined;

  return {
    url: `http://127.0.0.1:${port}`,
    proxy: `http://127.0.0.1:${port}`,
    addedUrl: (addr) => `http://${hostOf(addr)}`,
    requests,
    issueToken: issue,
    endSessions() {
      sessions.clear();
      dropStreams();
    },
    setBoard(b) {
      board = b;
    },
    setSystem(s) {
      system = s;
    },
    setItem(v) {
      items.set(v.id, v);
    },
    setPauses(pauses) {
      setPauses(pauses);
    },
    setRestart(state) {
      board = { ...board, restart: state };
      resyncOpen();
    },
    onCommand(fn) {
      onCommand = fn;
    },
    refuseMerge(id, reply) {
      if (reply) mergeRefusals.set(id, reply);
      else mergeRefusals.delete(id);
    },
    onCreate(fn) {
      onCreate = fn;
    },
    onRender(fn) {
      onRender = fn;
    },
    onUpload(fn) {
      onUpload = fn;
    },
    onAgents(fn) {
      onAgents = fn;
    },
    setAiHelp(entry) {
      aiSets.push({ entry, at: Date.now(), by: "human", quote: null });
      for (const res of open) res.write("event: resync\ndata: {}\n\n");
    },
    aiHelpStates(states) {
      for (const k of Object.keys(aiStates)) delete aiStates[k];
      Object.assign(aiStates, states);
    },
    onAiHelpRead(fn) {
      onAiRead = fn;
    },
    onAiHelpStateRead(fn) {
      onAiStateRead = fn;
    },
    onAiHelpSave(fn) {
      onAiSave = fn;
    },
    focusTerminal(ok) {
      focusOk = ok;
    },
    onAutoApproveDefault(fn) {
      onAutoApproveDefault = fn;
    },
    onListen(fn) {
      onListen = fn;
    },
    onAutoMergeDefault(fn) {
      onAutoMergeDefault = fn;
    },
    onLimit(fn) {
      onLimit = fn;
    },
    onLogin(fn) {
      onLogin = fn;
    },
    dropNext(route) {
      drops.add(route);
    },
    replies: (route) => replied.get(route) ?? 0,
    onItem(fn) {
      onItem = fn;
    },
    setConsults(item, sessions) {
      consults.set(item, sessions);
      emit(fx.event(item, "consultation"));
    },
    onSearch(fn) {
      onSearch = fn;
    },
    onSeal(fn) {
      onSeal = fn;
    },
    onRestore(fn) {
      onRestore = fn;
    },
    onMarkRead(fn) {
      onMarkRead = fn;
    },
    markReads: () => [...markLog],
    addAttachment(item, view, bytes) {
      files.set(`${item}/${view.id}`, { media: view.media, bytes: Buffer.from(bytes) });
    },
    mutations: () => [...mutations],
    commands: () =>
      mutations
        .filter((m) => /^\/api\/items\/[^/]+\/commands$/.test(m.path))
        .map((m) => ({
          item: decodeURIComponent(m.path.split("/")[3]),
          key: m.key,
          body: m.body as CommandKind | null,
        })),
    swapDoc(doc, item = fx.SPEC) {
      const v = view(item);
      const i = fx.DOCS.indexOf(doc);
      const old = v.attachments.find((a) => a.id === v.docs?.[i].current);
      if (!old) throw new Error(`swapDoc: ${item} has no current ${doc}`);
      const a = {
        ...old,
        id: id10("at"),
        hash: `sha256:${randomBytes(32).toString("hex")}`,
        at: Date.now(),
      };
      rendered.set(`${item}/${a.id}`, {
        html: fx.docBody(`${old.name} (new version)`),
        lines: a.lines ?? 0,
      });
      items.set(item, {
        ...v,
        attachments: [...v.attachments, a],
        docs: withDoc(v, i, { current: a.id, submittedAt: a.at }),
      });
      return a;
    },
    setRendered(item, at, r) {
      rendered.set(`${item}/${at}`, r);
    },
    hold(prefix) {
      let release = () => {};
      const h = { prefix, gate: new Promise<void>((ok) => (release = ok)) };
      holds.add(h);
      return () => {
        holds.delete(h);
        release();
      };
    },
    emit,
    setProject(name, view, events = []) {
      projects.set(name, { view, events: [...events] });
    },
    onExpertAvailability(fn) {
      onExpertAvailability = fn;
    },
    setItemExperts(item, v) {
      experts.set(item, v);
    },
    onItemExperts(fn) {
      onItemExperts = fn;
    },
    onProjectCommand(fn) {
      onProjectCommand = fn;
    },
    onExpertDraft(fn) {
      onExpertDraft = fn;
    },
    setExpertsAll(v) {
      expertsAll = v;
    },
    onExpertSave(fn) {
      onExpertSave = fn;
    },
    setDraftLine(line) {
      draftLine = line;
    },
    holdDraft() {
      let started = () => {};
      let closed = () => {};
      let out: ServerResponse | null = null;
      let ended = false;
      draftHolds.push((res) => {
        out = res;
        res.on("close", () => ended || closed());
        started();
      });
      return {
        started: new Promise<void>((ok) => (started = ok)),
        closed: new Promise<void>((ok) => (closed = ok)),
        end(line) {
          if (!out) throw new Error("holdDraft: no request yet");
          ended = true;
          out.end(line === undefined ? undefined : `${JSON.stringify(line)}\n`);
        },
      };
    },
    emitProject,
    setMessages(m) {
      messages = { ...messages, ...m };
      emitMessage();
    },
    onMessage(fn) {
      onMessage = fn;
    },
    addConflict(name, charter) {
      const s = projects.get(name);
      if (!s) throw new Error(`addConflict: no project ${name}`);
      const { charter: cur, conflicts } = s.view;
      const wins =
        !cur ||
        charter.version > cur.version ||
        (charter.version === cur.version && charter.rev > cur.rev);
      s.view = wins
        ? { ...s.view, charter, conflicts: cur ? [...conflicts, cur] : conflicts }
        : { ...s.view, conflicts: [...conflicts, charter] };
      s.events.unshift({
        id: charter.rev,
        kind: "charter-saved",
        by: charter.by,
        at: charter.at,
        charter,
      });
      emitProject(name);
    },
    // Lagged: resync frame, then a clean end (engine-api closes the stream).
    resync() {
      for (const res of open) res.end("event: resync\ndata: {}\n\n");
      open.clear();
    },
    setGlobalExperts(list) {
      globalExperts = list;
    },
    // Restarted daemon: open streams die; old cursors resync on reconnect; later ids carry the new boot.
    newBoot() {
      boot = hex();
      next = 1;
      ring = [];
      dropStreams();
    },
    dropStreams,
    keepalive,
    streams: () => open.size,
    down(on) {
      isDown = on;
      if (on) dropStreams();
    },
    async close() {
      clearInterval(timer);
      dropStreams();
      server.closeAllConnections();
      await new Promise<void>((ok) => server.close(() => ok()));
    },
  };
}
