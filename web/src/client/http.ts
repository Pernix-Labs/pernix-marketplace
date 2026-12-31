import type { Error as ApiError } from "../api";
import { track } from "../store";
import { newKey } from "./key";

export type Fail =
  | { type: "api"; status: number; error: ApiError }
  | { type: "http"; status: number }
  | { type: "network" }
  | { type: "offline" };
export type Result<T> = { ok: true; value: T; status: number } | { ok: false; fail: Fail };

export type CallOpts = {
  json?: unknown;
  bytes?: Blob;
  media?: string;
  query?: Record<string, string | null>;
  key?: string;
  mutate?: boolean;
  signal?: AbortSignal;
};

/** pernixd's answer when it refused the request for good. Null: it may or may not have arrived, so a retry must repeat it. */
export const refusal = (f: Fail): ApiError | null =>
  f.type === "api" && f.status < 500 && f.error.kind !== "auth" ? f.error : null;

type Config = { writable: () => boolean; onAuth: (e: ApiError) => void };
const config: Config = { writable: () => true, onAuth: () => {} };

/** `live.ts` wires connection state in; kept here so the client never imports it. */
export function configureClient(c: Partial<Config>): void {
  Object.assign(config, c);
}

function isError(v: unknown): v is ApiError {
  const o = v as { kind?: unknown; detail?: unknown } | null;
  return (
    typeof o === "object" &&
    o !== null &&
    typeof o.kind === "string" &&
    typeof o.detail === "object" &&
    o.detail !== null
  );
}

type Method = "GET" | "POST" | "PUT" | "DELETE";

export const call = <T>(method: Method, path: string, opts?: CallOpts): Promise<Result<T>> =>
  track(send<T>(method, path, opts));

async function send<T>(method: Method, path: string, opts: CallOpts = {}): Promise<Result<T>> {
  if (opts.mutate && !config.writable()) return { ok: false, fail: { type: "offline" } };
  const headers: Record<string, string> = { Accept: "application/json" };
  let body: BodyInit | undefined;
  if (opts.bytes) {
    body = opts.bytes;
    headers["Content-Type"] = opts.media ?? opts.bytes.type;
  } else if (opts.json !== undefined) {
    body = JSON.stringify(opts.json);
    headers["Content-Type"] = "application/json";
  }
  if (opts.mutate) headers["Idempotency-Key"] = opts.key ?? newKey();
  let url = path;
  if (opts.query) {
    const q = new URLSearchParams();
    for (const [k, v] of Object.entries(opts.query)) if (v !== null) q.set(k, v);
    const s = q.toString();
    if (s) url += `?${s}`;
  }
  try {
    const res = await fetch(url, {
      method,
      headers,
      body,
      credentials: "same-origin",
      signal: opts.signal,
    });
    const text = await res.text().catch(() => "");
    let parsed: unknown;
    try {
      parsed = text === "" ? undefined : JSON.parse(text);
    } catch {
      return { ok: false, fail: { type: "http", status: res.status } };
    }
    // 204 and 202 carry no body.
    if (res.ok) return { ok: true, value: parsed as T, status: res.status };
    if (!isError(parsed)) return { ok: false, fail: { type: "http", status: res.status } };
    if (res.status === 401 && parsed.kind === "auth") config.onAuth(parsed);
    return { ok: false, fail: { type: "api", status: res.status, error: parsed } };
  } catch {
    return { ok: false, fail: { type: "network" } };
  }
}
