import type { AutoMergeDefault, SetAutoMergeDefault } from "../api";
import { call } from "./http";

// Lazy importers only (System route, form): never import from an entry module (RL4).
const PATH = "/api/settings/auto-merge";

export const autoMergeDefault = () => call<AutoMergeDefault>("GET", PATH);
export const setAutoMergeDefault = (on: boolean, key: string) =>
  call<AutoMergeDefault>("PUT", PATH, {
    json: { on } satisfies SetAutoMergeDefault,
    key,
    mutate: true,
  });
