import type { Board } from "../api";

// P11 seam: suggestions come from values already on the board until the agent matrix exists.
const distinct = (xs: (string | null)[]) =>
  [...new Set(xs.filter((x): x is string => x !== null))].sort();

export function agentSuggestions(b: Board | null): string[] {
  return distinct((b?.entries ?? []).map((e) => e.agent));
}

export function modelSuggestions(b: Board | null, agent: string): string[] {
  return distinct((b?.entries ?? []).filter((e) => e.agent === agent).map((e) => e.model));
}
