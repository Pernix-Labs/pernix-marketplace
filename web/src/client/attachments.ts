import type { Notes, Rendered, Staged } from "../api";
import { call } from "./http";
import { itemPath } from "./routes";

// Lazy route module: imported only by lazy chunks, so these routes stay off the entry.
export const upload = (id: string | null, bytes: Blob, media: string, key?: string) =>
  call<Staged>("POST", id === null ? "/api/messages/uploads" : `${itemPath(id)}/uploads`, {
    bytes,
    media,
    key,
    mutate: true,
  });
export const attachmentUrl = (id: string, a: string) =>
  `${itemPath(id)}/attachments/${encodeURIComponent(a)}`;
export const rendered = (id: string, a: string) =>
  call<Rendered>("GET", `${attachmentUrl(id, a)}/rendered`);
export const notes = (id: string, a: string) => call<Notes>("GET", `${attachmentUrl(id, a)}/notes`);
export const descriptionRendered = (id: string) =>
  call<Rendered>("GET", `${itemPath(id)}/description/rendered`);
