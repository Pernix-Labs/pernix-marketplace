import type { AddListenAddr, ListenView, PairLink, PairRequest } from "../api";
import { call } from "./http";

// Lazy importers only (System route, form): never import from an entry module (RL4).
const PATH = "/api/settings/listen";

export const listen = () => call<ListenView>("GET", PATH);
export const addListen = (addr: string, allowUnencrypted: boolean, key: string) =>
  call<ListenView>("POST", PATH, {
    json: { addr, allowUnencrypted } satisfies AddListenAddr,
    key,
    mutate: true,
  });
export const removeListen = (addr: string, key: string) =>
  call<ListenView>("DELETE", PATH, { query: { addr }, key, mutate: true });
export const pair = (addr: string, key: string) =>
  call<PairLink>("POST", `${PATH}/pair`, {
    json: { addr } satisfies PairRequest,
    key,
    mutate: true,
  });
