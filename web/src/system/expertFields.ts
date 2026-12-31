import type { Effort, ExpertDraft, RoleAgent } from "../api";
import type { Fail } from "../client/http";
import { refusal } from "../project/text";
import { agentLabel, segsText } from "../text/labels";

export const KEYS = ["name", "description", "instructions", "agent", "model", "effort"] as const;
export type Key = (typeof KEYS)[number];
export type Fields = Record<Key, string>;

export function fresh(preset: Partial<Fields> = {}): Fields {
  const out = {} as Fields;
  for (const k of KEYS) out[k] = preset[k] ?? "";
  return out;
}

export function pick(
  f: Fields,
  patch: Partial<Pick<Fields, "agent" | "model" | "effort">>,
): Fields {
  return patch.agent === undefined
    ? { ...f, ...patch }
    : { ...f, agent: patch.agent, model: "", effort: "" };
}

export function dirty(f: Fields, base: Fields): boolean {
  return KEYS.some((k) => f[k] !== base[k]);
}

/** D25: the reply goes over the form, whoever wrote what: every field (New), or only `keys` (Edit). */
export function apply(
  f: Fields,
  draft: ExpertDraft,
  offered: (agent: string, model: string) => readonly string[],
  keys?: readonly Key[],
): Fields {
  const all = fresh(draft);
  if (keys) return { ...f, ...Object.fromEntries(keys.map((k) => [k, all[k]])) };
  return offered(all.agent, all.model).includes(all.effort) ? all : { ...all, effort: "" };
}

export const written = (f: Fields, before: Fields, after: Fields): Key[] =>
  KEYS.filter((k) => after[k] !== before[k] && f[k] === after[k]);

export type Body = { name: string; description: string; instructions: string; agent: RoleAgent };

function agentOf(f: Fields): RoleAgent {
  return {
    agent: f.agent,
    model: f.model || null,
    effort: (f.effort || null) as Effort | null,
  };
}

export function payload(f: Fields): Body {
  return {
    name: f.name,
    description: f.description,
    instructions: f.instructions,
    agent: agentOf(f),
  };
}

// R12.2: pernixd fills the fields not named from the newest text.
export function changedFields(f: Fields, base: Fields, named: readonly Key[] = []): Partial<Body> {
  const has = (k: Key) => named.includes(k) || f[k] !== base[k];
  const out: Partial<Body> = {};
  if (has("name")) out.name = f.name;
  if (has("description")) out.description = f.description;
  if (has("instructions")) out.instructions = f.instructions;
  if (has("agent") || has("model") || has("effort")) out.agent = agentOf(f);
  return out;
}

export const fieldsOf = (b: Partial<Body>): Partial<Record<Key, string>> => ({
  ...(b.name !== undefined && { name: b.name }),
  ...(b.description !== undefined && { description: b.description }),
  ...(b.instructions !== undefined && { instructions: b.instructions }),
  ...(b.agent && {
    agent: b.agent.agent,
    model: b.agent.model ?? "",
    effort: b.agent.effort ?? "",
  }),
});

type Offers = (agent: string, model: string, effort?: string) => boolean;

/** D3: untouched fields follow the newest text. `named`: fields of a try without an answer count as touched (FR3). */
export function follow(
  f: Fields,
  base: Fields,
  next: Fields,
  offers: Offers,
  named: readonly Key[] = [],
): Fields {
  const touched = (k: Key) => named.includes(k) || f[k] !== base[k];
  const out = { ...f };
  for (const k of KEYS) if (!touched(k)) out[k] = next[k];
  const agent = out.agent;
  const saved = (model: string) => agent === next.agent && model === next.model;
  const keep = (k: Key, ok: (v: string) => boolean) => {
    const [first, second] = touched(k) ? [f[k], next[k]] : [next[k], f[k]];
    out[k] = [first, second].find((x) => x === "" || ok(x)) ?? "";
  };
  keep("model", (v) => saved(v) || offers(agent, v));
  const model = out.model;
  keep("effort", (v) => (saved(model) && v === next.effort) || offers(agent, model, v));
  return out;
}

// The refusal text of the form. `agent`: the agent the form sent, named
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
