import type { MarkRead, ReadMark } from "../api";
import { call } from "./http";
import { itemPath } from "./routes";

// Lazy route module for threads/unread.ts; a repeat is harmless (daemon ignores the key, marks never move back).
export const markRead = (id: string, th: string, upTo: string, key?: string) =>
  call<ReadMark>("POST", `${itemPath(id)}/threads/${encodeURIComponent(th)}/read`, {
    json: { upTo } satisfies MarkRead,
    key,
    mutate: true,
  });
