import "./confirm.css";
import type { Applied, ItemView, Restored, Stage } from "../api";
import type { Result } from "../client/http";
import { action, command } from "../client/routes";
import { restoreSeal } from "../client/seal";
import { stageLabel } from "../text/labels";
import { ruleText } from "../text/rules";
import { Confirm } from "./ConfirmDialog";

export type Kind = "merge" | "override" | "restore";
export type Answer = { ok: true; applied?: Applied } | { ok: false; error: string };

export const DONE: Record<Kind, string> = {
  merge: "Merge approved.",
  override: "Round cap overridden.",
  restore: "Sealed version restored.",
};
const NETWORK: Record<Kind, string> = {
  merge: "Couldn't approve the merge. Try again.",
  override: "Couldn't override. Try again.",
  restore: "Couldn't restore. Try again.",
};
// The daemon reports restore's human-only refusal as action `override` (api-gaps Q-D1).
const HUMAN_ONLY = { restore: "Only the human may restore a sealed item." };

/** One key per opening (DS9): every retry of this opening reuses it, a new opening gets a new one. */
export function opening(kind: Kind, id: string): (reason?: string) => Promise<Answer> {
  const send = action(
    (reason: string, key: string): Promise<Result<Applied | Restored>> =>
      kind === "restore"
        ? restoreSeal(id, key)
        : command(
            id,
            kind === "merge"
              ? { kind: "grant-merge" }
              : { kind: "override", reason: reason.trim() },
            key,
          ),
  );
  let lost = false;
  return async (reason = "") => {
    const r = await send(reason);
    if (r.ok) return { ok: true, applied: kind === "restore" ? undefined : (r.value as Applied) };
    const f = r.fail;
    if (f.type === "api" && f.status < 500 && f.status !== 401) {
      const d = f.error.detail;
      // R4.9: a lost attempt of this opening already restored the item.
      if (lost && "store" in d && d.store.code === "not-tampered") return { ok: true };
      if (kind === "restore" && "rule" in d && typeof d.rule === "object" && "human-only" in d.rule)
        return { ok: false, error: HUMAN_ONLY.restore };
      return {
        ok: false,
        error: "rule" in d ? ruleText(d.rule, {}, f.error.message) : f.error.message,
      };
    }
    if (f.type === "network") lost = true;
    return { ok: false, error: NETWORK[kind] };
  };
}

const named = (v: ItemView) => `${v.id} “${v.title}”`;

export function ConfirmAction({
  kind,
  view: v,
  stage,
  busy,
  error,
  onConfirm,
  onClose,
}: {
  kind: Kind;
  view: ItemView;
  stage: Stage | null;
  busy: boolean;
  error: string | null;
  onConfirm(reason?: string): void;
  onClose(): void;
}) {
  const io = { busy, error, onConfirm, onClose };
  if (kind === "merge")
    return (
      <Confirm
        {...io}
        title="Approve merge?"
        body={`${named(v)}: the foreman may merge pull request #${v.pr?.number} once its checks pass.`}
        confirm="Approve merge"
        busyLabel="Approving…"
        tone="primary"
      />
    );
  if (kind === "restore") {
    // Same list as sealView(v).files; importing seal.ts would pull the item chunk into this group.
    const files = (v.tampered ?? []).map((t) => t.path);
    return (
      <Confirm
        {...io}
        title="Restore sealed version?"
        body={`${named(v)}: replaces the current contents of ${files.length} file(s) with the sealed version: ${files.join(", ")}.`}
        confirm="Restore sealed version"
        busyLabel="Restoring…"
        tone="danger"
      />
    );
  }
  const s = stage ?? "code-review";
  const n = s === "qa" ? v.qa.rejections : v.review.rejections;
  const back = v.status === s ? " and moves the item back to In Progress" : "";
  return (
    <Confirm
      {...io}
      title="Override the round cap?"
      body={`${named(v)} has ${n} rejections from ${stageLabel(s)}. Override allows one more round${back}. The reason goes to History.`}
      confirm="Override"
      busyLabel="Overriding…"
      tone="danger"
      reason={{ label: "Reason", helper: "Why one more round. Saved in History." }}
    />
  );
}
