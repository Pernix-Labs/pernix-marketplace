import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Error as ApiError } from "../api";
import { call, configureClient } from "./http";
import {
  action,
  board,
  boardSearch,
  command,
  createItem,
  exchange,
  item,
  notes,
  restoreSeal,
  sealChanges,
} from "./routes";

type Req = { url: string; init: RequestInit };
let reqs: Req[];
let reply: () => Promise<Response>;

const err: ApiError = { kind: "auth", detail: { auth: "session-ended" } as never, message: "x" };
const json = (status: number, v: unknown) =>
  new Response(JSON.stringify(v), { status, headers: { "Content-Type": "application/json" } });
const headers = (r: Req) => r.init.headers as Record<string, string>;

beforeEach(() => {
  reqs = [];
  reply = async () => json(200, { ok: 1 });
  vi.stubGlobal("fetch", (url: string, init: RequestInit) => {
    reqs.push({ url, init });
    return reply();
  });
  configureClient({ writable: () => true, onAuth: () => {} });
});
afterEach(() => vi.unstubAllGlobals());

test("success parses JSON, same-origin relative URL", async () => {
  expect(await call("GET", "/api/x")).toEqual({ ok: true, value: { ok: 1 }, status: 200 });
  expect(reqs[0].url).toBe("/api/x");
  expect(reqs[0].init.credentials).toBe("same-origin");
  expect(headers(reqs[0]).Accept).toBe("application/json");
});

test("204 and 202 -> undefined", async () => {
  reply = async () => new Response(null, { status: 204 });
  expect(await exchange({ token: "t" })).toEqual({ ok: true, value: undefined, status: 204 });
  reply = async () => new Response(null, { status: 202 });
  expect(await call("POST", "/api/orca/read-now", { mutate: true })).toMatchObject({
    ok: true,
    status: 202,
  });
});

test("typed Error", async () => {
  const e = { kind: "not-found", detail: { what: "item" }, message: "m" };
  reply = async () => json(404, e);
  expect(await item("A1")).toEqual({ ok: false, fail: { type: "api", status: 404, error: e } });
});

test("non-JSON 421 and JSON without kind/detail -> http", async () => {
  reply = async () => new Response("Misdirected", { status: 421 });
  expect(await call("GET", "/api/board")).toEqual({
    ok: false,
    fail: { type: "http", status: 421 },
  });
  reply = async () => json(500, { kind: "x" });
  expect(await call("GET", "/api/board")).toEqual({
    ok: false,
    fail: { type: "http", status: 500 },
  });
});

test("network failure never throws", async () => {
  reply = () => Promise.reject(new TypeError("boom"));
  expect(await call("GET", "/api/board")).toEqual({ ok: false, fail: { type: "network" } });
});

test("offline gate sends nothing; reads and exchange still go", async () => {
  configureClient({ writable: () => false });
  expect(await createItem({} as never)).toEqual({ ok: false, fail: { type: "offline" } });
  expect(reqs).toHaveLength(0);
  await board();
  await exchange({ token: "t" });
  expect(reqs).toHaveLength(2);
  expect(headers(reqs[1])["Idempotency-Key"]).toBeUndefined();
});

test("mutation sends JSON and a fresh key per plain call", async () => {
  await createItem({ a: 1 } as never);
  await createItem({ a: 1 } as never);
  const [a, b] = reqs.map(headers);
  expect(a["Content-Type"]).toBe("application/json");
  expect(reqs[0].init.body).toBe('{"a":1}');
  expect(a["Idempotency-Key"]).toMatch(/^[0-9a-f-]{36}$/);
  expect(a["Idempotency-Key"]).not.toBe(b["Idempotency-Key"]);
});

test("action reuses one key across retries", async () => {
  const go = action(command);
  await go("A1", { k: 1 } as never);
  await go("A1", { k: 1 } as never);
  await action(command)("A1", { k: 1 } as never);
  const keys = reqs.map((r) => headers(r)["Idempotency-Key"]);
  expect(keys[0]).toBe(keys[1]);
  expect(keys[2]).not.toBe(keys[0]);
});

test("401 auth -> onAuth, other 401 or kinds do not", async () => {
  const onAuth = vi.fn();
  configureClient({ onAuth });
  reply = async () => json(401, err);
  expect(await board()).toEqual({ ok: false, fail: { type: "api", status: 401, error: err } });
  expect(onAuth).toHaveBeenCalledWith(err);
  reply = async () => json(403, err);
  await board();
  expect(onAuth).toHaveBeenCalledTimes(1);
});

test("path params encoded, query nulls dropped", async () => {
  await notes("a/b", "c:d");
  await board({ project: "p q", repo: null });
  expect(reqs[0].url).toBe("/api/items/a%2Fb/attachments/c%3Ad/notes");
  expect(reqs[1].url).toBe("/api/board?project=p+q");
});

test("board search, seal changes and restore: method, path, query, key", async () => {
  await boardSearch("a b&c");
  await sealChanges("it/1");
  await restoreSeal("it/1", "k-1");
  await restoreSeal("it/1");
  const [s, c, r, fresh] = reqs;
  expect([s.init.method, s.url]).toEqual(["GET", "/api/board/search?text=a+b%26c"]);
  expect([c.init.method, c.url]).toEqual(["GET", "/api/items/it%2F1/seal"]);
  expect(headers(c)["Idempotency-Key"]).toBeUndefined();
  expect([r.init.method, r.url]).toEqual(["POST", "/api/items/it%2F1/seal/restore"]);
  expect(headers(r)["Idempotency-Key"]).toBe("k-1");
  expect(headers(fresh)["Idempotency-Key"]).toMatch(/^[0-9a-f-]{36}$/);
});
