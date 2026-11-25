import type {
  Applied,
  Board,
  BoardQuery,
  CommandKind,
  CreateItem,
  Health,
  ItemView,
  LoginBound,
  LoginRequest,
  LoginsRequest,
  Notes,
  OwnLogins,
  PushPolicy,
  PushPolicyRequest,
  Rendered,
  RenderRequest,
  RepoRequest,
  Restored,
  SealChanges,
  SearchHits,
  SessionExchange,
  Staged,
  SystemStatus,
} from "../api";
import { call } from "./http";

const e = encodeURIComponent;
const at = (id: string, a: string) => `/api/items/${e(id)}/attachments/${e(a)}`;

export const health = () => call<Health>("GET", "/healthz");
export const exchange = (b: SessionExchange) => call<void>("POST", "/api/session", { json: b });
export const board = (q?: BoardQuery) => call<Board>("GET", "/api/board", { query: q });
export const createItem = (b: CreateItem, key?: string) =>
  call<Applied>("POST", "/api/items", { json: b, key, mutate: true });
export const boardSearch = (text: string) =>
  call<SearchHits>("GET", "/api/board/search", { query: { text } });
export const item = (id: string) => call<ItemView>("GET", `/api/items/${e(id)}`);
export const command = (id: string, b: CommandKind, key?: string) =>
  call<Applied>("POST", `/api/items/${e(id)}/commands`, { json: b, key, mutate: true });
export const sealChanges = (id: string) => call<SealChanges>("GET", `/api/items/${e(id)}/seal`);
export const restoreSeal = (id: string, key?: string) =>
  call<Restored>("POST", `/api/items/${e(id)}/seal/restore`, { key, mutate: true });
export const upload = (id: string, bytes: Blob, media: string, key?: string) =>
  call<Staged>("POST", `/api/items/${e(id)}/uploads`, { bytes, media, key, mutate: true });
export const attachmentUrl = (id: string, a: string) => at(id, a);
export const rendered = (id: string, a: string) => call<Rendered>("GET", `${at(id, a)}/rendered`);
export const notes = (id: string, a: string) => call<Notes>("GET", `${at(id, a)}/notes`);
export const render = (b: RenderRequest) => call<Rendered>("POST", "/api/render", { json: b });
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
  const key = crypto.randomUUID();
  return (...a: A) => f(...a, key);
}
