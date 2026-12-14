import "./confirm.css";
import { useState } from "preact/hooks";
import type { Applied, DagRefusal, ItemView, Restored, Stage } from "../api";
import type { Result } from "../client/http";
import { action, command } from "../client/routes";
import { restoreSeal } from "../client/seal";
import { type Seg, stageLabel } from "../text/labels";
import { ruleSegs } from "../text/rules";
import { hhmm } from "../time";
import { Copyable } from "../ui/Copyable";
import { Radio } from "../ui/Radio";
import { Confirm } from "./ConfirmDialog";

export type Kind = "merge" | "override" | "restore" | "dag" | "revoke";
export type Answer = { ok: true; applied?: Applied } | { ok: false; error: Seg[] };

export const DONE: Record<Kind, string> = {
  merge: "Merge approved.",
  override: "Round cap overridden.",
  restore: "Sealed version restored.",
  dag: "DAG cap overridden.",
  revoke: "Merge approval taken back.",
};
const NETWORK: Record<Kind, string> = {
  merge: "Couldn't approve the merge. Try again.",
  override: "Couldn't override. Try again.",
  restore: "Couldn't restore. Try again.",
  dag: "Couldn't override. Try again.",
  revoke: "Couldn't take back the merge approval. Try again.",
};
// The daemon reports restore's human-only refusal as action `override` (api-gaps Q-D1).
const HUMAN_ONLY = { restore: "Only the human may restore a sealed item." };

/** R3.4: DAG refusals the requirement names; the rest show the daemon message (DV5). */
export function dagText(r: DagRefusal, message: string): string {
  if (typeof r === "object") {
    if ("not-escalated" in r) return "This task no longer needs an override.";
    if ("busy" in r)
      return `Another change is in progress until ${hhmm(r.busy.until)}. Try again then.`;
    if ("coord-removed" in r) return "This task was removed from the plan.";
  }
  return message;
}

/** One key per opening (DS9): every retry of this opening reuses it, a new opening gets a new one. */
export function opening(
  kind: Kind,
  id: string,
): (reason?: string, coord?: string) => Promise<Answer> {
  const send = action(
    (reason: string, coord: string, key: string): Promise<Result<Applied | Restored>> =>
      kind === "restore"
        ? restoreSeal(id, key)
        : command(
            id,
            kind === "merge"
              ? { kind: "grant-merge" }
              : kind === "revoke"
                ? { kind: "revoke-merge" }
                : kind === "dag"
                  ? { kind: "dag", override: { coord, reason: reason.trim() } }
                  : { kind: "override", reason: reason.trim() },
            key,
          ),
  );
  let lost = false;
  return async (reason = "", coord = "") => {
    const r = await send(reason, coord);
    if (r.ok) return { ok: true, applied: kind === "restore" ? undefined : (r.value as Applied) };
    const f = r.fail;
    if (f.type === "api" && f.status < 500 && f.status !== 401) {
      const d = f.error.detail;
      // R4.9: a lost attempt of this opening already restored the item.
      if (lost && "store" in d && d.store.code === "not-tampered") return { ok: true };
      if (kind === "restore" && "rule" in d && typeof d.rule === "object" && "human-only" in d.rule)
        return { ok: false, error: [HUMAN_ONLY.restore] };
      if (!("rule" in d)) return { ok: false, error: [f.error.message] };
      const rule = d.rule;
      return {
        ok: false,
        error:
          typeof rule === "object" && "dag" in rule
            ? [dagText(rule.dag, f.error.message)]
            : ruleSegs(rule, {}, f.error.message),
      };
    }
    if (f.type === "network") lost = true;
    return { ok: false, error: [NETWORK[kind]] };
  };
}

const named = (v: ItemView) => (
  <>
    <Copyable text={v.id}>{v.id}</Copyable> “{v.title}”
  </>
);

export function ConfirmAction({
  kind,
  view: v,
  stage,
  files,
  busy,
  error,
  onConfirm,
  onClose,
}: {
  kind: Kind;
  view: ItemView;
  stage: Stage | null;
  files: string[];
  busy: boolean;
  error: Seg[] | null;
  onConfirm(reason?: string, coord?: string): void;
  onClose(): void;
}) {
  const io = { busy, error, onConfirm, onClose };
  if (kind === "dag") return <DagConfirm {...io} view={v} />;
  if (kind === "revoke")
    return (
      <Confirm
        {...io}
        title="Take back merge approval?"
        body={<>{named(v)}: the foreman won't merge until you approve again.</>}
        confirm="Take back merge approval"
        busyLabel="Taking back…"
        tone="primary"
      />
    );
  if (kind === "merge")
    return (
      <Confirm
        {...io}
        title="Approve merge?"
        body={
          <>
            {named(v)}: checks are green. The foreman merges pull request #{v.pr?.number}.
          </>
        }
        confirm="Approve merge"
        busyLabel="Approving…"
        tone="primary"
      />
    );
  if (kind === "restore")
    return (
      <Confirm
        {...io}
        title="Restore sealed version?"
        body={
          <>
            {named(v)}: replaces the current contents of {files.length} file(s) with the sealed
            version: {files.join(", ")}.
          </>
        }
        confirm="Restore sealed version"
        busyLabel="Restoring…"
        tone="danger"
      />
    );
  const s = stage ?? "code-review";
  const n = s === "qa" ? v.qa.rejections : v.review.rejections;
  const back = v.status === s ? " and moves the item back to In Progress" : "";
  return (
    <Confirm
      {...io}
      title="Override the round cap?"
      body={
        <>
          {named(v)} has {n} rejections from {stageLabel(s)}. Override allows one more round
          {back}. The reason goes to History.
        </>
      }
      confirm="Override"
      busyLabel="Overriding…"
      tone="danger"
      reason={{ label: "Reason", helper: "Why one more round. Saved in History." }}
    />
  );
}

function DagConfirm({
  view: v,
  onConfirm,
  ...io
}: {
  view: ItemView;
  busy: boolean;
  error: Seg[] | null;
  onConfirm(reason?: string, coord?: string): void;
  onClose(): void;
}) {
  const coords = (v.dag?.coords ?? []).filter((c) => c.escalatedAt !== null && !c.removed);
  const [coord, setCoord] = useState(coords.length === 1 ? coords[0].coord : null);
  return (
    <Confirm
      {...io}
      title="Override the DAG cap?"
      body={<>{named(v)}: the chosen task gets one more round. The reason goes to History.</>}
      confirm="Override"
      busyLabel="Overriding…"
      tone="danger"
      blocked={coord === null}
      reason={{ label: "Reason", helper: "Why one more round. Saved in History." }}
      onConfirm={(reason) => coord !== null && onConfirm(reason, coord)}
    >
      <Radio
        label="Task"
        options={coords.map((c) => ({ value: c.coord, label: `${c.coord} · ${c.title}` }))}
        value={coord}
        onChange={setCoord}
      />
    </Confirm>
  );
}
