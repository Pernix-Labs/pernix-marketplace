import type { ReadMark } from "../api";
import { call } from "./http";

// Lazy route module for threads/unread.ts; a repeat is harmless (daemon ignores the key, marks never move back).
const e = encodeURIComponent;

export const markRead = (id: string, th: string, upTo: string, key?: string) =>
  call<ReadMark>("POST", `/api/items/${e(id)}/threads/${e(th)}/read`, {
    json: { upTo },
    key,
    mutate: true,
  });
