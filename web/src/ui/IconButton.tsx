import type { ButtonHTMLAttributes } from "preact";
import { Icon } from "./Icon";
import type { IconName } from "./icons";

export type IconButtonProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children"> & {
  icon: IconName;
  /** Accessible name and tooltip; required because the button has no visible text (R10.7). */
  label: string;
  variant?: "ghost" | "secondary";
  size?: "md" | "sm" | "touch";
};

export function IconButton({
  icon,
  label,
  variant = "ghost",
  size = "md",
  type = "button",
  class: cls,
  ...rest
}: IconButtonProps) {
  return (
    <button
      type={type}
      aria-label={label}
      title={label}
      class={`px-iconbtn px-iconbtn--${variant} px-iconbtn--${size}${cls ? ` ${cls}` : ""}`}
      {...rest}
    >
      <Icon name={icon} />
    </button>
  );
}
