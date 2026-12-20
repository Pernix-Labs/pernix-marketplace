import type { Error as ApiError, EventView } from "../api";
import { parser } from "./sse";

export type StreamDeps = {
  fetch: typeof fetch;
  now: () => number;
  setTimeout: typeof setTimeout;
  clearTimeout: typeof clearTimeout;
};
export type StreamHandlers = {
  onOpen(): void;
  onEvent(e: EventView, id: string): void;
  onResync(): void;
  onAuth(err: ApiError): void;
  onDown(reason: "network" | "status" | "end" | "silent"): void;
};

/** 2 x 15 s server keepalive + 5 s slack (R6.6). */
export const SILENCE_MS = 35_000;

const boot = (id: string) => id.split("-")[0];

export function openStream(
  since: string | null,
  h: StreamHandlers,
  d: StreamDeps,
): { close(): void } {
  const ctl = new AbortController();
  let done = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let last = since;
  let warned = false;

  const finish = (reason: Parameters<StreamHandlers["onDown"]>[0] | null) => {
    if (done) return;
    done = true;
    d.clearTimeout(timer);
    ctl.abort();
    if (reason) h.onDown(reason);
  };
  const arm = () => {
    d.clearTimeout(timer);
    timer = d.setTimeout(() => finish("silent"), SILENCE_MS);
  };

  const feed = parser((f) => {
    if (done || "comment" in f) return;
    if (f.event === "resync") {
      last = null;
      h.onResync();
      return;
    }
    if (f.event === "project" || f.event === "message")
      return dispatchEvent(new MessageEvent(`px-${f.event}`, { data: f.data }));
    if (f.event !== "ev") return;
    let e: EventView;
    try {
      e = JSON.parse(f.data) as EventView;
    } catch {
      if (!warned) console.warn("pernix: malformed ev frame, resyncing");
      warned = true;
      last = null;
      h.onResync();
      return;
    }
    const id = f.id ?? "";
    if (last !== null && boot(last) !== boot(id)) h.onResync();
    last = id;
    h.onEvent(e, id);
  });

  const run = async () => {
    const url = since === null ? "/api/events" : `/api/events?since=${encodeURIComponent(since)}`;
    let res: Response;
    arm();
    try {
      res = await d.fetch(url, {
        headers: { Accept: "text/event-stream" },
        credentials: "same-origin",
        signal: ctl.signal,
      });
    } catch {
      return finish("network");
    }
    if (done) return;
    if (res.status === 401) {
      let body: unknown = null;
      try {
        body = await res.json();
      } catch {}
      if (done) return;
      const kind = (body as { kind?: unknown } | null)?.kind;
      if (typeof kind !== "string") return finish("status");
      finish(null);
      return h.onAuth(body as ApiError);
    }
    if (!res.ok || !res.body) return finish("status");
    h.onOpen();
    const reader = res.body.pipeThrough(new TextDecoderStream()).getReader();
    try {
      for (;;) {
        const { value, done: end } = await reader.read();
        if (done) return;
        if (end) return finish("end");
        arm();
        feed(value);
      }
    } catch {
      finish("network");
    }
  };
  void run();

  return { close: () => finish(null) };
}
