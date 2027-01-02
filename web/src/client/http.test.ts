import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import type { Error as ApiError } from "../api";
import * as assign from "./assign";
import * as attachments from "./attachments";
import { notes } from "./attachments";
import * as create from "./create";
import { createItem } from "./create";
import { call, configureClient } from "./http";
import * as listen from "./listen";
import * as loginApi from "./login";
import * as pauseApi from "./pause";
import * as render from "./render";
import * as routes from "./routes";
import { action, board, command, exchange, item } from "./routes";
import * as seal from "./seal";
import * as search from "./search";
import * as settings from "./settings";
import * as terminal from "./terminal";
import * as threads from "./threads";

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

type Pin = [run: () => Promise<unknown>, method: string, url: string, key?: string];
const k = "k-1";
const b = {} as never;
const PINS: Record<string, Pin> = {
  "routes.health": [() => routes.health(), "GET", "/healthz"],
  "routes.exchange": [() => routes.exchange(b), "POST", "/api/session"],
  "routes.board": [() => routes.board({ project: "p", repo: null }), "GET", "/api/board?project=p"],
  "create.createItem": [() => create.createItem(b, k), "POST", "/api/items", k],
  "routes.item": [() => routes.item("it/1"), "GET", "/api/items/it%2F1"],
  "routes.command": [() => routes.command("it/1", b, k), "POST", "/api/items/it%2F1/commands", k],
  "attachments.upload": [
    () => attachments.upload("it/1", new Blob(["x"]), "png", k),
    "POST",
    "/api/items/it%2F1/uploads",
    k,
  ],
  "attachments.rendered": [
    () => attachments.rendered("it/1", "a:1"),
    "GET",
    "/api/items/it%2F1/attachments/a%3A1/rendered",
  ],
  "attachments.notes": [
    () => attachments.notes("it/1", "a:1"),
    "GET",
    "/api/items/it%2F1/attachments/a%3A1/notes",
  ],
  "attachments.descriptionRendered": [
    () => attachments.descriptionRendered("it/1"),
    "GET",
    "/api/items/it%2F1/description/rendered",
  ],
  "render.render": [() => render.render(b), "POST", "/api/render"],
  "assign.agents": [() => assign.agents(), "GET", "/api/agents"],
  "assign.limit": [() => assign.limit(), "GET", "/api/limit"],
  "assign.setLimit": [() => assign.setLimit({ inProgressLimit: 3 }, k), "PUT", "/api/limit", k],
  "terminal.focusTerminal": [
    () => terminal.focusTerminal("term_1", k),
    "POST",
    "/api/terminal/focus",
    k,
  ],
  "settings.autoMergeDefault": [
    () => settings.autoMergeDefault(),
    "GET",
    "/api/settings/auto-merge",
  ],
  "settings.setAutoMergeDefault": [
    () => settings.setAutoMergeDefault(true, k),
    "PUT",
    "/api/settings/auto-merge",
    k,
  ],
  "settings.autoApproveDefault": [
    () => settings.autoApproveDefault(),
    "GET",
    "/api/settings/auto-approve",
  ],
  "settings.setAutoApproveDefault": [
    () => settings.setAutoApproveDefault(true, k),
    "PUT",
    "/api/settings/auto-approve",
    k,
  ],
  "settings.roleAgents": [() => settings.roleAgents(), "GET", "/api/settings/role-agents"],
  "settings.setRoleAgent": [
    () => settings.setRoleAgent({ role: "qa", entry: null }, k),
    "PUT",
    "/api/settings/role-agents",
    k,
  ],
  "settings.aiHelp": [() => settings.aiHelp(), "GET", "/api/settings/form-help"],
  "settings.setAiHelp": [
    () => settings.setAiHelp({ entry: null }, k),
    "PUT",
    "/api/settings/form-help",
    k,
  ],
  "settings.aiHelpState": [() => settings.aiHelpState(), "GET", "/api/settings/form-help/state"],
  "settings.addOwnModel": [
    () => settings.addOwnModel({ agent: "codex", name: "gpt-6-luna" }, k),
    "POST",
    "/api/settings/models",
    k,
  ],
  "settings.removeOwnModel": [
    () => settings.removeOwnModel({ agent: "codex", name: "gpt-6-luna" }, k),
    "DELETE",
    "/api/settings/models",
    k,
  ],
  "settings.projectRoleAgents": [
    () => settings.projectRoleAgents("a b"),
    "GET",
    "/api/project?project=a+b",
  ],
  "settings.setProjectRoleAgent": [
    () => settings.setProjectRoleAgent("p", { role: "qa", entry: null }, k),
    "POST",
    "/api/project/commands?project=p",
    k,
  ],
  "settings.cardsPerColumn": [
    () => settings.cardsPerColumn(),
    "GET",
    "/api/settings/cards-per-column",
  ],
  "settings.setCardsPerColumn": [
    () => settings.setCardsPerColumn(9, k),
    "PUT",
    "/api/settings/cards-per-column",
    k,
  ],
  "listen.listen": [() => listen.listen(), "GET", "/api/settings/listen"],
  "listen.addListen": [
    () => listen.addListen("100.101.102.103", false, k),
    "POST",
    "/api/settings/listen",
    k,
  ],
  "listen.removeListen": [
    () => listen.removeListen("fd7a:115c:a1e0::1", k),
    "DELETE",
    "/api/settings/listen?addr=fd7a%3A115c%3Aa1e0%3A%3A1",
    k,
  ],
  "listen.pair": [() => listen.pair("100.101.102.103", k), "POST", "/api/settings/listen/pair", k],
  "routes.system": [() => routes.system(), "GET", "/api/system"],
  "routes.pushPolicy": [() => routes.pushPolicy(b, k), "POST", "/api/repos/push-policy", k],
  "routes.sync": [() => routes.sync(b, k), "POST", "/api/repos/sync", k],
  "routes.readNow": [() => routes.readNow(k), "POST", "/api/orca/read-now", k],
  "login.login": [() => loginApi.login(b, k), "POST", "/api/repos/login", k],
  "pause.pause": [() => pauseApi.pause(b, k), "POST", "/api/pauses", k],
  "pause.resume": [() => pauseApi.resume(b, k), "POST", "/api/pauses/resume", k],
  "routes.logins": [() => routes.logins(b, k), "PUT", "/api/logins", k],
  "search.boardSearch": [
    () => search.boardSearch("a b&c"),
    "GET",
    "/api/board/search?text=a+b%26c",
  ],
  "seal.sealChanges": [() => seal.sealChanges("it/1"), "GET", "/api/items/it%2F1/seal"],
  "seal.restoreSeal": [
    () => seal.restoreSeal("it/1", k),
    "POST",
    "/api/items/it%2F1/seal/restore",
    k,
  ],
  "threads.markRead": [
    () => threads.markRead("it/1", "th:1", "po_1", k),
    "POST",
    "/api/items/it%2F1/threads/th%3A1/read",
    k,
  ],
};

describe("route pins", () => {
  for (const [name, [run, method, url, key]] of Object.entries(PINS))
    test(`${name}: ${method} ${url}`, async () => {
      await run();
      expect([reqs[0].init.method, reqs[0].url]).toEqual([method, url]);
      expect(headers(reqs[0])["Idempotency-Key"]).toBe(key);
    });

  test("threads.markRead body is upTo only", async () => {
    await threads.markRead("it/1", "th:1", "po_1");
    expect(reqs[0].init.body).toBe('{"upTo":"po_1"}');
    expect(headers(reqs[0])["Idempotency-Key"]).toMatch(/^[0-9a-f-]{36}$/);
  });

  test("client/threads is imported only by threads/unread.ts", () => {
    const src = fileURLToPath(new URL("..", import.meta.url));
    const walk = (d: string): string[] =>
      readdirSync(d, { withFileTypes: true }).flatMap((e) =>
        e.isDirectory()
          ? walk(`${d}${e.name}/`)
          : /\.tsx?$/.test(e.name) && !/\.test\.tsx?$/.test(e.name)
            ? [`${d}${e.name}`]
            : [],
      );
    const users = walk(src)
      .filter((f) => /client\/threads["']/.test(readFileSync(f, "utf8")))
      .map((f) => f.slice(src.length));
    expect(users).toEqual(["threads/unread.ts"]);
  });

  test("mutation without a key gets a fresh one", async () => {
    await seal.restoreSeal("it/1");
    expect(headers(reqs[0])["Idempotency-Key"]).toMatch(/^[0-9a-f-]{36}$/);
  });

  test("every route defined under client/ has a pin", () => {
    const dir = fileURLToPath(new URL(".", import.meta.url));
    const defined = readdirSync(dir)
      .filter((f) => /\.ts$/.test(f) && !/\.test\.ts$/.test(f))
      .flatMap((f) =>
        readFileSync(dir + f, "utf8")
          .split(/\n(?=export )/)
          .flatMap((d) => {
            const m = /^export const (\w+) =/.exec(d);
            return m && /\bcall</.test(d) ? [`${f.replace(/\.ts$/, "")}.${m[1]}`] : [];
          }),
      );
    expect(defined.sort()).toEqual(Object.keys(PINS).sort());
  });
});
