import type { Restored, SealChanges } from "../api";
import { call } from "./http";

// Lazy route module: imported only by lazy item chunks, so these routes stay off the entry.
const e = encodeURIComponent;

export const sealChanges = (id: string) => call<SealChanges>("GET", `/api/items/${e(id)}/seal`);
export const restoreSeal = (id: string, key?: string) =>
  call<Restored>("POST", `/api/items/${e(id)}/seal/restore`, { key, mutate: true });
