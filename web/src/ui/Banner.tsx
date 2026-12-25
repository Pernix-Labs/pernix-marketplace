import type { ComponentChildren } from "preact";
import { Icon } from "./Icon";
import type { IconName } from "./icons";

export type BannerTone = "info" | "warning" | "error" | "success" | "sealed";

const ICON: Record<BannerTone, IconName> = {
  info: "info",
  warning: "alert",
  error: "alert",
  success: "check",
  sealed: "seal",
};

export function Banner({
  tone,
  title,
  children,
  action,
  iconAction,
  size = "desktop",
  role,
}: {
  tone: BannerTone;
  title: ComponentChildren;
  children?: ComponentChildren;
  action?: ComponentChildren;
  /** Icon-only action at the right at every size; the text wraps beside it. */
  iconAction?: ComponentChildren;
  size?: "desktop" | "mobile";
  role?: "alert" | "status";
}) {
  return (
    <div class={`px-banner px-banner--${tone} px-banner--${size}`} role={role}>
      <span class="px-banner__icon">
        <Icon name={ICON[tone]} />
      </span>
      <div class="px-banner__text">
        <p class="px-banner__title">{title}</p>
        {children && <p class="px-banner__body">{children}</p>}
        {size === "mobile" && action && <div class="px-banner__action">{action}</div>}
      </div>
      {size === "desktop" && action}
      {iconAction && <div class="px-banner__icon-action">{iconAction}</div>}
    </div>
  );
}
