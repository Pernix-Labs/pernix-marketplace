import type { ComponentChildren } from "preact";
import { Icon } from "./Icon";
import type { IconName } from "./icons";

export function EmptyState({
  icon,
  title,
  children,
  action,
  size = "page",
}: {
  icon?: IconName;
  title: string;
  children?: ComponentChildren;
  action?: ComponentChildren;
  size?: "page" | "mobile";
}) {
  return (
    <div class={`px-empty px-empty--${size}`}>
      {icon && (
        <span class="px-empty__icon">
          <Icon name={icon} />
        </span>
      )}
      <h2 class="px-empty__title">{title}</h2>
      {children && <p class="px-empty__body">{children}</p>}
      {action && <div class="px-empty__action">{action}</div>}
    </div>
  );
}
