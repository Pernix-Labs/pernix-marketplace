import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { openStream, type StreamHandlers } from "./stream";

let log: string[];
let ctl: ReadableStreamDefaultController<Uint8Array>;
let req: { url: string; init: RequestInit };
const enc = new TextEncoder();
const push = (s: string) => ctl.enqueue(enc.encode(s));
const flush = () => vi.advanceTimersByTimeAsync(0);

const h: StreamHandlers = {
  onOpen: () => log.push("open"),
  onEvent: (e, id) => log.push(`ev ${id} ${(e as unknown as { n: number }).n}`),
  onResync: () => log.push("resync"),
  onAuth: (e) => log.push(`auth ${e.kind}`),
  onDown: (r) => log.push(`down ${r}`),
};

const streamed = () =>
  new Response(
    new ReadableStream<Uint8Array>({
      start: (c) => {
        ctl = c;
      },
    }),
    { status: 200, headers: { "Content-Type": "text/event-stream" } },
  );

const open = (since: string | null, res: () => Promise<Response> = async () => streamed()) =>
  openStream(since, h, {
    fetch: ((url: string, init: RequestInit) => {
      req = { url, init };
      return res();
    }) as typeof fetch,
    now: Date.now,
    setTimeout,
    clearTimeout,
  });

const ev = (id: string, n: number) => `event: ev\nid: ${id}\ndata: {"n":${n}}\n\n`;

beforeEach(() => {
  log = [];
  vi.useFakeTimers();
});
afterEach(() => vi.useRealTimers());

test("open: headers, no since, events delivered", async () => {
  open(null);
  await flush();
  expect(req.url).toBe("/api/events");
  expect((req.init.headers as Record<string, string>).Accept).toBe("text/event-stream");
  push(ev("a-1", 1));
  push("event: resync\ndata: {}\n\n");
  await flush();
  expect(log).toEqual(["open", "ev a-1 1", "resync"]);
});

test("since in query", async () => {
  open("a-7");
  await flush();
  expect(req.url).toBe("/api/events?since=a-7");
});

test("401 -> onAuth with parsed Error", async () => {
  const body = { kind: "auth", detail: { auth: "session-ended" }, message: "m" };
  open(null, async () => new Response(JSON.stringify(body), { status: 401 }));
  await flush();
  expect(log).toEqual(["auth auth"]);
});

test("5xx -> status, reject -> network, body end -> end", async () => {
  open(null, async () => new Response("", { status: 503 }));
  open(null, () => Promise.reject(new TypeError("x")));
  await flush();
  expect(log).toEqual(["down status", "down network"]);
  log = [];
  open(null);
  await flush();
  ctl.close();
  await flush();
  expect(log).toEqual(["open", "down end"]);
});

test("35 s silence -> silent, keepalive resets watchdog", async () => {
  open(null);
  await flush();
  await vi.advanceTimersByTimeAsync(30_000);
  push(":\n\n");
  await vi.advanceTimersByTimeAsync(30_000);
  expect(log).toEqual(["open"]);
  await vi.advanceTimersByTimeAsync(5_001);
  expect(log).toEqual(["open", "down silent"]);
  expect(req.init.signal?.aborted).toBe(true);
});

test("boot change -> resync before event; malformed JSON -> resync", async () => {
  open("a-5");
  await flush();
  push(ev("a-6", 6));
  push(ev("b-1", 1));
  push("event: ev\nid: b-2\ndata: {nope\n\n");
  await flush();
  expect(log).toEqual(["open", "ev a-6 6", "resync", "ev b-1 1", "resync"]);
});

test("close aborts and reports nothing", async () => {
  const s = open(null);
  await flush();
  s.close();
  await vi.advanceTimersByTimeAsync(40_000);
  expect(log).toEqual(["open"]);
  expect(req.init.signal?.aborted).toBe(true);
});

test("project and message frames dispatch px-project and px-message, no handler call, neighbours unchanged", async () => {
  const sent: Event[] = [];
  vi.stubGlobal("dispatchEvent", (e: Event) => sent.push(e) > 0);
  try {
    open(null);
    await flush();
    push(ev("a-1", 1));
    push('event: project\ndata: {"project":"p"}\n\n');
    push("event: project\ndata: {nope\n\n");
    push("event: message\ndata: {}\n\n");
    push(ev("a-2", 2));
    await flush();
    expect(log).toEqual(["open", "ev a-1 1", "ev a-2 2"]);
    expect(sent.map((e) => [e.type, (e as MessageEvent).data])).toEqual([
      ["px-project", '{"project":"p"}'],
      ["px-project", "{nope"],
      ["px-message", "{}"],
    ]);
    expect(sent[0]).toBeInstanceOf(MessageEvent);
  } finally {
    vi.unstubAllGlobals();
  }
});
