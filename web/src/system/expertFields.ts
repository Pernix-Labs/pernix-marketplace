import type { Effort, ExpertDraft, RoleAgent } from "../api";
import type { Fail } from "../client/http";
import { refusal } from "../project/text";
import { agentLabel, segsText } from "../text/labels";

export const KEYS = ["name", "description", "instructions", "agent", "model", "effort"] as const;
export type Key = (typeof KEYS)[number];
export type FieldState = { value: string; mine: boolean };
export type Fields = Record<Key, FieldState>;

export function fresh(preset: Partial<Record<Key, string>> = {}): Fields {
  const out = {} as Fields;
  for (const k of KEYS) out[k] = { value: preset[k] ?? "", mine: false };
  return out;
}

export function typed(f: Fields, k: Key, value: string): Fields {
  return { ...f, [k]: { value, mine: value !== "" } };
}

// Model and effort reset by an agent pick are not mine.
export function pickAgent(f: Fields, agent: string): Fields {
  return {
    ...f,
    agent: { value: agent, mine: agent !== "" },
    model: { value: "", mine: false },
    effort: { value: "", mine: false },
  };
}

// The matrix picker sends model and effort together; effort stays mine only while unchanged.
export function pick(
  f: Fields,
  patch: { agent?: string; model?: string; effort?: string },
): Fields {
  if (patch.agent !== undefined) return pickAgent(f, patch.agent);
  if (patch.model !== undefined) {
    const effort = patch.effort ?? f.effort.value;
    return {
      ...f,
      model: { value: patch.model, mine: patch.model !== "" },
      effort: { value: effort, mine: f.effort.mine && effort === f.effort.value },
    };
  }
  if (patch.effort !== undefined) return typed(f, "effort", patch.effort);
  return f;
}

export function dirty(f: Fields, base: Fields): boolean {
  return KEYS.some((k) => f[k].value !== base[k].value);
}

// Effort is skipped when the agent and model in the form do not offer it.
export function apply(
  f: Fields,
  draft: ExpertDraft,
  offered: (agent: string, model: string) => readonly string[],
): { fields: Fields; changed: boolean } {
  let g = f;
  let changed = false;
  const put = (k: Key, value: string) => {
    if (g[k].mine) return;
    if (g[k].value !== value) changed = true;
    g = { ...g, [k]: { value, mine: false } };
  };
  put("name", draft.name);
  put("description", draft.description);
  put("instructions", draft.instructions);
  put("agent", draft.agent);
  put("model", draft.model ?? "");
  const effort = draft.effort ?? "";
  if (effort === "" || offered(g.agent.value, g.model.value).includes(effort))
    put("effort", effort);
  return { fields: g, changed };
}

export function payload(f: Fields): {
  name: string;
  description: string;
  instructions: string;
  agent: RoleAgent;
} {
  return {
    name: f.name.value,
    description: f.description.value,
    instructions: f.instructions.value,
    agent: {
      agent: f.agent.value,
      model: f.model.value || null,
      effort: (f.effort.value || null) as Effort | null,
    },
  };
}

// One refusal text for the form and Copy to project. `agent`: the agent the form sent, named
// when the daemon refuses it (it is not installed here).
export function refused(f: Fail, agent?: string): { key?: Key; text: string } {
  if (f.type === "api" && "bad-request" in f.error.detail) {
    const b = f.error.detail["bad-request"];
    const key = KEYS.find((k) => k === b.field);
    if (key === "agent" && !b.reason && agent)
      return { key, text: `${agentLabel(agent)} is not installed on this computer.` };
    if (key) return { key, text: b.reason ?? segsText(refusal(f).text) };
  }
  if (
    f.type === "api" &&
    "not-found" in f.error.detail &&
    f.error.detail["not-found"].id === "expert"
  )
    return { text: "Already gone." };
  return { text: segsText(refusal(f).text) };
}
