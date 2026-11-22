import type { ComponentChildren } from "preact";
import { Icon } from "./Icon";
import type { IconName } from "./icons";

export type BannerTone = "info" | "warning" | "error" | "success";

const ICON: Record<BannerTone, IconName> = {
  info: "info",
  warning: "alert",
  error: "alert",
  success: "check",
};

export function Banner({
  tone,
  title,
  children,
  action,
  size = "desktop",
  role,
}: {
  tone: BannerTone;
  title: string;
  children?: ComponentChildren;
  action?: ComponentChildren;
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
      </div>
      {size === "desktop" && action}
    </div>
  );
}
