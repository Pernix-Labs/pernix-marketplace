import type { ItemView } from "../api";
import { createItem } from "../client/create";
import type { Fail } from "../client/http";
import * as client from "../client/routes";
import { type FormErrors, toErrors } from "./errors";
import { createPlan, diff, type FieldKey, type FormValues, merge } from "./state";

export type SubmitOutcome = {
  saved: FieldKey[];
  unsaved: FieldKey[];
  errors: FormErrors | null;
  failure: "network" | null;
};

/** One idempotency key per JSON body, reused until a 200 drops it (A -> B -> A is a new command). */
export class Keys {
  private m = new Map<string, string>();
  for(cmd: unknown): string {
    const k = JSON.stringify(cmd);
    let v = this.m.get(k);
    if (v === undefined) {
      v = crypto.randomUUID();
      this.m.set(k, v);
    }
    return v;
  }
  done(cmd: unknown): void {
    this.m.delete(JSON.stringify(cmd));
  }
}

function outcome(
  saved: FieldKey[],
  unsaved: FieldKey[],
  errors: FormErrors | null,
  failure: SubmitOutcome["failure"],
): SubmitOutcome {
  return { saved: [...new Set(saved)], unsaved: [...new Set(unsaved)], errors, failure };
}

const retryable = (f: Fail) =>
  f.type === "network" || ("status" in f && f.status >= 500) ? "network" : null;

/** DS10: one request; the same body reuses its key on retry (R8.4). */
export async function create(
  v: FormValues,
  keys: Keys,
): Promise<{ id: string | null; outcome: SubmitOutcome }> {
  const body = createPlan(v);
  const r = await createItem(body, keys.for(body));
  if (!r.ok) {
    const deps = v.deps.map((d) => d.target);
    return { id: null, outcome: outcome([], [], toErrors(r.fail, null, deps), retryable(r.fail)) };
  }
  keys.done(body);
  return { id: r.value.item, outcome: outcome([], [], null, null) };
}

/** DS5: one command at a time, plan recomputed from the latest view after every 200; untouched fields follow it (R7.1). */
export async function save(
  id: string,
  v: FormValues,
  view: ItemView,
  keys: Keys,
  baseline?: FormValues,
): Promise<{ view: ItemView; outcome: SubmitOutcome }> {
  const saved: FieldKey[] = [];
  let last = "";
  for (;;) {
    const plan = diff(baseline ? merge(v, baseline, view).values : v, view);
    const rest = plan.map((p) => p.field);
    if (plan.length === 0) return { view, outcome: outcome(saved, [], null, null) };
    const { cmd, field } = plan[0];
    // The daemon took the command but the view did not move: stop rather than loop.
    if (JSON.stringify(cmd) === last) return { view, outcome: outcome(saved, rest, null, null) };
    const r = await client.command(id, cmd, keys.for(cmd));
    if (!r.ok)
      return {
        view,
        outcome: outcome(saved, rest, toErrors(r.fail, field), retryable(r.fail)),
      };
    keys.done(cmd);
    saved.push(field);
    last = JSON.stringify(cmd);
    if (r.value.itemView) view = r.value.itemView;
    else {
      const g = await client.item(id);
      if (!g.ok)
        return {
          view,
          outcome: outcome(saved, rest.slice(1), toErrors(g.fail, field), retryable(g.fail)),
        };
      view = g.value;
    }
  }
}
