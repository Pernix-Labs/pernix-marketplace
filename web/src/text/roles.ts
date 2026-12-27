import type { AgentRole, RoleAgent } from "../api";
import { agentModel } from "./labels";

export const ROLE_NAMES: Record<AgentRole, string> = {
  coordinator: "Coordinator",
  product: "Product",
  architect: "Architect",
  teamlead: "Team lead",
  qa: "QA",
};

/** A history line's words for a role agent that was set, or cleared (`to` null). */
export function roleAgentText(role: AgentRole, to: RoleAgent | null): string {
  const value = to && [agentModel(to.agent, to.model), to.effort].filter(Boolean).join(" · ");
  return `${ROLE_NAMES[role]} agent${value ? `: ${value}` : " cleared"}`;
}
