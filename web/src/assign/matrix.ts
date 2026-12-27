import { useCallback, useEffect, useState } from "preact/hooks";
import type { AgentMatrixView, CommandKind, Effort, ItemView, MatrixSource } from "../api";
import { agents } from "../client/assign";
import { NO_EFFORT } from "../form/text";
import { agentLabel, effortLabel, modelLabel } from "../text/labels";
import { logoFor } from "../ui/Avatar";
import type { SelectOption } from "../ui/Select";

export const RECOMMENDED = "Recommended for orchestration";
export const noModels = (agent: string) => `Orca lists no models for ${agent}.`;
export const NO_AGENTS = "No agents from Orca yet";
export const AGENT_FIRST = "Choose an agent first";
export const NONE_OFFERED = "None offered";
export const SAVED_GROUP = "Saved";
export const ORCA_GROUP = "Orca";
export const SAVED_IN_SETTINGS = "Saved in Settings";
export const NONE_YET = "None yet";
export const noEfforts = (model: string) => `Orca lists no effort levels for ${model}.`;
export const UNLISTED = "Orca no longer lists this. Pick another before starting.";
export const AGENT_DEFAULT = "Agent's own default";
export const ROLE_UNAVAILABLE = "You can choose another agent once Orca answers.";
export const READ_FAILED = "Can't load the agent list";

export type Saved = { agent: string; model: string; effort: string };
export type Notice = { tone: "info" | "warning"; title: string; body: string };
export type Lists = {
  agents: SelectOption[];
  models: SelectOption[];
  efforts: SelectOption[];
  agentOnly: boolean;
  notice: Notice | null;
};

/** CL5: degraded sources say what still works; the source name never shows (Q4). */
export function notice(source: MatrixSource, reason: string | null): Notice | null {
  const d = reason ? ` Details: ${reason}` : "";
  switch (source) {
    case "orca":
      return null;
    case "agents-only":
      return {
        tone: "info",
        title: "Orca did not list models for every agent",
        body: `Those agents start without a model or effort choice.${d}`,
      };
    case "stale":
      return {
        tone: "warning",
        title: "Showing the agent list from the last Orca read",
        body: `Orca is not answering. Start requests wait until it answers.${d}`,
      };
    case "unavailable":
      return {
        tone: "warning",
        title: "No agent list from Orca yet",
        body: `You can save the item without an agent and pick one once Orca answers.${d}`,
      };
  }
}

const keep = (
  saved: string,
  here: boolean,
  os: SelectOption[],
  helper: string | undefined = UNLISTED,
  name: (x: string) => string = (x) => x,
): SelectOption[] =>
  here && saved && !os.some((o) => o.value === saved)
    ? [{ value: saved, label: name(saved), helper }, ...os]
    : os;

/** `asGiven`: a role entry, whose model and effort go to the agent unchecked, so an alias Orca does not list (`opus`) is a plain choice. */
export function lists(
  m: AgentMatrixView,
  agent: string,
  model: string,
  saved: Saved,
  asGiven = false,
): Lists {
  const a = m.agents.find((x) => x.name === agent);
  const mo = a?.models.find((x) => x.id === model);
  const own = a?.own ?? null;
  const sameAgent = agent === saved.agent;
  const sameModel = sameAgent && model === saved.model;
  // A role entry's own model or effort stays in view and choosable, also when Orca lists none.
  const given = asGiven && sameAgent && !!(saved.model || saved.effort);
  const agentOnly = a !== undefined && !own && a.models.length === 0 && model === "" && !given;
  // K1: an own agent with no efforts (OpenCode) offers none for any model, Orca-listed ones too.
  const noEffort = own !== null && own.efforts.length === 0;
  const held = noEffort ? [] : own && (!mo || mo.saved) ? own.efforts : mo?.efforts;
  // Orca has no effort list for an alias or the agent's own default: offer every effort the agent knows.
  const offered = held ?? (asGiven ? [...new Set(a?.models.flatMap((x) => x.efforts))] : []);
  const efforts =
    agentOnly || held?.length === 0
      ? []
      : [
          { value: "", label: NO_EFFORT },
          ...offered.map((e) => ({ value: e, label: effortLabel(e) })),
        ];
  const unlisted = asGiven ? "" : UNLISTED;
  const n = notice(m.source, m.reason);
  const modelOpts = (a?.models ?? []).map((x): SelectOption => {
    const group = own ? { group: x.saved ? SAVED_GROUP : ORCA_GROUP } : {};
    if (x.saved) return { value: x.id, label: x.id, ...group };
    return x.recommended
      ? { value: x.id, label: modelLabel(agent, x.id), helper: RECOMMENDED, ...group }
      : { value: x.id, label: modelLabel(agent, x.id), ...group };
  });
  return {
    agents: keep(
      saved.agent,
      sameAgent,
      m.agents.map((x) => ({ value: x.name, label: agentLabel(x.name), avatar: logoFor(x.name) })),
      asGiven && m.source === "unavailable" ? "" : UNLISTED,
      agentLabel,
    ),
    models: [
      ...(asGiven && agent ? [{ value: "", label: AGENT_DEFAULT }] : []),
      ...keep(saved.model, asGiven ? sameAgent : sameModel, modelOpts, unlisted),
    ],
    efforts: noEffort
      ? []
      : keep(saved.effort, asGiven && !mo ? sameAgent : sameModel, efforts, unlisted),
    agentOnly,
    notice: n && asGiven && m.source === "unavailable" ? { ...n, body: ROLE_UNAVAILABLE } : n,
  };
}

export const agentChange = (agent: string) => ({ agent, model: "", effort: "" });

const NO_SAVED: Saved = { agent: "", model: "", effort: "" };

/** `given`: the saved role entry of an `asGiven` picker, which keeps every effort its list offers. A typed own name is not in `m` yet, so its agent's efforts apply. */
export function modelChange(
  m: AgentMatrixView,
  agent: string,
  model: string,
  effort: string,
  given?: Saved,
) {
  const efforts = lists(m, agent, model, given ?? NO_SAVED, !!given).efforts.map((o) => o.value);
  return { model, effort: efforts.includes(effort) ? effort : "" };
}

const listed = (m: AgentMatrixView | null, s: Saved) => {
  if (!m) return false;
  const a = m.agents.find((x) => x.name === s.agent);
  if (!a) return !s.agent || m.source === "unavailable";
  return !s.model || a.models.length === 0 || a.models.some((x) => x.id === s.model);
};

let last: AgentMatrixView | null = null;

/** Agent/model/effort sends in daemon order. The effort clear goes first only for a model change under a listed pair; otherwise the agent with no model goes first, which passes with any effort. */
export function modelSends(next: Saved, saved: Saved, m = last): CommandKind[] {
  const am = next.agent !== saved.agent || next.model !== saved.model;
  const ef = next.effort !== saved.effort;
  const agent = next.agent || null;
  const out: CommandKind[] = [];
  if (am && ef && saved.effort) {
    const viaNull = next.agent !== saved.agent || !listed(m, saved);
    if (viaNull) out.push({ kind: "edit-agent-model", agent, model: null });
    out.push({ kind: "edit-effort", effort: null });
    if (!viaNull || next.model)
      out.push({ kind: "edit-agent-model", agent, model: next.model || null });
  } else if (am) out.push({ kind: "edit-agent-model", agent, model: next.model || null });
  if (ef && (!am || next.effort))
    out.push({ kind: "edit-effort", effort: (next.effort || null) as Effort | null });
  return out;
}

export const savedOf = (v: ItemView): Saved => ({
  agent: v.agent ?? "",
  model: v.model ?? "",
  effort: v.effort ?? "",
});

/** R2.1: one read per mount, no polling; a failed read keeps the last matrix. `read` false: no
 * read, for a part handed its parent's state. */
export function useMatrix(read = true) {
  const [s, setS] = useState<{ m: AgentMatrixView | null; failed: boolean }>({
    m: null,
    failed: false,
  });
  const load = useCallback(() => {
    setS((x) => ({ ...x, failed: false }));
    void agents().then((r) => {
      if (r.ok) last = r.value;
      setS((x) => (r.ok ? { m: r.value, failed: false } : { ...x, failed: true }));
    });
  }, []);
  useEffect(() => {
    if (read) load();
  }, []);
  return { ...s, retry: load };
}
