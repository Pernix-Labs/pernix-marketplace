import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Board, EventView, SystemStatus } from "./api";
import type { Result } from "./client/http";
import type { StreamDeps, StreamHandlers } from "./client/stream";

type Opened = { since: string | null; h: StreamHandlers; d: StreamDeps; closed: boolean };
const f = vi.hoisted(() => ({
  opened: [] as Opened[],
  board: [] as Array<(r: Result<Board>) => void>,
  system: vi.fn(),
  config: {} as { writable?: () => boolean; onAuth?: () => void },
}));

vi.mock("./client/stream", () => ({
  openStream: (since: string | null, h: StreamHandlers, d: StreamDeps) => {
    const o: Opened = { since, h, d, closed: false };
    f.opened.push(o);
    return { close: () => (o.closed = true) };
  },
}));
vi.mock("./client/routes", () => ({
  board: () => new Promise((res) => f.board.push(res)),
  system: f.system,
}));
vi.mock("./client/http", () => ({
  configureClient: (c: typeof f.config) => Object.assign(f.config, c),
}));

const entry = (waiting: boolean) => ({
  flags: waiting ? [{ kind: "waiting-human" }, { kind: "blocked" }] : [{ kind: "blocked" }],
});
const boardOf = (...w: boolean[]) => ({ entries: w.map(entry), at: 0 }) as unknown as Board;
const ok = <T>(value: T): Result<T> => ({ ok: true, value, status: 200 });
const net: Result<never> = { ok: false, fail: { type: "network" } };
const ev = (kind = "item-created") => ({ kind }) as unknown as EventView;
const flush = () => vi.advanceTimersByTimeAsync(0);

let L: typeof import("./live");
const s = () => L.live.state.get();
const last = () => f.opened[f.opened.length - 1];
const answerBoard = async (r: Result<Board>) => {
  f.board.shift()?.(r);
  await flush();
};

/** starting -> stream 200 -> resync -> board 200 -> ready */
async function toReady(board = boardOf(true, false)) {
  L.live.start();
  last().h.onOpen();
  last().h.onResync();
  await answerBoard(ok(board));
  expect(s().conn).toBe("ready");
}
async function toReconnecting() {
  await toReady();
  last().h.onDown("end");
  expect(s().conn).toBe("reconnecting");
}

beforeEach(async () => {
  vi.useFakeTimers();
  vi.stubGlobal("addEventListener", () => {});
  f.opened.length = 0;
  f.board.length = 0;
  f.system
    .mockReset()
    .mockResolvedValue(ok({ sync: { ownLogins: ["octo", "b"] } } as unknown as SystemStatus));
  vi.resetModules();
  L = await import("./live");
});
afterEach(() => vi.useRealTimers());

test("start is idempotent and opens without since", () => {
  L.live.start();
  L.live.start();
  expect(f.opened).toHaveLength(1);
  expect(last().since).toBeNull();
  expect(s()).toMatchObject({ conn: "starting", writable: false });
});

test("starting -> ready needs board 200 after the first resync", async () => {
  L.live.start();
  last().h.onOpen();
  expect(s().conn).toBe("starting");
  expect(f.board).toHaveLength(0);
  last().h.onResync();
  expect(s().conn).toBe("starting");
  await answerBoard(ok(boardOf(true, true, false)));
  expect(s()).toMatchObject({ conn: "ready", writable: true, needsYou: 2, retryAt: null });
  expect(s().lastDataAt).toBe(Date.now());
  expect(f.config.writable?.()).toBe(true);
});

test("login from system once after first ready, fallback null", async () => {
  await toReady();
  await flush();
  expect(s().login).toBe("octo");
  last().h.onDown("end");
  vi.advanceTimersByTime(1000);
  last().h.onOpen();
  expect(f.system).toHaveBeenCalledTimes(1);

  vi.resetModules();
  L = await import("./live");
  f.system.mockResolvedValue(ok({ sync: { ownLogins: [] } } as unknown as SystemStatus));
  await toReady();
  await flush();
  expect(s().login).toBeNull();
  f.system.mockResolvedValue(net);
  vi.resetModules();
  L = await import("./live");
  await toReady();
  await flush();
  expect(s().login).toBeNull();
});

test("a failed system read is retried at the next good board read, not before", async () => {
  f.system.mockResolvedValueOnce(net);
  await toReady();
  await flush();
  expect(s().system).toBeNull();
  expect(f.system).toHaveBeenCalledTimes(1);
  vi.advanceTimersByTime(10 * 60_000);
  await flush();
  expect(f.system).toHaveBeenCalledTimes(1);
  last().h.onResync();
  await answerBoard(net);
  expect(f.system).toHaveBeenCalledTimes(1);
  last().h.onResync();
  await answerBoard(ok(boardOf(true)));
  await flush();
  expect(f.system).toHaveBeenCalledTimes(2);
  expect(s().system).toEqual({ sync: { ownLogins: ["octo", "b"] } });
  last().h.onResync();
  await answerBoard(ok(boardOf(true)));
  expect(f.system).toHaveBeenCalledTimes(2);
});

test("system result kept from the login read, no extra request", async () => {
  expect(s().system).toBeNull();
  await toReady();
  await flush();
  expect(s().system).toEqual({ sync: { ownLogins: ["octo", "b"] } });
  expect(f.system).toHaveBeenCalledTimes(1);
});

test("boardSeq: read numbered when it starts, a read requested in flight starts after it", async () => {
  expect(L.live.boardReads()).toBe(0);
  expect(s().boardSeq).toBe(0);
  await toReady();
  expect(L.live.boardReads()).toBe(1);
  expect(s().boardSeq).toBe(1);
  last().h.onResync(); // read 2 starts
  expect(L.live.boardReads()).toBe(2);
  const after = L.live.boardReads(); // a command applied while read 2 is in flight
  last().h.onResync(); // queued behind read 2
  expect(L.live.boardReads()).toBe(2);
  const b2 = boardOf(true);
  await answerBoard(ok(b2));
  expect(s()).toMatchObject({ board: b2, boardSeq: 2 });
  expect(s().boardSeq > after).toBe(false); // started before the command: ignored by DS3
  expect(L.live.boardReads()).toBe(3); // queued read starts once read 2 ends
  const b3 = boardOf(true, true);
  await answerBoard(ok(b3));
  expect(s()).toMatchObject({ board: b3, boardSeq: 3 });
  expect(s().boardSeq > after).toBe(true); // only the queued read clears an overlay stamped mid-flight
  last().h.onResync();
  expect(L.live.boardReads()).toBe(4);
  await answerBoard(net);
  expect(s()).toMatchObject({ board: b3, boardSeq: 3 }); // a failed read keeps the stored seq
});

test("idle ready: no board or system request beyond the first", async () => {
  await toReady();
  await flush();
  vi.advanceTimersByTime(10 * 60_000);
  await flush();
  expect(f.board).toHaveLength(0);
  expect(L.live.boardReads()).toBe(1);
  expect(f.system).toHaveBeenCalledTimes(1);
});

test("starting -> no-data on network, retries at 5 s, 10 s, then every 30 s", async () => {
  L.live.start();
  last().h.onDown("network");
  expect(s()).toMatchObject({ conn: "no-data", writable: false, retryAt: Date.now() + 5000 });
  for (const ms of [5000, 10000, 30000, 30000]) {
    const n = f.opened.length;
    vi.advanceTimersByTime(ms - 1);
    expect(f.opened).toHaveLength(n);
    vi.advanceTimersByTime(1);
    expect(f.opened).toHaveLength(n + 1);
    expect(last().since).toBeNull();
    last().h.onDown("status");
    expect(s().conn).toBe("no-data");
  }
});

test("no-data -> ready on retry ok; board failure keeps no-data", async () => {
  L.live.start();
  last().h.onDown("network");
  vi.advanceTimersByTime(5000);
  last().h.onOpen();
  last().h.onResync();
  await answerBoard(net);
  expect(s().conn).toBe("no-data");
  expect(last().closed).toBe(true);
  vi.advanceTimersByTime(10000);
  last().h.onOpen();
  last().h.onResync();
  await answerBoard(ok(boardOf()));
  expect(s().conn).toBe("ready");
});

test("starting and no-data -> session-ended on 401, no dialog without data", async () => {
  L.live.start();
  last().h.onAuth({} as never);
  expect(s()).toMatchObject({ conn: "session-ended", sessionDialog: false, writable: false });

  vi.resetModules();
  L = await import("./live");
  L.live.start();
  last().h.onDown("network");
  vi.advanceTimersByTime(5000);
  last().h.onAuth({} as never);
  expect(s()).toMatchObject({ conn: "session-ended", sessionDialog: false });
});

test("ready -> reconnecting every 1 s -> offline after 10 s, then every 5 s", async () => {
  await toReconnecting();
  expect(s()).toMatchObject({ writable: false, retryAt: Date.now() + 1000 });
  for (let i = 1; i <= 10; i++) {
    const n = f.opened.length;
    vi.advanceTimersByTime(1000);
    expect(f.opened).toHaveLength(n + 1);
    expect(s().conn).toBe("reconnecting");
    last().h.onDown("network");
  }
  expect(s()).toMatchObject({ conn: "offline", writable: false, retryAt: Date.now() + 5000 });
  for (let i = 0; i < 3; i++) {
    const n = f.opened.length;
    vi.advanceTimersByTime(4999);
    expect(f.opened).toHaveLength(n);
    vi.advanceTimersByTime(1);
    expect(f.opened).toHaveLength(n + 1);
    last().h.onDown("network");
    expect(s().conn).toBe("offline");
  }
});

test("streams that open and close at once still reach offline after 10 s", async () => {
  await toReconnecting();
  for (let i = 0; i < 10; i++) {
    vi.advanceTimersByTime(1000);
    last().h.onOpen();
    last().h.onResync(); // lag resync, then the server ends the stream
    last().h.onDown("end");
  }
  expect(s().conn).toBe("offline");
});

test("an ev frame on a reopened stream restarts the reconnect window", async () => {
  await toReconnecting();
  for (let i = 0; i < 9; i++) {
    vi.advanceTimersByTime(1000);
    last().h.onDown("network");
  }
  vi.advanceTimersByTime(1000);
  last().h.onOpen();
  last().h.onEvent(ev(), "b-1");
  last().h.onDown("end");
  expect(s().conn).toBe("reconnecting");
});

test("a bare reopen that stays ready for the window restarts it on the next drop", async () => {
  await toReconnecting();
  vi.advanceTimersByTime(1000);
  last().h.onOpen(); // replay with since, nothing new
  expect(s().conn).toBe("ready");
  vi.advanceTimersByTime(60_000); // keepalive-idle
  last().h.onDown("silent");
  expect(s().conn).toBe("reconnecting");
  for (let i = 1; i <= 10; i++) {
    expect(s().conn).toBe("reconnecting");
    vi.advanceTimersByTime(1000);
    last().h.onDown("network");
  }
  expect(s().conn).toBe("offline");
});

test("reconnecting -> ready on reopen; since = last id, null after resync", async () => {
  await toReady();
  last().h.onEvent(ev(), "b1-7");
  last().h.onDown("silent");
  vi.advanceTimersByTime(1000);
  expect(last().since).toBe("b1-7");
  last().h.onOpen();
  expect(s()).toMatchObject({ conn: "ready", writable: true, retryAt: null });
  last().h.onResync();
  last().h.onDown("end");
  vi.advanceTimersByTime(1000);
  expect(last().since).toBeNull();
});

test("offline -> ready on reopen; retryNow runs the next attempt at once", async () => {
  await toReconnecting();
  for (let i = 0; i < 10; i++) {
    vi.advanceTimersByTime(1000);
    last().h.onDown("network");
  }
  expect(s().conn).toBe("offline");
  const n = f.opened.length;
  L.live.retryNow();
  expect(f.opened).toHaveLength(n + 1);
  last().h.onOpen();
  expect(s().conn).toBe("ready");
  L.live.retryNow();
  expect(f.opened).toHaveLength(n + 1);
});

test("ready, reconnecting, offline -> session-ended on 401; dialog with data", async () => {
  await toReady();
  L.live.sessionEnded();
  expect(s()).toMatchObject({ conn: "session-ended", sessionDialog: true, writable: false });
  expect(last().closed).toBe(true);

  for (const goOffline of [false, true]) {
    vi.resetModules();
    L = await import("./live");
    await toReconnecting();
    if (goOffline) {
      for (let i = 0; i < 10; i++) {
        vi.advanceTimersByTime(1000);
        last().h.onDown("network");
      }
      expect(s().conn).toBe("offline");
    }
    vi.advanceTimersByTime(goOffline ? 5000 : 1000);
    last().h.onAuth({} as never);
    expect(s()).toMatchObject({ conn: "session-ended", sessionDialog: true });
  }
});

test("session-ended retries every 5 s -> ready; dismissed dialog not reopened", async () => {
  await toReady();
  L.live.sessionEnded();
  L.live.dismissSessionDialog();
  expect(s().sessionDialog).toBe(false);
  for (let i = 0; i < 2; i++) {
    const n = f.opened.length;
    vi.advanceTimersByTime(4999);
    expect(f.opened).toHaveLength(n);
    vi.advanceTimersByTime(1);
    expect(f.opened).toHaveLength(n + 1);
    last().h.onAuth({} as never);
    expect(s()).toMatchObject({ conn: "session-ended", sessionDialog: false });
  }
  L.live.sessionEnded();
  expect(s().sessionDialog).toBe(false);
  vi.advanceTimersByTime(5000);
  last().h.onOpen();
  expect(s()).toMatchObject({ conn: "ready", writable: true, sessionDialog: false });
  L.live.sessionEnded();
  expect(s().sessionDialog).toBe(true);
});

test("sessionEnded before start is ignored (/open exchange 401)", () => {
  L.live.sessionEnded();
  f.config.onAuth?.();
  expect(s().conn).toBe("starting");
  expect(f.opened).toHaveLength(0);
});

test("no timer runs in ready", async () => {
  await toReady();
  await flush();
  expect(vi.getTimerCount()).toBe(0);
});

test("badge: ev debounced 500 ms trailing, one read in flight, pending coalesces", async () => {
  await toReady(boardOf(true));
  expect(s().needsYou).toBe(1);
  last().h.onEvent(ev(), "b-1");
  vi.advanceTimersByTime(400);
  last().h.onEvent(ev(), "b-2");
  vi.advanceTimersByTime(499);
  expect(f.board).toHaveLength(0);
  vi.advanceTimersByTime(1);
  expect(f.board).toHaveLength(1);
  last().h.onResync();
  last().h.onResync();
  last().h.onEvent(ev(), "b-3");
  vi.advanceTimersByTime(500);
  expect(f.board).toHaveLength(1);
  await answerBoard(ok({ ...boardOf(true, true, true), messageQuestions: 2 }));
  expect(s().needsYou).toBe(5);
  expect(f.board).toHaveLength(1);
  await answerBoard(ok(boardOf()));
  expect(s().needsYou).toBe(0);
  expect(f.board).toHaveLength(0);
});

test("badge: steady events re-read the board at most 2 s after the first", async () => {
  await toReady(boardOf(true));
  for (let t = 0; t < 1900; t += 400) {
    last().h.onEvent(ev(), `b-${t}`);
    vi.advanceTimersByTime(400);
  }
  expect(f.board).toHaveLength(1);
  await answerBoard(ok(boardOf()));
  last().h.onEvent(ev(), "b-x");
  vi.advanceTimersByTime(499);
  expect(f.board).toHaveLength(0);
  vi.advanceTimersByTime(1);
  expect(f.board).toHaveLength(1);
});

test("subscribe: kind filter, order, throwing subscriber isolated and logged once", async () => {
  const err = vi.spyOn(console, "error").mockImplementation(() => {});
  const got: string[] = [];
  L.subscribe(() => {
    throw new Error("boom");
  });
  L.subscribe((e) => got.push(`all ${e.kind}`));
  const off = L.subscribe((e) => got.push(`only ${e.kind}`), ["item-created" as never]);
  let resyncs = 0;
  L.onResync(() => resyncs++);
  await toReady();
  last().h.onEvent(ev("item-created"), "b-1");
  last().h.onEvent(ev("other"), "b-2");
  off();
  last().h.onEvent(ev("item-created"), "b-3");
  expect(got).toEqual(["all item-created", "only item-created", "all other", "all item-created"]);
  expect(err).toHaveBeenCalledTimes(1);
  expect(resyncs).toBe(1);
  err.mockRestore();
});

test("handlers of a closed stream are ignored", async () => {
  await toReady();
  const old = last();
  old.h.onDown("end");
  old.h.onDown("end");
  old.h.onOpen();
  expect(s().conn).toBe("reconnecting");
  expect(vi.getTimerCount()).toBe(1);
});

test("board 200 does not make reconnecting ready before the reopened stream opens", async () => {
  await toReady();
  last().h.onEvent(ev(), "b-1");
  vi.advanceTimersByTime(500);
  last().h.onEvent(ev(), "b-2");
  vi.advanceTimersByTime(500); // second read pending behind the first
  last().h.onDown("end");
  vi.advanceTimersByTime(1000); // attempt opened, no onOpen yet
  await answerBoard(ok(boardOf()));
  await answerBoard(ok(boardOf()));
  expect(s()).toMatchObject({ conn: "reconnecting", writable: false });
  last().h.onOpen();
  expect(s().conn).toBe("ready");
});

test("keepalive chunks do not notify in ready; lastDataAt published on session-ended", async () => {
  const body = new ReadableStream<Uint8Array>({
    start: (c) => {
      c.enqueue(new TextEncoder().encode(":\n\n"));
      c.close();
    },
  });
  vi.stubGlobal("fetch", async () => new Response(body, { status: 200 }));
  await toReady();
  const notify = vi.fn();
  L.live.state.sub(notify);
  vi.setSystemTime(Date.now() + 15_000);
  const at = Date.now();
  const res = await last().d.fetch("/api/events");
  expect(await res.text()).toBe(":\n\n");
  expect(notify).not.toHaveBeenCalled();
  vi.setSystemTime(at + 1000);
  L.live.sessionEnded();
  expect(s().lastDataAt).toBe(at);
  vi.unstubAllGlobals();
});

test("stream timer deps work as method calls and unbound under a window receiver check", async () => {
  const real = { set: globalThis.setTimeout, clear: globalThis.clearTimeout };
  // Chromium throws "Illegal invocation" when the receiver is not window.
  const guard = <F extends (...a: never[]) => unknown>(fn: F) =>
    function (this: unknown, ...a: Parameters<F>) {
      if (this !== undefined && this !== globalThis) throw new TypeError("Illegal invocation");
      return fn(...a);
    };
  vi.stubGlobal("setTimeout", guard(real.set as never));
  vi.stubGlobal("clearTimeout", guard(real.clear as never));
  try {
    L.live.start();
    const d = last().d;
    const hit = vi.fn();
    d.clearTimeout(d.setTimeout(hit, 10));
    const { setTimeout: st, clearTimeout: ct } = d;
    st(hit, 10);
    ct(undefined);
    vi.advanceTimersByTime(10);
    expect(hit).toHaveBeenCalledTimes(1);
  } finally {
    vi.unstubAllGlobals();
  }
});

test("a resync reads the board again, so a new cards-per-column value reaches state", async () => {
  await toReady(boardOf(true, false));
  expect(s().board?.cardsPerColumn).toBeUndefined();
  last().h.onResync();
  await answerBoard(ok({ ...boardOf(true, false), cardsPerColumn: 6 } as Board));
  expect(s().board?.cardsPerColumn).toBe(6);
});
