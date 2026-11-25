import type { Notes, Rendered, Staged } from "../api";
import { call } from "./http";

// Lazy route module: imported only by lazy chunks, so these routes stay off the entry.
const e = encodeURIComponent;
const at = (id: string, a: string) => `/api/items/${e(id)}/attachments/${e(a)}`;

export const upload = (id: string, bytes: Blob, media: string, key?: string) =>
  call<Staged>("POST", `/api/items/${e(id)}/uploads`, { bytes, media, key, mutate: true });
export const attachmentUrl = (id: string, a: string) => at(id, a);
export const rendered = (id: string, a: string) => call<Rendered>("GET", `${at(id, a)}/rendered`);
export const notes = (id: string, a: string) => call<Notes>("GET", `${at(id, a)}/notes`);
