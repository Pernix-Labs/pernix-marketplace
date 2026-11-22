import type { ButtonHTMLAttributes } from "preact";

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
export type ButtonSize = "md" | "sm" | "touch";

export type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: ButtonVariant;
  size?: ButtonSize;
};

export function Button({
  variant = "secondary",
  size = "md",
  type = "button",
  class: cls,
  ...rest
}: ButtonProps) {
  return (
    <button
      type={type}
      class={`px-btn px-btn--${variant} px-btn--${size}${cls ? ` ${cls}` : ""}`}
      {...rest}
    />
  );
}
