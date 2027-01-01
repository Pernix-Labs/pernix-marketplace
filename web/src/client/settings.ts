import type {
  AiHelpState,
  AiHelpView,
  AutoApproveDefault,
  AutoMergeDefault,
  CardsPerColumn,
  OwnModelChange,
  OwnModelsView,
  ProjectCommand,
  ProjectView,
  ProjectWriteResult,
  RoleAgents,
  SetAiHelp,
  SetAutoApproveDefault,
  SetAutoMergeDefault,
  SetRoleAgent,
} from "../api";
import { call } from "./http";

// Lazy importers only (System route, form): never import from an entry module (RL4).
const PATH = "/api/settings/auto-merge";
const APPROVE = "/api/settings/auto-approve";
const ROLES = "/api/settings/role-agents";
const CARDS = "/api/settings/cards-per-column";
const AI_HELP = "/api/settings/form-help";
const MODELS = "/api/settings/models";

export const autoMergeDefault = () => call<AutoMergeDefault>("GET", PATH);
export const setAutoMergeDefault = (on: boolean, key: string) =>
  call<AutoMergeDefault>("PUT", PATH, {
    json: { on } satisfies SetAutoMergeDefault,
    key,
    mutate: true,
  });
export const autoApproveDefault = () => call<AutoApproveDefault>("GET", APPROVE);
export const setAutoApproveDefault = (on: boolean, key: string) =>
  call<AutoApproveDefault>("PUT", APPROVE, {
    json: { on } satisfies SetAutoApproveDefault,
    key,
    mutate: true,
  });
export const cardsPerColumn = () => call<CardsPerColumn>("GET", CARDS);
export const setCardsPerColumn = (n: number, key: string) =>
  call<CardsPerColumn>("PUT", CARDS, {
    json: { cardsPerColumn: n } satisfies CardsPerColumn,
    key,
    mutate: true,
  });
export const roleAgents = () => call<RoleAgents>("GET", ROLES);
export const setRoleAgent = (b: SetRoleAgent, key: string) =>
  call<RoleAgents>("PUT", ROLES, { json: b, key, mutate: true });
export const aiHelp = () => call<AiHelpView>("GET", AI_HELP);
export const setAiHelp = (b: SetAiHelp, key: string) =>
  call<AiHelpView>("PUT", AI_HELP, { json: b, key, mutate: true });
export const aiHelpState = () => call<AiHelpState>("GET", `${AI_HELP}/state`);
export const addOwnModel = (b: OwnModelChange, key: string) =>
  call<OwnModelsView>("POST", MODELS, { json: b, key, mutate: true });
export const removeOwnModel = (b: OwnModelChange, key: string) =>
  call<OwnModelsView>("DELETE", MODELS, { json: b, key, mutate: true });
// Same calls as project/api.ts: importing it would split the project page and add a preload to the entry.
export const projectRoleAgents = (project: string) =>
  call<ProjectView>("GET", "/api/project", { query: { project } });
export const setProjectRoleAgent = (project: string, b: SetRoleAgent, key: string) =>
  call<ProjectWriteResult>("POST", "/api/project/commands", {
    query: { project },
    json: { kind: "set-role-agent", ...b } satisfies ProjectCommand,
    key,
    mutate: true,
  });
