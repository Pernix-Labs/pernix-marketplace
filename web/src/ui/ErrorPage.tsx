import type { ComponentChildren } from "preact";
import { Icon } from "./Icon";

export function ErrorPage({
  title,
  children,
  command,
  action,
  footnote,
  size = "desktop",
}: {
  title: string;
  children?: ComponentChildren;
  command?: string;
  action?: ComponentChildren;
  footnote?: ComponentChildren;
  size?: "desktop" | "mobile";
}) {
  return (
    <div class={`px-error px-error--${size}`}>
      <span class="px-error__icon">
        <Icon name="alert" />
      </span>
      <h2 class="px-empty__title">{title}</h2>
      {children && <p class="px-empty__body">{children}</p>}
      {command && <code class="px-error__cmd">{command}</code>}
      {action && <div class="px-empty__action">{action}</div>}
      {footnote && (
        <p class="px-error__foot" aria-live="off">
          {footnote}
        </p>
      )}
    </div>
  );
}
