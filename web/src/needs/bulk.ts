import type { Fail } from "../client/http";
import { action, command } from "../client/routes";
import { ruleText } from "../text/rules";

export type Merge = "grant-merge" | "revoke-merge";
export type Sent = { id: string; ok: true } | { id: string; ok: false; error: string };

export const UNDO_MS = 5_000;

const NETWORK: Record<Merge, string> = {
  "grant-merge": "Couldn't approve the merge. Try again.",
  "revoke-merge": "Couldn't take back the merge approval. Try again.",
};

function failText(f: Fail, kind: Merge): string {
  if (f.type !== "api" || f.status >= 500 || f.status === 401) return NETWORK[kind];
  const d = f.error.detail;
  return "rule" in d ? ruleText(d.rule, {}, f.error.message) : f.error.message;
}

async function one(id: string, kind: Merge): Promise<Sent> {
  const send = action((key: string) => command(id, { kind }, key));
  let r = await send();
  if (!r.ok && r.fail.type === "network") r = await send();
  return r.ok ? { id, ok: true } : { id, ok: false, error: failText(r.fail, kind) };
}

export const sendAll = (ids: readonly string[], kind: Merge): Promise<Sent[]> =>
  Promise.all(ids.map((id) => one(id, kind)));

/** Undo for the applied grants until `UNDO_MS` passes or `close` runs; `undo` is then null. */
export function undoable(applied: readonly string[], onEnd: () => void) {
  let open = true;
  const t = setTimeout(() => {
    open = false;
    onEnd();
  }, UNDO_MS);
  const close = () => {
    open = false;
    clearTimeout(t);
  };
  return {
    close,
    undo(): Promise<Sent[]> | null {
      if (!open) return null;
      close();
      return sendAll(applied, "revoke-merge");
    },
  };
}
export type Undo = ReturnType<typeof undoable>;
