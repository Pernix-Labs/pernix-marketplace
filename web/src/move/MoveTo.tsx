import "./move.css";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { Needs, PreconditionReport, Status } from "../api";
import { STATUSES } from "../board/order";
import { useBoard } from "../live";
import { statusLabel, typeLabel } from "../text/labels";
import { BottomSheet } from "../ui/BottomSheet";
import { Icon } from "../ui/Icon";
import { Skeleton } from "../ui/Skeleton";
import { FailedDialog, InputDialog, type InputKind } from "./dialogs";
import { choose, type Gesture } from "./flow";
import { dialogFor, type MoveInput } from "./needs";

export type Row =
  | { to: Status; name: string; text: string; state: "allowed"; needs: Needs }
  | { to: Status; name: string; text: string; state: "rejected" | "current" };

/** Rows in status order; `null` while the moves read is in flight. */
export function moveRows(g: Pick<Gesture, "from" | "targets">): Row[] | null {
  const ts = g.targets;
  if (!ts) return null;
  return STATUSES.flatMap((to): Row[] => {
    const name = statusLabel(to);
    if (to === g.from) return [{ to, name, text: "", state: "current" }];
    const t = ts.find((x) => x.to === to);
    if (!t) return [];
    return t.kind === "allowed"
      ? [{ to, name, text: t.hint, state: "allowed", needs: t.needs }]
      : [{ to, name, text: t.text, state: "rejected" }];
  });
}

type Step =
  | { kind: "pick" }
  | { kind: "sending" }
  | { kind: InputKind; to: Status; needs: Needs }
  | { kind: "failed"; to: Status; report: PreconditionReport };

export function MoveTo({
  gesture: g,
  anchor,
  mobile,
  onDone,
}: {
  gesture: Gesture;
  anchor?: HTMLElement;
  mobile: boolean;
  onDone(): void;
}) {
  const [, tick] = useState(0);
  const [step, setStep] = useState<Step>({ kind: "pick" });
  const type = useBoard()?.entries.find((e) => e.id === g.id)?.type;
  const done = useRef(onDone);
  done.current = onDone;

  const seen = g.targets;
  // Layout effect: a moves read resolving between render and a passive effect would be missed.
  useLayoutEffect(() => {
    const off = g.sub(() => tick((n) => n + 1));
    if (g.targets !== seen || g.failed) tick((n) => n + 1);
    return off;
  }, [g]);
  useEffect(() => {
    if (g.failed) done.current();
  });

  const run = async (to: Status, input?: MoveInput) => {
    setStep({ kind: "sending" });
    const r = await choose(g, to, input);
    if (r) setStep({ kind: "failed", to, report: r.failed });
    else done.current();
  };
  const pick = (row: Row) => {
    if (row.state !== "allowed") return;
    const kind = dialogFor(row.to, row.needs);
    if (kind === "none") void run(row.to);
    else setStep({ kind, to: row.to, needs: row.needs });
  };

  if (step.kind === "sending") return null;
  if (step.kind === "failed")
    return (
      <FailedDialog id={g.id} to={step.to} report={step.report} item={g.item} onClose={onDone} />
    );
  if (step.kind !== "pick")
    return (
      <InputDialog
        kind={step.kind}
        id={g.id}
        to={step.to}
        needs={step.needs}
        item={g.item}
        onConfirm={(input) => void run(step.to, input)}
        onClose={onDone}
      />
    );

  const rows = moveRows(g);
  if (mobile)
    return (
      <BottomSheet title="Move to…" onClose={onDone}>
        <p class="px-mv-sub">
          {[g.id, type && typeLabel(type), statusLabel(g.from)].filter(Boolean).join(" · ")}
        </p>
        <MoveList rows={rows} touch onPick={pick} onClose={onDone} />
      </BottomSheet>
    );
  return <MoveMenu anchor={anchor} rows={rows} onPick={pick} onClose={onDone} />;
}

function MoveMenu({
  anchor,
  ...list
}: {
  anchor?: HTMLElement;
  rows: Row[] | null;
  onPick: (r: Row) => void;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const close = useRef(list.onClose);
  close.current = list.onClose;

  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return;
    if (anchor) {
      const a = anchor.getBoundingClientRect();
      const top =
        a.bottom + 4 + root.offsetHeight > innerHeight
          ? a.top - root.offsetHeight - 4
          : a.bottom + 4;
      root.style.top = `${Math.max(8, top)}px`;
      root.style.left = `${Math.max(8, Math.min(a.left, innerWidth - root.offsetWidth - 8))}px`;
    }
  });
  // Layout effect: runs before MoveList's passive effect moves focus into the menu (R8.4).
  useLayoutEffect(() => {
    const back = document.activeElement as HTMLElement | null;
    const outside = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node)) close.current();
    };
    document.addEventListener("pointerdown", outside);
    return () => {
      document.removeEventListener("pointerdown", outside);
      if (back?.isConnected) back.focus();
    };
  }, []);

  return (
    <div ref={ref} class="px-mv-menu">
      <MoveList {...list} />
    </div>
  );
}

function MoveList({
  rows,
  touch,
  onPick,
  onClose,
}: {
  rows: Row[] | null;
  touch?: boolean;
  onPick: (r: Row) => void;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const filled = rows !== null;
  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    (
      root.querySelector<HTMLElement>('[data-state="allowed"]') ??
      root.querySelector<HTMLElement>('[role^="menuitem"]') ??
      root
    ).focus();
  }, [filled]);

  const onKeyDown = (e: KeyboardEvent) => {
    const items = [...(ref.current?.querySelectorAll<HTMLElement>('[role^="menuitem"]') ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    const go = (i: number) => {
      e.preventDefault();
      items[(i + items.length) % items.length]?.focus();
    };
    if (e.key === "ArrowDown") go(at + 1);
    else if (e.key === "ArrowUp") go(at - 1);
    else if (e.key === "Home") go(0);
    else if (e.key === "End") go(items.length - 1);
    else if (e.key === "Escape" && !touch) {
      e.preventDefault();
      onClose();
    }
  };

  return (
    <div
      ref={ref}
      class={`px-mv-list${touch ? " px-mv-list--touch" : ""}`}
      role="menu"
      aria-label="Move to"
      aria-busy={!filled}
      tabIndex={-1}
      onKeyDown={onKeyDown}
    >
      {rows === null
        ? [0, 1, 2].map((i) => (
            <div key={i} class="px-mv-row px-mv-row--skel" aria-hidden="true">
              <Skeleton />
            </div>
          ))
        : rows.map((r) => (
            <button
              key={r.to}
              type="button"
              tabIndex={-1}
              class="px-mv-row"
              data-state={r.state}
              role="menuitemradio"
              aria-checked={r.state === "current"}
              aria-disabled={r.state === "allowed" ? undefined : true}
              onClick={() => onPick(r)}
            >
              <span class={`px-mv-dot px-mv-dot--${r.to}`} />
              <span class="px-mv-row__text">
                <span class="px-mv-row__name">{r.name}</span>
                {r.text && <span class="px-mv-row__hint">{r.text}</span>}
              </span>
              {r.state === "rejected" && <Icon name="lock" />}
              {r.state === "current" && <Icon name="check" />}
              {r.state === "allowed" && touch && <Icon name="chevron-right" />}
            </button>
          ))}
    </div>
  );
}
