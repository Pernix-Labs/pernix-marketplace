import type { ButtonHTMLAttributes } from "preact";
import { Icon } from "./Icon";
import type { IconName } from "./icons";

export type IconButtonProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children"> & {
  icon: IconName;
  /** Accessible name and tooltip; required because the button has no visible text (R10.7). */
  label: string;
  variant?: "ghost" | "secondary";
  size?: "md" | "sm" | "touch";
  /** Busy: stays focusable and named, ignores activation, and shows the busy ring in place of the icon (R9.7). */
  busy?: boolean;
};

const ignore = (e: Event) => e.preventDefault();

export function IconButton({
  icon,
  label,
  variant = "ghost",
  size = "md",
  type = "button",
  busy,
  class: cls,
  onClick,
  ...rest
}: IconButtonProps) {
  return (
    <button
      type={type}
      aria-label={label}
      title={label}
      aria-disabled={busy ? "true" : undefined}
      aria-busy={busy ? "true" : undefined}
      class={`px-iconbtn px-iconbtn--${variant} px-iconbtn--${size}${cls ? ` ${cls}` : ""}`}
      onClick={busy ? ignore : onClick}
      {...rest}
    >
      {busy ? <span class="px-edit__spin" aria-hidden="true" /> : <Icon name={icon} />}
    </button>
  );
}
