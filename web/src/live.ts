import { useEffect, useState } from "preact/hooks";
import type {
  Board,
  ConsultSessionView,
  EventKind,
  EventView,
  ItemExperts,
  SystemStatus,
} from "./api";
import { call, configureClient } from "./client/http";
import * as client from "./client/routes";
import { openStream } from "./client/stream";
import { type Store, store, track, useStore } from "./store";

export type Conn = "starting" | "ready" | "reconnecting" | "offline" | "session-ended" | "no-data";
export type LiveState = {
  conn: Conn;
  writable: boolean;
  lastDataAt: number | null;
  board: Board | null;
  needsYou: number;
  login: string | null;
  system: SystemStatus | null;
  /** Number of the board read that produced `board` (DS3); 0 before any. */
  boardSeq: number;
  sessionDialog: boolean;
  retryAt: number | null;
};

// DS8 retry timing.
const RECONNECT_MS = 1_000;
const RECONNECT_WINDOW_MS = 10_000;
const OFFLINE_MS = 5_000;
const SESSION_MS = 5_000;
const NO_DATA_MS = [5_000, 10_000, 30_000];
const DEBOUNCE_MS = 500;
const DEBOUNCE_MAX_MS = 2_000; // AM8: steady events cannot starve the re-read

const state = store<LiveState>({
  conn: "starting",
  writable: false,
  lastDataAt: null,
  board: null,
  needsYou: 0,
  login: null,
  system: null,
  boardSeq: 0,
  sessionDialog: false,
  retryAt: null,
});
const patch = (p: Partial<LiveState>) => {
  const next = { ...state.get(), ...p };
  next.writable = next.conn === "ready";
  state.set(next);
};
const conn = () => state.get().conn;

let started = false;
let stream: { close(): void } | null = null;
let opened = false; // current stream got its 200 (onOpen)
let gen = 0; // bumps on close so a dead stream's handlers are ignored
let lastId: string | null = null;
let retryTimer: ReturnType<typeof setTimeout> | undefined;
let reconnectSince = 0; // 0 once the stream delivers data; a bare onOpen keeps it
let readyAt = 0;
let noDataFails = 0;
let dismissed = false;
let loginAsked = false;
let reading = false;
let readPending = false;
let debounce: ReturnType<typeof setTimeout> | undefined;
let firstEvAt = 0; // first ev not yet served by a board read
let reads = 0; // board reads started (DS3)

type Sub<A> = { fn: (a: A) => void; kinds?: EventKind[]; failed: boolean };
const evSubs = new Set<Sub<EventView>>();
const resyncSubs = new Set<Sub<void>>();

function deliver<A>(subs: Set<Sub<A>>, a: A, kind?: EventKind) {
  for (const s of [...subs]) {
    if (kind && s.kinds && !s.kinds.includes(kind)) continue;
    try {
      s.fn(a);
    } catch (err) {
      if (!s.failed) console.error("pernix: subscriber failed", err);
      s.failed = true;
    }
  }
}

export function subscribe(fn: (e: EventView) => void, kinds?: EventKind[]): () => void {
  const s: Sub<EventView> = { fn, kinds, failed: false };
  evSubs.add(s);
  return () => evSubs.delete(s);
}

export function onResync(fn: () => void): () => void {
  const s: Sub<void> = { fn, failed: false };
  resyncSubs.add(s);
  return () => resyncSubs.delete(s);
}

// Last stream chunk time, keepalives included. Not published per chunk so idle
// keepalives do not re-render; copied into lastDataAt where the UI shows it.
let lastChunkAt: number | null = null;
const lastData = () => Math.max(lastChunkAt ?? 0, state.get().lastDataAt ?? 0) || null;

const stampedFetch: typeof fetch = async (input, init) => {
  const res = await fetch(input, init);
  if (res.status !== 200 || !res.body) return res;
  const body = res.body.pipeThrough(
    new TransformStream<Uint8Array, Uint8Array>({
      transform(chunk, ctl) {
        lastChunkAt = Date.now();
        ctl.enqueue(chunk);
      },
    }),
  );
  return new Response(body, { status: res.status, headers: res.headers });
};

function closeStream() {
  gen++;
  opened = false;
  stream?.close();
  stream = null;
}

function schedule(ms: number) {
  clearTimeout(retryTimer);
  patch({ retryAt: Date.now() + ms });
  retryTimer = setTimeout(attempt, ms);
}

function becomeReady() {
  clearTimeout(retryTimer);
  retryTimer = undefined;
  dismissed = false;
  noDataFails = 0;
  readyAt = Date.now();
  patch({ conn: "ready", sessionDialog: false, retryAt: null });
  askSystem();
}

// Once; a failed read is retried at the next good board read.
function askSystem() {
  if (loginAsked) return;
  loginAsked = true;
  void client.system().then((r) => {
    if (r.ok) patch({ login: r.value.sync.ownLogins[0] ?? null, system: r.value });
    else loginAsked = false;
  });
}

/** Stream or board read failed (not 401). */
function fail() {
  closeStream();
  switch (conn()) {
    case "starting":
    case "no-data":
      patch({ conn: "no-data" });
      schedule(NO_DATA_MS[Math.min(noDataFails++, NO_DATA_MS.length - 1)]);
      return;
    case "ready":
    case "reconnecting":
      // Not reset by a bare onOpen: a stream that opens and closes with no data keeps the window running.
      // A stream that then stayed ready for a whole window did recover, so the next drop starts fresh.
      if (conn() === "ready" && Date.now() - readyAt >= RECONNECT_WINDOW_MS) reconnectSince = 0;
      if (!reconnectSince) reconnectSince = Date.now();
      if (Date.now() - reconnectSince >= RECONNECT_WINDOW_MS) {
        patch({ conn: "offline", lastDataAt: lastData() });
        schedule(OFFLINE_MS);
      } else {
        patch({ conn: "reconnecting" });
        schedule(RECONNECT_MS);
      }
      return;
    case "offline":
      schedule(OFFLINE_MS);
      return;
    case "session-ended":
      schedule(SESSION_MS);
  }
}

function sessionEnded() {
  if (!started) return; // /open exchange 401 (link-invalid) is not a session loss
  closeStream();
  if (conn() !== "session-ended") {
    patch({
      conn: "session-ended",
      lastDataAt: lastData(),
      sessionDialog: state.get().board !== null && !dismissed,
    });
  }
  schedule(SESSION_MS);
}

const needsBoard = () =>
  state.get().board === null || conn() === "starting" || conn() === "no-data";

async function readBoard() {
  if (reading) {
    readPending = true;
    return;
  }
  reading = true;
  const g = gen;
  const seq = ++reads;
  const r = await client.board();
  reading = false;
  if (r.ok) {
    const board = r.value;
    const needsYou =
      board.entries.filter((e) => e.flags.some((f) => f.kind === "waiting-human")).length +
      (board.messageQuestions ?? 0);
    patch({ board, boardSeq: seq, needsYou, lastDataAt: Date.now() });
    if (g === gen && opened) reconnectSince = 0;
    if (g === gen && opened && conn() !== "ready") becomeReady();
    else if (conn() === "ready") askSystem();
  } else if (g === gen && opened && conn() !== "ready") fail(); // a 401 already closed the stream via onAuth
  if (readPending) {
    readPending = false;
    void readBoard();
  }
}

function reread() {
  if (debounce === undefined) firstEvAt = Date.now();
  clearTimeout(debounce);
  debounce = setTimeout(
    () => {
      debounce = undefined;
      void readBoard();
    },
    Math.min(DEBOUNCE_MS, firstEvAt + DEBOUNCE_MAX_MS - Date.now()),
  );
}

function attempt() {
  clearTimeout(retryTimer);
  retryTimer = undefined;
  closeStream();
  const g = gen;
  const mine = () => g === gen;
  stream = openStream(
    needsBoard() ? null : lastId, // no board yet: force a resync so the read happens
    {
      onOpen() {
        if (!mine()) return;
        opened = true;
        if (!needsBoard()) becomeReady();
      },
      onEvent(e, id) {
        if (!mine()) return;
        lastId = id;
        reconnectSince = 0;
        deliver(evSubs, e, e.kind);
        reread();
      },
      onResync() {
        if (!mine()) return;
        lastId = null;
        deliver(resyncSubs, undefined);
        void readBoard();
      },
      onAuth() {
        if (mine()) sessionEnded();
      },
      onDown() {
        if (mine()) fail();
      },
    },
    {
      fetch: stampedFetch,
      now: Date.now,
      // Wrapped: stream.ts calls d.setTimeout(), and Chromium throws "Illegal invocation" on a non-window receiver.
      setTimeout: ((fn: () => void, ms?: number) => setTimeout(fn, ms)) as typeof setTimeout,
      clearTimeout: (t) => clearTimeout(t),
    },
  );
}

export const live: {
  state: Store<LiveState>;
  start(): void;
  retryNow(): void;
  sessionEnded(): void;
  dismissSessionDialog(): void;
  writable(): boolean;
  boardReads(): number;
} = {
  state,
  start() {
    if (started) return;
    started = true;
    // No read is on its way while the stream opens, but the page still waits for the first board.
    track(new Promise<void>((done) => state.sub(() => conn() !== "starting" && done())));
    addEventListener("px-project", reread);
    addEventListener("px-message", reread);
    attempt();
  },
  retryNow() {
    if (started && retryTimer !== undefined) attempt();
  },
  sessionEnded,
  dismissSessionDialog() {
    dismissed = true;
    patch({ sessionDialog: false });
  },
  writable: () => state.get().writable,
  boardReads: () => reads,
};

configureClient({ writable: live.writable, onAuth: () => live.sessionEnded() });

export const useLive = (): LiveState => useStore(state);
export const useBoard = (): Board | null => useStore(state).board;

/** The item's expert chats, reread on each `consultation` event and stream resync; `null`
 * until the first read and while `enabled` is false. */
// In the entry: the item page's notice and the lazy Expert chats panel both read it (review DRY-9).
export function useConsultations(id: string, enabled = true): ConsultSessionView[] | null {
  const [list, setList] = useState<ConsultSessionView[] | null>(null);
  useEffect(() => {
    if (!enabled) return;
    let alive = true;
    const load = () =>
      call<ConsultSessionView[]>("GET", `/api/items/${id}/consultations`).then(
        (r) => alive && r.ok && setList(r.value),
      );
    void load();
    const off = subscribe((e) => e.id.item === id && void load(), ["consultation"]);
    const offResync = onResync(() => void load());
    return () => {
      alive = false;
      off();
      offResync();
    };
  }, [id, enabled]);
  return list;
}

// A failed reread keeps the last view.
export function useItemExperts(id: string) {
  const [s, setS] = useState<{ v: ItemExperts | null; failed: boolean }>({
    v: null,
    failed: false,
  });
  const [reads, setReads] = useState(0);
  useEffect(() => {
    let alive = true;
    // Only the latest read counts.
    let gen = 0;
    const load = () => {
      const at = ++gen;
      return call<ItemExperts>("GET", `/api/items/${id}/experts`).then(
        (r) =>
          alive &&
          at === gen &&
          setS((p) => (r.ok ? { v: r.value, failed: false } : { v: p.v, failed: p.v === null })),
      );
    };
    void load();
    const off = subscribe((e) => e.id.item === id && void load());
    const offResync = onResync(() => void load());
    const onProject = () => void load();
    addEventListener("px-project", onProject);
    return () => {
      alive = false;
      off();
      offResync();
      removeEventListener("px-project", onProject);
    };
  }, [id, reads]);
  return { ...s, reload: () => setReads((n) => n + 1) };
}
