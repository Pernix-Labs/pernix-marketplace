import type { ListenCandidate, ListenState } from "../api";

/** True only when `text` is a candidate the daemon marks Tailscale (RL15: no range test here). Display only: the daemon decides (R1.11). */
export const tailscaleCandidate = (text: string, candidates: ListenCandidate[]) =>
  candidates.some((c) => c.tailscale && c.addr === text.trim());

export const STATE_TEXT: Record<ListenState, string> = {
  serving: "Serving",
  absent: "No network on this computer has this address now",
  "addr-in-use": "Port in use, retrying",
  "permission-denied": "Not permitted to listen here, retrying",
  "bind-failed": "Couldn't listen here, retrying",
  "not-tailscale": "Not on Tailscale now. Allow unencrypted connections to use it on this network.",
};
