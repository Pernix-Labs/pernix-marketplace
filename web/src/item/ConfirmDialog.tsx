import type { ComponentChildren } from "preact";
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import { useLive } from "../live";
import type { Seg } from "../text/labels";
import { RECONNECT } from "../threads/title";
import { Button } from "../ui/Button";
import type { DialogSize } from "../ui/Dialog";
import { useMobile } from "../ui/media";
import { Overlay } from "../ui/Overlay";
import { Segs } from "../ui/TermLink";
import { Textarea } from "../ui/Textarea";

export type ConfirmProps = {
  title: string;
  body: ComponentChildren;
  /** Dialog width; `sm` when the caller does not pass one. */
  size?: DialogSize;
  confirm: string;
  busyLabel: string;
  tone: "primary" | "danger";
  reason?: { label: string; helper: string };
  /** Keeps Confirm disabled until the caller's own field is filled. */
  blocked?: boolean;
  /** Local-only: nothing is sent, so being offline neither disables Confirm nor shows the hint. */
  local?: boolean;
  /** Ghost button first in the footer, off while busy or not connected. */
  also?: { label: string; onClick(): void };
  children?: ComponentChildren;
  busy: boolean;
  error: Seg[] | null;
  onConfirm(reason?: string): void;
  onClose(): void;
};

export function initialFocus(root: ParentNode | null): void {
  (
    root?.querySelector<HTMLElement>("textarea") ??
    root?.querySelector<HTMLElement>(".px-confirm__cancel")
  )?.focus();
}

export function Confirm(p: ConfirmProps) {
  const { writable } = useLive();
  const mobile = useMobile();
  const size = mobile ? "touch" : "md";
  const [reason, setReason] = useState("");
  const box = useRef<HTMLDivElement>(null);
  const go = useRef<HTMLButtonElement>(null);
  // Runs after the modal's own focus (child layout effects first), so this one wins.
  useLayoutEffect(() => initialFocus(box.current?.closest('[role="dialog"]') ?? null), []);
  const ready =
    !p.busy && !p.blocked && (writable || p.local) && (!p.reason || reason.trim() !== "");
  return (
    <Overlay
      size={p.size ?? "sm"}
      title={p.title}
      summary={p.body}
      onClose={p.onClose}
      footer={[
        ...(p.also
          ? [
              <Button
                key="a"
                class="px-confirm__also"
                variant="ghost"
                size={size}
                disabled={p.busy || !(writable || p.local)}
                onClick={p.also.onClick}
              >
                {p.also.label}
              </Button>,
            ]
          : []),
        <Button key="c" class="px-confirm__cancel" size={size} onClick={p.onClose}>
          Cancel
        </Button>,
        <Button
          key="p"
          ref={go}
          variant={p.tone}
          size={size}
          disabled={!ready}
          aria-busy={p.busy || undefined}
          onClick={() => p.onConfirm(p.reason ? reason : undefined)}
        >
          {p.busy ? p.busyLabel : p.confirm}
        </Button>,
      ]}
    >
      <div ref={box} class="px-confirm">
        {p.children}
        {p.reason && (
          <Textarea
            label={p.reason.label}
            helper={p.reason.helper}
            error={p.error ? <Segs segs={p.error} /> : undefined}
            size={size}
            required
            submit={go}
            value={reason}
            onInput={(e) => setReason(e.currentTarget.value)}
          />
        )}
        {!p.reason && p.error && (
          <p class="px-confirm__error" role="alert">
            <Segs segs={p.error} />
          </p>
        )}
        {!writable && !p.local && <p class="px-confirm__hint">{RECONNECT}</p>}
      </div>
    </Overlay>
  );
}
