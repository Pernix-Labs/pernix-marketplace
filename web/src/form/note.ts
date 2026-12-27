import {
  agentLabel,
  categoryLabel,
  effortLabel,
  modelLabel,
  NOT_SET,
  priorityLabel,
  sizeLabel,
  typeLabel,
} from "../text/labels";
import type { FieldKey, FormValues } from "./state";
import { CHANGED, changedTo, NO_EFFORT } from "./text";

/** DS10 note under a field the user changed that also changed remotely. */
export function noteFor(k: FieldKey, v: FormValues): string {
  switch (k) {
    case "title":
      return v[k] ? changedTo(v[k]) : CHANGED;
    case "agent":
      return v.agent ? changedTo(agentLabel(v.agent)) : CHANGED;
    case "model":
      return v.model ? changedTo(modelLabel(v.agent, v.model)) : CHANGED;
    case "type":
      return changedTo(typeLabel(v.type));
    case "effort":
      return changedTo(v.effort ? effortLabel(v.effort) : NO_EFFORT);
    case "priority":
      return changedTo(v.priority ? priorityLabel(v.priority) : NOT_SET);
    case "size":
      return changedTo(v.size ? sizeLabel(v.size) : NOT_SET);
    case "category":
      return changedTo(v.category ? categoryLabel(v.category) : NOT_SET);
    default:
      return CHANGED;
  }
}
