import type {
  Applied,
  Board,
  BoardQuery,
  CommandKind,
  Health,
  ItemView,
  LoginBound,
  LoginRequest,
  LoginsRequest,
  OwnLogins,
  PushPolicy,
  PushPolicyRequest,
  RepoRequest,
  SessionExchange,
  SystemStatus,
} from "../api";
import { call } from "./http";
import { newKey } from "./key";

export const itemPath = (id: string) => `/api/items/${encodeURIComponent(id)}`;

export const health = () => call<Health>("GET", "/healthz");
export const exchange = (b: SessionExchange) => call<void>("POST", "/api/session", { json: b });
export const board = (q?: BoardQuery) => call<Board>("GET", "/api/board", { query: q });
export const item = (id: string) => call<ItemView>("GET", itemPath(id));
export const command = (id: string, b: CommandKind, key?: string) =>
  call<Applied>("POST", `${itemPath(id)}/commands`, { json: b, key, mutate: true });
export const system = () => call<SystemStatus>("GET", "/api/system");
export const pushPolicy = (b: PushPolicyRequest, key?: string) =>
  call<PushPolicy>("POST", "/api/repos/push-policy", { json: b, key, mutate: true });
export const sync = (b: RepoRequest, key?: string) =>
  call<void>("POST", "/api/repos/sync", { json: b, key, mutate: true });
export const readNow = (key?: string) =>
  call<void>("POST", "/api/orca/read-now", { key, mutate: true });
export const login = (b: LoginRequest, key?: string) =>
  call<LoginBound>("POST", "/api/repos/login", { json: b, key, mutate: true });
export const logins = (b: LoginsRequest, key?: string) =>
  call<OwnLogins>("PUT", "/api/logins", { json: b, key, mutate: true });

/** DS10: one key per user action, reused by every retry of it. */
export function action<A extends unknown[], R>(
  f: (...a: [...A, string]) => Promise<R>,
): (...a: A) => Promise<R> {
  const key = newKey();
  return (...a: A) => f(...a, key);
}
