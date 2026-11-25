import type { Applied, CreateItem } from "../api";
import { call } from "./http";

// Lazy route module: imported only by the lazy form chunk, so this route stays off the entry.
export const createItem = (b: CreateItem, key?: string) =>
  call<Applied>("POST", "/api/items", { json: b, key, mutate: true });
