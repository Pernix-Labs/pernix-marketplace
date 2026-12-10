import type { JSX } from "preact";
import { useEffect, useId, useRef, useState } from "preact/hooks";
import { leave, setLeaveGuard } from "../router";
import { Button } from "./Button";
import { useMobile } from "./media";
import { Overlay } from "./Overlay";

const DISCARD_TITLE = "Discard changes?";
const DISCARD_BODY = "Your changes to this item are not saved.";
const KEEP_EDITING = "Keep editing";
const DISCARD = "Discard";

export function arm(open: (to: string) => void, stay?: (to: string) => boolean): () => void {
  const unload = (e: Event) => e.preventDefault();
  setLeaveGuard((to) => {
    if (stay?.(to)) return true;
    open(to);
    return false;
  });
  addEventListener("beforeunload", unload);
  return () => {
    setLeaveGuard(null);
    removeEventListener("beforeunload", unload);
  };
}

/** R10: while `dirty`, leaving opens the Discard dialog; while `busy` it is refused. `clear()` disarms before a success navigation. `stay(to)` lets in-page moves pass. */
export function useLeaveGuard(
  dirty: boolean,
  busy = false,
  stay?: (to: string) => boolean,
): { clear(): void; dialog: JSX.Element | null } {
  const [target, setTarget] = useState<string | null>(null);
  const off = useRef<(() => void) | null>(null);
  const hold = useRef(busy);
  hold.current = busy;
  const keep = useRef(stay);
  keep.current = stay;
  const clear = () => {
    off.current?.();
    off.current = null;
  };
  useEffect(() => {
    if (!dirty) return;
    off.current = arm(
      (to) => hold.current || setTarget(to),
      (to) => keep.current?.(to) ?? false,
    );
    return clear;
  }, [dirty]);
  const dialog =
    target === null ? null : (
      <Discard
        onKeep={() => setTarget(null)}
        onDiscard={() => {
          setTarget(null);
          // Disarmed first: a Back finished in history comes through popstate, which asks the guard.
          clear();
          leave(target);
        }}
      />
    );
  return { clear, dialog };
}

export function Discard({ onKeep, onDiscard }: { onKeep: () => void; onDiscard: () => void }) {
  const size = useMobile() ? "touch" : "md";
  const keep = useId();
  // Runs after the modal's own initial focus (child effects first), so Keep editing wins.
  useEffect(() => document.getElementById(keep)?.focus(), []);
  return (
    <Overlay
      title={DISCARD_TITLE}
      summary={DISCARD_BODY}
      onClose={onKeep}
      footer={[
        <Button key="k" id={keep} size={size} onClick={onKeep}>
          {KEEP_EDITING}
        </Button>,
        <Button key="d" variant="danger" size={size} onClick={onDiscard}>
          {DISCARD}
        </Button>,
      ]}
    />
  );
}
