import { createPortal } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type {
  DocGate,
  EventView,
  ItemView,
  PreconditionReport,
  Status,
  SystemStatus,
} from "../api";
import { sortedFlags } from "../board/Card";
import { FailedDialog } from "../move/dialogs";
import { beginMove, choose, current, type Gesture, targetsOf } from "../move/flow";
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

type Open = { g: Gesture; anchor?: HTMLElement; to?: Status };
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
  set,
  fresh,
}: {
  view: ItemView;
  mobile: boolean;
  canMove: boolean;
  system: SystemStatus | null;
  now: number;
  /** `useItem().set`: a 200's `Applied.itemView` replaces the view without a second read. */
  set(v: ItemView, events: EventView[]): void;
  fresh(): Promise<ItemView | null>;
}) {
  const move = canMove && !terminal(v);
  const planned =
    move && v.status === "draft" ? targetsOf(v).find((t) => t.to === "planned") : undefined;
  const [open, setOpen] = useState<Open | null>(null);
  const [failed, setFailed] = useState<{ g: Gesture; report: PreconditionReport } | null>(null);
  const [slot, setSlot] = useState<HTMLElement | null>(null);
  useEffect(() => setSlot(document.getElementById(HEADER_SLOT)), []);

  const seeded = () => beginMove(v.id, v.status, { item: v, onApplied: set, fresh });
  const openRef = useRef(open);
  openRef.current = open;
  // A new view while Move to is open replaces its gesture, so targets follow the one item read.
  useEffect(() => {
    const o = openRef.current;
    if (!o) return;
    o.g.close();
    setOpen({ ...o, g: seeded() });
  }, [v]);
  useEffect(() => () => openRef.current?.g.close(), []);
  useEffect(() => {
    if (canMove) return;
    openRef.current?.g.close();
    setOpen(null);
  }, [canMove]);

  const moveTo = (e: MouseEvent) =>
    setOpen({ g: seeded(), anchor: e.currentTarget as HTMLElement });
  const toPlanned = async (e: MouseEvent) => {
    if (planned?.kind !== "allowed") return;
    const anchor = e.currentTarget as HTMLElement;
    const g = seeded();
    await current(g);
    const t = g.targets?.find((x) => x.to === "planned");
    if (t?.kind !== "allowed") return g.close();
    if (dialogFor("planned", t.needs, t.hold) !== "none") {
      setOpen({ g, anchor, to: "planned" });
      return;
    }
    const r = await choose(g, "planned");
    g.close();
    if (r) setFailed({ g, report: r.failed });
  };
  const close = () => {
    open?.g.close();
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
            onClick={() => setOpen({ g: seeded() })}
          />,
          slot,
        )}
      {open && (
        <MoveTo gesture={open.g} to={open.to} anchor={open.anchor} mobile={mobile} onDone={close} />
      )}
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
