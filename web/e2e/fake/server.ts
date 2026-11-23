import { createHash, randomBytes } from "node:crypto";
import { readFile } from "node:fs/promises";
import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { extname, join, normalize, sep } from "node:path";
import type {
  Error as ApiError,
  AttachmentView,
  AuthReason,
  Board,
  EventView,
  ItemView,
  MediaType,
  Staged,
  Status,
  SystemStatus,
} from "../../src/api";
import * as fx from "./fixtures";

/** "destroy" drops the socket without a reply (network failure). */
export type CommandReply = { status: number; body?: unknown } | "destroy";

export type Mutation = { method: string; path: string; key: string | null; body: unknown };

export type Fake = {
  url: string;
  requests: string[];
  issueToken(): string;
  endSessions(): void;
  setBoard(b: Board): void;
  setSystem(s: SystemStatus): void;
  setItem(v: ItemView): void;
  onCommand(fn: (id: string, body: unknown) => CommandReply): void;
  onCreate(fn: (body: unknown, key: string | null) => CommandReply): void;
  onRender(fn: (body: unknown) => CommandReply): void;
  onUpload(
    fn: (id: string, media: MediaType, bytes: Buffer, key: string | null) => CommandReply,
  ): void;
  /** Serves `bytes` at `GET /api/items/{item}/attachments/{view.id}` with daemon headers. */
  addAttachment(item: string, view: AttachmentView, bytes: Uint8Array): void;
  /** Mutating API requests the fake received, in order; body is parsed JSON or null. */
  mutations(): Mutation[];
  /** Matching `/api/*` requests wait until the returned release runs. */
  hold(pathPrefix: string): () => void;
  emit(e: EventView): void;
  resync(): void;
  newBoot(): void;
  dropStreams(): void;
  keepalive(): Promise<void>;
  streams(): number;
  down(on: boolean): void;
  close(): Promise<void>;
};

const SECURITY = {
  "Content-Security-Policy": "default-src 'self'",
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

export async function startFake(opts: { dist: string; keepaliveMs?: number }): Promise<Fake> {
  const dist = normalize(opts.dist);
  const tokens = new Set<string>();
  const sessions = new Set<string>();
  const open = new Set<ServerResponse>();
  const requests: string[] = [];
  let board: Board = fx.board;
  let system: SystemStatus = fx.system;
  let boot = hex();
  let next = 1;
  let ring: { pos: number; frame: string }[] = [];
  let isDown = false;
  const items = new Map<string, ItemView>();
  const applied = (id: string) => ({ ...fx.applied(id), itemView: items.get(id) ?? fx.item(id) });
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
    items.set(
      id,
      stage === "qa"
        ? { ...v, qa: { ...qa, ...lifted } }
        : { ...v, review: { ...review, ...lifted } },
    );
    return stage === status ? move(id, "in-progress") : { status: 200, body: applied(id) };
  };
  let onCommand = (id: string, body: unknown): CommandReply => {
    const b = body as { kind?: string; to?: Status } | null;
    if (b?.kind === "override") return override(id);
    return b?.kind === "move" && b.to ? move(id, b.to) : { status: 200, body: applied(id) };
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

  const cookie = (req: IncomingMessage) =>
    /(?:^|;\s*)pernix_session=([^;]+)/.exec(req.headers.cookie ?? "")?.[1];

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
      return send(res, 204, undefined, {
        "Set-Cookie": `pernix_session=${id}; HttpOnly; SameSite=Strict; Path=/`,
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
      mutations.push({ method, path: p, key: k, body: parsed });
    }
    const reply = (x: CommandReply) =>
      x === "destroy" ? req.socket.destroy() : send(res, x.status, x.body);
    const isMutation = r === "POST /api/items" || /^POST \/api\/items\/[^/]+\/commands$/.test(r);
    if (isMutation && !k) {
      return send(res, 400, {
        kind: "bad-request",
        detail: { "bad-request": { field: "idempotency-key" } },
        message: "bad request",
      } satisfies ApiError);
    }
    if (r === "GET /api/events") return events(url, res);
    if (r === "GET /api/board") return send(res, 200, board);
    if (r === "GET /api/system") return send(res, 200, system);
    if (r === "POST /api/items") return reply(onCreate(parsed, k));
    if (r === "POST /api/render") return reply(onRender(parsed));
    if (r === "POST /api/repos/push-policy")
      return send(res, 200, fx.pushPolicy(json().repo ?? ""));
    if (r === "POST /api/repos/sync" || r === "POST /api/orca/read-now") return send(res, 202);
    if (r === "POST /api/repos/login") return send(res, 200, fx.loginBound(json().repo ?? ""));
    if (r === "PUT /api/logins") return send(res, 200, fx.ownLogins);
    const seg = p.split("/").slice(1).map(decodeURIComponent); // api, items, id, ...
    if (seg[0] === "api" && seg[1] === "items" && seg[2]) {
      const [, , id, sub, at, leaf] = seg;
      if (method === "GET" && sub === undefined)
        return send(res, 200, items.get(id) ?? fx.item(id));
      if (method === "POST" && sub === "commands" && !at) {
        return reply(onCommand(id, parsed));
      }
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
      if (method === "GET" && sub === "attachments" && at) {
        if (leaf === "rendered") return send(res, 200, fx.rendered);
        if (leaf === "notes") return send(res, 200, fx.notes(at));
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
    requests,
    issueToken() {
      const t = hex();
      tokens.add(t);
      return t;
    },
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
    onCommand(fn) {
      onCommand = fn;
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
    addAttachment(item, view, bytes) {
      files.set(`${item}/${view.id}`, { media: view.media, bytes: Buffer.from(bytes) });
    },
    mutations: () => [...mutations],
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
    // Lagged: resync frame, then a clean end (engine-api closes the stream).
    resync() {
      for (const res of open) res.end("event: resync\ndata: {}\n\n");
      open.clear();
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
