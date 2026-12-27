import { useId, useRef, useState } from "preact/hooks";
import type { ItemView, Needs, PreconditionReport, Stage, Status } from "../api";
import { STATUSES } from "../board/order";
import { useBoard } from "../live";
import { agentLabel, type Seg, stageLabel, statusLabel } from "../text/labels";
import { docsApprovedRows, preSegs } from "../text/pre";
import { preFailureSegs } from "../text/rules";
import { Assignee } from "../ui/Assignee";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Copyable } from "../ui/Copyable";
import { Icon } from "../ui/Icon";
import { useMobile } from "../ui/media";
import { Overlay } from "../ui/Overlay";
import { Skeleton } from "../ui/Skeleton";
import { Segs, TermLink } from "../ui/TermLink";
import { Textarea } from "../ui/Textarea";
import { FieldShell, helpAttrs, TextField } from "../ui/TextField";
import type { DialogKind, MoveInput } from "./needs";

const sup = { label: "Superseded by (optional)", helper: "Links the two items." };

export type InputKind = Exclude<DialogKind, "none">;

const filled = (s?: string) => !!s?.trim();

/** Whether the dialog's primary button is enabled for `input`. */
export function ready(kind: InputKind, needs: Needs, input: MoveInput): boolean {
  if (kind !== "move-back") return filled(input.reason);
  return (
    (!needs.reason || filled(input.reason)) &&
    (!needs.quote || filled(input.quote)) &&
    (!needs.prRef || input.pr !== undefined)
  );
}

const rejections = (item: ItemView, stage: Stage) =>
  stage === "qa" ? item.qa.rejections : item.review.rejections;

export function InputDialog({
  kind,
  id,
  from,
  to,
  hold,
  needs,
  item,
  onConfirm,
  onClose,
}: {
  kind: InputKind;
  id: string;
  from: Status;
  to: Status;
  hold?: Stage;
  needs: Needs;
  /** Override needs it for the round number, Move back for the assignee; Skeleton until it arrives. */
  item?: ItemView | null;
  onConfirm: (input: MoveInput) => void;
  onClose: () => void;
}) {
  const mobile = useMobile();
  const size = mobile ? "touch" : "md";
  const entries = useBoard()?.entries ?? [];
  const selId = useId();
  const [input, setInput] = useState<MoveInput>({});
  const go = useRef<HTMLButtonElement>(null);
  const set = (k: keyof MoveInput) => (e: Event) => {
    const v = (e.currentTarget as HTMLInputElement).value;
    setInput((i) => ({ ...i, [k]: k === "pr" ? (/^\d+$/.test(v) ? Number(v) : undefined) : v }));
  };
  const reason = (helper: string, placeholder?: string) => (
    <Textarea
      label="Reason"
      helper={helper}
      placeholder={placeholder}
      size={size}
      required
      submit={go}
      onInput={set("reason")}
    />
  );
  const footer = (variant: "danger" | "primary", label: string) => [
    <Button key="c" size={size} onClick={onClose}>
      Cancel
    </Button>,
    <Button
      key="p"
      ref={go}
      variant={variant}
      size={size}
      disabled={!ready(kind, needs, input)}
      onClick={() => onConfirm(input)}
    >
      {label}
    </Button>,
  ];
  const st = statusLabel(to);

  if (kind === "abandon")
    return (
      <Overlay
        size="md"
        title={`Abandon ${id}?`}
        heading={
          <>
            Abandon <Copyable text={id}>{id}</Copyable>?
          </>
        }
        summary="It becomes read-only. Threads freeze and the assignment ends."
        footer={footer("danger", "Abandon item")}
        onClose={onClose}
      >
        {reason("Required. Kept in history.", "Why drop it?")}
        <FieldShell id={selId} {...sup} size={size}>
          <select
            class={`px-field__input px-mv-select${input.supersededBy ? "" : " px-mv-select--empty"}`}
            {...helpAttrs(selId, sup)}
            onChange={set("supersededBy")}
          >
            <option value="">Choose an item</option>
            {entries
              .filter((e) => e.id !== id)
              .map((e) => (
                <option key={e.id} value={e.id}>{`${e.id} · ${e.title}`}</option>
              ))}
          </select>
          <Icon name="chevron-down" />
        </FieldShell>
      </Overlay>
    );

  if (kind === "override") {
    const stage = hold ?? "code-review";
    const sl = stageLabel(stage);
    const n = item ? rejections(item, stage) : null;
    return (
      <Overlay
        size="md"
        title="Override the round cap"
        summary={
          n === null ? (
            <Skeleton />
          ) : (
            <>
              Lets <Copyable text={id}>{id}</Copyable> enter {sl} round {n + 1}.
            </>
          )
        }
        footer={footer("danger", "Override")}
        onClose={onClose}
      >
        {n !== null && (
          <Banner tone="warning" title="Round cap reached" size={mobile ? "mobile" : "desktop"}>
            {`${sl} rejected it ${n} times. It now waits on the foreman.`}
          </Banner>
        )}
        {reason("Required. Shown in history with your name.")}
      </Overlay>
    );
  }

  const a = needs.confirmDrop && item && typeof item.assignee === "object" ? item.assignee : null;
  const forward = STATUSES.indexOf(to) > STATUSES.indexOf(from);
  return (
    <Overlay
      title={forward ? `Move ${id} to ${st}?` : `Move ${id} back to ${st}?`}
      heading={
        <>
          Move <Copyable text={id}>{id}</Copyable> {forward ? "to" : "back to"} {st}?
        </>
      }
      summary={needs.confirmDrop ? "This drops the current assignment." : undefined}
      footer={footer("primary", `Move to ${st}`)}
      onClose={onClose}
    >
      {(a || needs.reason || needs.quote || needs.prRef) && [
        a && <Assignee key="a" assignee={a} full term={(h) => <TermLink handle={h} />} />,
        a && (
          <p key="p" class={mobile ? "px-mv-drop" : "px-mv-drop px-mv-drop--label"}>
            {`${agentLabel(a.agent.agent)}'s assignment ends with reason dropped. The branch and its pushed commits stay.`}
          </p>
        ),
        to === "done" && needs.reason && (
          <p key="d" class={mobile ? "px-mv-drop" : "px-mv-drop px-mv-drop--label"}>
            This closes the item without a pull request.
          </p>
        ),
        needs.reason && reason("Required. Kept in history."),
        needs.quote && (
          <Textarea label="Quote" size={size} required submit={go} onInput={set("quote")} />
        ),
        needs.prRef && (
          <TextField label="PR number" size={size} inputMode="numeric" onInput={set("pr")} />
        ),
      ]}
    </Overlay>
  );
}

/** Every checked precondition with pass/fail; `docs-approved` splits per gate when the item is known. */
export function failedRows(r: PreconditionReport, item?: ItemView | null) {
  return r.checked.flatMap((p): { text: Seg[]; pass: boolean }[] => {
    const pass = !r.failed.includes(p);
    if (p === "docs-approved" && item?.docs)
      return docsApprovedRows({ item }).map((x) => ({ text: [x.text], pass: pass || x.pass }));
    return [{ text: preSegs(p, { item }), pass }];
  });
}

export function FailedDialog({
  id,
  to,
  report,
  item,
  onClose,
}: {
  id: string;
  to: Status;
  report: PreconditionReport;
  item?: ItemView | null;
  onClose: () => void;
}) {
  const mobile = useMobile();
  const st = statusLabel(to);
  return (
    <Overlay
      title={`Can't move to ${st}`}
      summary="The daemon rejected the move. Nothing changed."
      footer={
        <Button variant="primary" size={mobile ? "touch" : "md"} onClick={onClose}>
          Got it
        </Button>
      }
      onClose={onClose}
    >
      <p class="px-mv-needs">
        <Segs segs={preFailureSegs(report.primary, { item, row: report.row })} />
      </p>
      <p class="px-mv-needs">
        Moving <Copyable text={id}>{id}</Copyable> to {st} needs:
      </p>
      <ul class={`px-mv-checks${mobile ? " px-mv-checks--touch" : ""}`}>
        {failedRows(report, item).map((x, i) => (
          <li key={i} class={x.pass ? "px-mv-check" : "px-mv-check px-mv-check--fail"}>
            <Icon name={x.pass ? "check" : "close"} />
            <span>
              <span class="px-sr-only">{x.pass ? "Pass: " : "Fail: "}</span>
              <Segs segs={x.text} />
            </span>
          </li>
        ))}
      </ul>
    </Overlay>
  );
}
