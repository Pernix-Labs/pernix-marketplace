import { createPortal } from "preact";
import { useEffect, useState } from "preact/hooks";
import type { DocGate, ItemView, PreconditionReport, SystemStatus } from "../api";
import { sortedFlags } from "../board/Card";
import { FailedDialog } from "../move/dialogs";
import { beginMove, choose, type Gesture } from "../move/flow";
import { MoveTo } from "../move/MoveTo";
import { dialogFor } from "../move/needs";
import { HEADER_SLOT } from "../shell/HeaderSlot";
import {
  docLabel,
  flagLabel,
  gateLabel,
  projectLabel,
  statusLabel,
  typeLabel,
} from "../text/labels";
import { age } from "../time";
import { Breadcrumb } from "../ui/Breadcrumb";
import { Button } from "../ui/Button";
import { DocPips } from "../ui/DocPips";
import { FlagChip } from "../ui/FlagChip";
import { IconButton } from "../ui/IconButton";
import { StatusChip } from "../ui/StatusChip";
import { TypeChip } from "../ui/TypeChip";
import { prView } from "./pr";

const DOCS = ["requirements", "design", "tasks"] as const;

export const terminal = (v: ItemView) => v.status === "done" || v.status === "abandoned";

/** Draft keeps one gesture open so the header knows whether Planned is allowed (moves come only from `move/flow`). */
function useDraftGesture(v: ItemView, on: boolean): Gesture | null {
  const [g, setG] = useState<Gesture | null>(null);
  const [, tick] = useState(0);
  useEffect(() => {
    if (!on) return;
    const x = beginMove(v.id, "draft");
    const off = x.sub(() => tick((n) => n + 1));
    setG(x);
    return () => {
      off();
      x.close();
      setG(null);
    };
  }, [v.id, on]);
  return g;
}

type Open = { g: Gesture; anchor?: HTMLElement; keep: boolean };
export type HeaderAction = "planned" | "move" | "pr";

export function actionsFor(v: ItemView, canMove: boolean, plannedAllowed: boolean): HeaderAction[] {
  const move = canMove && !terminal(v);
  const out: HeaderAction[] = [];
  if (move && v.status === "draft" && plannedAllowed) out.push("planned");
  if (move && v.status !== "draft") out.push("move");
  if (prView(v)?.prUrl) out.push("pr");
  return out;
}

export function Header({
  view: v,
  mobile,
  canMove,
  system,
  now,
}: {
  view: ItemView;
  mobile: boolean;
  canMove: boolean;
  system: SystemStatus | null;
  now: number;
}) {
  const move = canMove && !terminal(v);
  const draft = useDraftGesture(v, move && v.status === "draft");
  const planned = draft?.targets?.find((t) => t.to === "planned");
  const [open, setOpen] = useState<Open | null>(null);
  const [failed, setFailed] = useState<{ g: Gesture; report: PreconditionReport } | null>(null);
  const [slot, setSlot] = useState<HTMLElement | null>(null);
  useEffect(() => setSlot(document.getElementById(HEADER_SLOT)), []);

  const moveTo = (e: MouseEvent) =>
    setOpen({
      g: beginMove(v.id, v.status),
      anchor: e.currentTarget as HTMLElement,
      keep: false,
    });
  const toPlanned = async (e: MouseEvent) => {
    if (!draft || planned?.kind !== "allowed") return;
    if (dialogFor("planned", planned.needs) !== "none") {
      setOpen({ g: draft, anchor: e.currentTarget as HTMLElement, keep: true });
      return;
    }
    const r = await choose(draft, "planned");
    if (r) setFailed({ g: draft, report: r.failed });
  };
  const close = () => {
    if (open && !open.keep) open.g.close();
    setOpen(null);
  };

  const size = mobile ? "touch" : "sm";
  const pr = prView(v);
  const has = actionsFor(v, canMove, planned?.kind === "allowed");
  const actions = [
    has.includes("planned") && (
      <Button key="planned" variant="primary" size={size} onClick={toPlanned}>
        Move to Planned
      </Button>
    ),
    has.includes("move") && (
      <Button key="move" variant="secondary" size={size} onClick={moveTo}>
        Move to…
      </Button>
    ),
    has.includes("pr") && pr?.prUrl && (
      <a
        key="pr"
        class={`px-btn px-btn--secondary px-btn--${size}`}
        href={pr.prUrl}
        target="_blank"
        rel="noopener noreferrer"
      >
        Open PR
      </a>
    ),
  ].filter(Boolean);
  const flags = sortedFlags({ ...v, gates: null, error: null });

  return (
    <div class="px-ihead">
      {!mobile && (
        <Breadcrumb
          items={[
            { label: "Board", href: "/board" },
            {
              label: projectLabel(v.project, system),
              href: `/project?p=${encodeURIComponent(v.project)}`,
            },
            { label: v.id },
          ]}
        />
      )}
      <div class="px-ihead__row">
        <div class="px-ihead__title">
          <div class="px-ihead__meta">
            <TypeChip type={v.type} label={typeLabel(v.type)} />
            <span class="px-ihead__id">{v.id}</span>
            <StatusChip status={v.status} label={statusLabel(v.status)} />
            {v.type === "spec" && v.docs && (
              <DocPips
                gates={v.docs.map((d) => d.gate) as [DocGate, DocGate, DocGate]}
                label={v.docs.map((d, i) => `${docLabel(DOCS[i])} ${gateLabel(d.gate)}`).join(", ")}
              />
            )}
            {flags.map((f) => (
              <FlagChip
                key={f.kind}
                kind={f.kind}
                label={flagLabel(f.kind)}
                age={age(f.raisedAt, now)}
              />
            ))}
          </div>
          <h1 class="px-ihead__h1" tabindex={-1}>
            {v.title}
          </h1>
        </div>
        {actions.length > 0 && <div class="px-ihead__actions">{actions}</div>}
      </div>
      {mobile &&
        move &&
        slot &&
        createPortal(
          <IconButton
            icon="more"
            label="More"
            size="touch"
            onClick={() => setOpen({ g: beginMove(v.id, v.status), keep: false })}
          />,
          slot,
        )}
      {open && <MoveTo gesture={open.g} anchor={open.anchor} mobile={mobile} onDone={close} />}
      {failed && (
        <FailedDialog
          id={v.id}
          to="planned"
          report={failed.report}
          item={failed.g.item}
          onClose={() => setFailed(null)}
        />
      )}
    </div>
  );
}
