import type { CommandKind, ItemView } from "../api";
import * as client from "../client/routes";
import { type Store, store } from "../store";
import { type FormErrors, toErrors } from "./errors";
import { createPlan, diff, type FieldKey, type FormValues } from "./state";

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

/** `keys` go with the handoff so the edit page's Retry resends with the failed command's key (C3). */
export const handoff: Store<{
  id: string;
  values: FormValues;
  outcome: SubmitOutcome;
  keys: Keys;
} | null> = store(null);

/** A field counts as saved only when none of its commands is left unsent. */
function outcome(
  saved: FieldKey[],
  unsaved: FieldKey[],
  errors: FormErrors | null,
  failure: SubmitOutcome["failure"],
): SubmitOutcome {
  const u = [...new Set(unsaved)];
  return { saved: [...new Set(saved)].filter((k) => !u.includes(k)), unsaved: u, errors, failure };
}

const followField = (c: CommandKind): FieldKey => (c.kind === "set-skips" ? "skips" : "deps");

export async function create(
  v: FormValues,
  keys: Keys,
): Promise<{ id: string | null; outcome: SubmitOutcome }> {
  const { body, followUps } = createPlan(v);
  const r = await client.createItem(body, keys.for(body));
  if (!r.ok)
    return {
      id: null,
      outcome: outcome(
        [],
        [],
        toErrors(r.fail, null),
        r.fail.type === "network" ? "network" : null,
      ),
    };
  keys.done(body);
  const id = r.value.item;
  const saved: FieldKey[] = [];
  for (const [i, cmd] of followUps.entries()) {
    const field = followField(cmd);
    const c = await client.command(id, cmd, keys.for(cmd));
    if (!c.ok) {
      const out = outcome(
        saved,
        followUps.slice(i).map(followField),
        toErrors(c.fail, field),
        c.fail.type === "network" ? "network" : null,
      );
      handoff.set({ id, values: v, outcome: out, keys });
      return { id, outcome: out };
    }
    keys.done(cmd);
    saved.push(field);
  }
  return { id, outcome: outcome(saved, [], null, null) };
}

/** DS5: one command at a time, plan recomputed from the latest view after every 200. */
export async function save(
  id: string,
  v: FormValues,
  view: ItemView,
  keys: Keys,
): Promise<{ view: ItemView; outcome: SubmitOutcome }> {
  const saved: FieldKey[] = [];
  let last = "";
  for (;;) {
    const plan = diff(v, view);
    const rest = plan.map((p) => p.field);
    if (plan.length === 0) return { view, outcome: outcome(saved, [], null, null) };
    const { cmd, field } = plan[0];
    // The daemon took the command but the view did not move: stop rather than loop.
    if (JSON.stringify(cmd) === last) return { view, outcome: outcome(saved, rest, null, null) };
    const r = await client.command(id, cmd, keys.for(cmd));
    if (!r.ok)
      return {
        view,
        outcome: outcome(
          saved,
          rest,
          toErrors(r.fail, field),
          r.fail.type === "network" ? "network" : null,
        ),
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
          outcome: outcome(
            saved,
            rest.slice(1),
            toErrors(g.fail, field),
            g.fail.type === "network" ? "network" : null,
          ),
        };
      view = g.value;
    }
  }
}
