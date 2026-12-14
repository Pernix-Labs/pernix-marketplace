import type { ComponentChildren, PartialInputHTMLAttributes } from "preact";
import { useId } from "preact/hooks";
import { Icon } from "./Icon";

export type FieldText = {
  label: string;
  helper?: ComponentChildren;
  error?: ComponentChildren;
};

export function FieldShell({
  id,
  label,
  helper,
  error,
  size,
  disabled,
  readOnly,
  area,
  children,
}: FieldText & {
  id: string;
  size: string;
  disabled?: boolean;
  readOnly?: boolean;
  area?: boolean;
  children: ComponentChildren;
}) {
  const state = error
    ? " px-field--error"
    : disabled
      ? " px-field--disabled"
      : readOnly
        ? " px-field--readonly"
        : "";
  return (
    <div class={`px-field px-field--${size}${area ? " px-field--area" : ""}${state}`}>
      <label class="px-field__label" for={id}>
        {label}
      </label>
      <div class="px-field__box">
        {children}
        {readOnly && <Icon name="lock" />}
      </div>
      <div class="px-field__helper" id={`${id}-help`}>
        {error ?? helper}
      </div>
    </div>
  );
}

export const helpAttrs = (id: string, { helper, error }: FieldText) => ({
  id,
  "aria-invalid": error ? true : undefined,
  "aria-describedby": (error ?? helper) ? `${id}-help` : undefined,
});

export type TextFieldProps = FieldText &
  Omit<PartialInputHTMLAttributes<HTMLInputElement>, "id" | "size" | "role" | "type"> & {
    size?: "md" | "touch";
  };

export function TextField({ label, helper, error, size = "md", ...rest }: TextFieldProps) {
  const id = useId();
  const t = { label, helper, error };
  return (
    <FieldShell id={id} {...t} size={size} disabled={!!rest.disabled} readOnly={!!rest.readOnly}>
      <input class="px-field__input" {...helpAttrs(id, t)} {...rest} />
    </FieldShell>
  );
}
