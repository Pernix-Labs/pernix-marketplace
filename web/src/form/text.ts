import type { Outcome, Status, Until } from "../api";
import { agentLabel, idSeg, type Seg, statusText } from "../text/labels";
import { assertNever } from "../text/never";
import type { FieldKey } from "./state";

export function fieldKeyLabel(k: FieldKey): string {
  switch (k) {
    case "type":
      return "Type";
    case "title":
      return "Title";
    case "description":
      return "Description";
    case "project":
      return "Project";
    case "repo":
      return "Repo";
    case "agent":
      return "Agent";
    case "model":
      return "Model";
    case "effort":
      return "Effort";
    case "priority":
      return "Priority";
    case "size":
      return "Size";
    case "category":
      return "Category";
    case "deps":
      return "Dependencies";
    case "skips":
      return "Stages";
    case "reason":
      return "Reason";
    case "autoApprove":
      return "Auto Approve";
    case "autoMerge":
      return "Auto Merge";
    case "needsQa":
      return "QA";
    default:
      return assertNever(k, "This field");
  }
}

/** D6: the edge resolves when the target is Done; the gate picks which of this item's moves waits. */
export function gateHelper(u: Until, id: string): Seg[] {
  switch (u) {
    case "start":
      return ["Start waits until ", idSeg(id), " is Done."];
    case "implement":
      return ["In Progress waits until ", idSeg(id), " is Done."];
    case "merge":
      return ["Merge waits until ", idSeg(id), " is Done."];
    default:
      return [assertNever(u, `Waits until ${id} is Done.`)];
  }
}
export function untilLabel(u: Until): string {
  switch (u) {
    case "start":
    case "implement":
    case "merge":
      return `until ${u}`;
    default:
      return assertNever(u, "until");
  }
}
export const BLOCKED = "Blocked: ";

export const NEW_ITEM = "New item";
export const editHead = (id: string) => `Edit ${id}`;
export const CREATE = "Create item";
export const SAVE = "Save changes";
export const CANCEL = "Cancel";
export const RETRY = "Retry";

export const TYPE_HELPER = "Spec items get Requirements, Design, Test cases and Tasks to approve.";
export const TITLE_HELPER = "Up to 120 characters.";
export const CHOOSE_SIZE = "Choose a size.";
export const DESCRIPTION_HELPER = "Markdown.";
export const IMAGES_HELPER = "Markdown. Paste or drop images.";
export const IMAGES_AFTER_CREATE = "Add images after the item is created.";
export const UPLOAD_LOAD_FAILED = "Couldn't start the upload. Try again.";
export const DESCRIPTION_PLACEHOLDER = "Describe the outcome, constraints and how to verify it.";
export const PROJECT_HELPER = "Prefilled from the board filter.";
export const REPO_HELPER = "The item lives in this repo's board.";
export const AGENT_HELPER = "From the Pernix agent matrix.";
export const modelHelper = (agent: string) => `Models of ${agentLabel(agent)}.`;
export const EFFORT_HELPER = "Passed to the worker.";
export const ASSIGNEE_UNSET = "Set when the foreman starts it.";
export const ASSIGNEE_SET = "Set by the foreman's start.";
export const STAGES_HELPER = "Spikes skip all three and go from In Progress to Done.";
export const approveHelper = (own: readonly string[] | null) =>
  own === null
    ? "Follows the Auto Approve default on the Settings page."
    : own.length > 0
      ? "The foreman approves the chosen documents."
      : "Only you approve these documents.";
export const CHOOSE_DOCS = "Choose documents";
export const DOCUMENTS = "Documents";
export const approveOptions = (d: boolean | null) => [
  {
    value: "default",
    label: d === null ? "Use default" : `Use default (currently ${d ? "On" : "Off"})`,
  },
  { value: "choose", label: CHOOSE_DOCS },
];
export const mergeHelper = (on: boolean | null) =>
  on === null
    ? "Follows the Auto Merge default on the Settings page."
    : on
      ? "The foreman merges once CI is green and QA passed."
      : "The foreman asks you before it merges this item's PR.";
/** `d`: the System default, null while not yet read, undefined on an older daemon that refuses null (no row). */
export const mergeOptions = (d: boolean | null | undefined) => [
  { value: "on", label: "On" },
  { value: "off", label: "Off" },
  ...(d === undefined
    ? []
    : [
        {
          value: "default",
          label: d === null ? "Use default" : `Use default (currently ${d ? "On" : "Off"})`,
        },
      ]),
];

export const WHERE = "Where";
export const WHO = "Who works on it";
export const APPROVALS = "Approvals";
export const APPROVALS_META = "Only you change these";
export const GATE_POINT = "Gate point";
export const DEPS_EMPTY = "None. This item can start without waiting on another.";
export const ADD_DEP = "Add dependency";
export const REMOVE_DEP = "Remove dependency";
export const NO_ITEMS = "No items to add";
export const NOT_LOADED = "Not loaded yet";
export const NO_MATCH = "No items match";
export const noItem = (id: string): Seg[] => ["No item ", idSeg(id), " on this board."];

export const NO_PROJECT = "No project";
export const NO_PROJECT_HELPER = "This repo has no project yet. Add it to a project in Orca.";
export const NO_REPOS = "No repos on this board. Add a repo in Orca first.";

export const FIXED = "Fixed after create.";
export const TYPE_LOCKED = "Locked once the item is assigned.";
export const LOCKED_ASSIGNED = "Locked while assigned.";
export const APPROVE_LOCKED = "All docs are approved, so the set is locked.";
export const lockedIn = (s: Status, o?: Outcome | null) => `Locked in ${statusText(s, o)}.`;
export const assignedTo = (agent: string) => `Assigned to ${agentLabel(agent)}`;
export const ASSIGNED_BODY =
  "Agent, model, effort and type are locked while it is assigned. Move it back to Planned to change them.";
export const MOVE_TO_PLANNED = "Move to Planned";

export const NOTHING_CREATED = "Nothing was created.";
export const CREATE_FAILED = "Couldn't create the item. Nothing was created.";
export const SAVE_FAILED = "Couldn't save.";
export const READ_ONLY = "This item is read-only.";
export const openItem = (id: string) => `Open ${id}`;
export const OTHER_LOGIN = "This item is on another login's board. It can't be edited here.";
export const RECONNECT = "Reconnect to save.";
export const WAIT_UPLOADS = "Wait for images to upload.";
export const changedTo = (value: string) => `Changed to ${value} since you opened it.`;
export const CHANGED = "Changed since you opened it.";
export const followUpOf = (id: string) => `Follow-up of ${id}`;

export const sealedReadOnly = (status: string) => `${status} items are read-only.`;
export const ASSIGNEE = "Assignee";
export const CHOOSE_PROJECT = "Choose a project";
export const CHOOSE_REPO = "Choose a repo";
export const PROJECT_FIRST = "Choose a project first";
export const PROJECT_EMPTY = "This project has no repos";
export const NO_EFFORT = "None";
