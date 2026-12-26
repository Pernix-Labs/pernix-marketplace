import type { JSX } from "preact";
import { useEffect, useId, useRef, useState } from "preact/hooks";
import { leave, type NavOpts, setLeaveGuard } from "../router";
import { Button } from "./Button";
import { useMobile } from "./media";
import { Overlay } from "./Overlay";

const DISCARD_TITLE = "Discard changes?";
const DISCARD_BODY = "Your changes to this item are not saved.";
const KEEP_EDITING = "Keep editing";
const DISCARD = "Discard";

export function arm(
  open: (to: string, opts?: NavOpts) => void,
  stay?: (to: string) => boolean,
): () => void {
  const unload = (e: Event) => e.preventDefault();
  setLeaveGuard((to, opts) => {
    if (stay?.(to)) return true;
    open(to, opts);
    return false;
  });
  addEventListener("beforeunload", unload);
  return () => {
    setLeaveGuard(null);
    removeEventListener("beforeunload", unload);
  };
}

/** R10: while `dirty`, leaving opens the Discard dialog; while `busy` it is refused. `clear()` disarms before a success navigation. `stay(to)` lets in-page moves pass. `drop()` runs on Discard for state that outlives the page. */
export function useLeaveGuard(
  dirty: boolean,
  busy = false,
  stay?: (to: string) => boolean,
  drop?: () => void,
  body?: string,
): { clear(): void; dialog: JSX.Element | null } {
  const [target, setTarget] = useState<{ to: string; opts?: NavOpts } | null>(null);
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
      (to, opts) => hold.current || setTarget({ to, opts }),
      (to) => keep.current?.(to) ?? false,
    );
    return clear;
  }, [dirty]);
  const dialog =
    target === null ? null : (
      <Discard
        body={body}
        onKeep={() => setTarget(null)}
        onDiscard={() => {
          setTarget(null);
          // Disarmed first: a Back finished in history comes through popstate, which asks the guard.
          clear();
          drop?.();
          if (target.opts) leave(target.to, target.opts);
          else leave(target.to);
        }}
      />
    );
  return { clear, dialog };
}

export function Discard({
  onKeep,
  onDiscard,
  body = DISCARD_BODY,
}: {
  onKeep: () => void;
  onDiscard: () => void;
  body?: string;
}) {
  const size = useMobile() ? "touch" : "md";
  const keep = useId();
  // Runs after the modal's own initial focus (child effects first), so Keep editing wins.
  useEffect(() => document.getElementById(keep)?.focus(), []);
  return (
    <Overlay
      title={DISCARD_TITLE}
      summary={body}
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
