import "./confirm.css";
import type { Applied, ItemView, Stage } from "../api";
import { action, command } from "../client/routes";
import { stageLabel } from "../text/labels";
import { ruleText } from "../text/rules";
import { Confirm } from "./ConfirmDialog";

export type Kind = "merge" | "override";
export type Answer = { ok: true; applied: Applied } | { ok: false; error: string };

export const DONE: Record<Kind, string> = {
  merge: "Merge approved.",
  override: "Round cap overridden.",
};
const NETWORK: Record<Kind, string> = {
  merge: "Couldn't approve the merge. Try again.",
  override: "Couldn't override. Try again.",
};

/** One key per opening (DS9): every retry of this opening reuses it, a new opening gets a new one. */
export function opening(kind: Kind, id: string): (reason?: string) => Promise<Answer> {
  const send = action((reason: string, key: string) =>
    command(
      id,
      kind === "merge" ? { kind: "grant-merge" } : { kind: "override", reason: reason.trim() },
      key,
    ),
  );
  return async (reason = "") => {
    const r = await send(reason);
    if (r.ok) return { ok: true, applied: r.value };
    const f = r.fail;
    if (f.type === "api" && f.status < 500 && f.status !== 401) {
      const d = f.error.detail;
      return {
        ok: false,
        error: "rule" in d ? ruleText(d.rule, {}, f.error.message) : f.error.message,
      };
    }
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
