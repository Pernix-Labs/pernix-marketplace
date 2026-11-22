import type { ComponentChildren } from "preact";
import { Icon } from "./Icon";
import type { IconName } from "./icons";

export type ToastTone = "success" | "error" | "info";

const ICON: Record<ToastTone, IconName> = { success: "check", error: "alert", info: "info" };

export function Toast({
  tone,
  children,
  action,
}: {
  tone: ToastTone;
  children: ComponentChildren;
  action?: ComponentChildren;
}) {
  return (
    <div class={`px-toast px-toast--${tone}`}>
      <span class="px-toast__icon">
        <Icon name={ICON[tone]} />
      </span>
      <span class="px-toast__msg">{children}</span>
      {action}
    </div>
  );
}

export function ToastHost({ children }: { children?: ComponentChildren }) {
  return (
    <div class="px-toasts" role="status" aria-live="polite">
      {children}
    </div>
  );
}
