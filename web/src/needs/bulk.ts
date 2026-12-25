import { sendCommand } from "../assign/model";
import { expire } from "../ui/toasts";

export type Merge = "grant-merge" | "revoke-merge";
export type Sent = { id: string; ok: true } | { id: string; ok: false; error: string };

export const UNDO_MS = 5_000;

const NETWORK: Record<Merge, string> = {
  "grant-merge": "Couldn't approve the merge. Try again.",
  "revoke-merge": "Couldn't take back the merge approval. Try again.",
};

const one = async (id: string, kind: Merge): Promise<Sent> => {
  const r = await sendCommand(id, { kind }, NETWORK[kind]);
  return r.ok ? { id, ok: true } : { id, ok: false, error: r.error };
};

export const sendAll = (ids: readonly string[], kind: Merge): Promise<Sent[]> =>
  Promise.all(ids.map((id) => one(id, kind)));

/** Undo for the applied grants until `UNDO_MS` passes or `close` runs; `undo` is then null. */
export function undoable(applied: readonly string[], onEnd: () => void) {
  let open = true;
  const stop = expire(UNDO_MS, () => {
    open = false;
    onEnd();
  });
  const close = () => {
    open = false;
    stop();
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
