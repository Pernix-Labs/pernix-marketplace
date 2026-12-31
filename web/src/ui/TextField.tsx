import type { ComponentChildren, PartialInputHTMLAttributes } from "preact";
import { useId } from "preact/hooks";
import { Icon } from "./Icon";

/** Short text in the label line; `full` is what a screen reader hears at the field. */
export type Mark = { short: string; full: string };

export type FieldText = {
  label: string;
  helper?: ComponentChildren;
  error?: ComponentChildren;
  mark?: Mark;
};

export function FieldShell({
  id,
  label,
  helper,
  error,
  mark,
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
      {mark ? (
        <div class="px-field__head">
          <label class="px-field__label" for={id}>
            {label}
          </label>
          <span class="px-field__mark" aria-hidden="true">
            {mark.short}
          </span>
          <span id={`${id}-mark`} class="px-sr-only">
            {mark.full}
          </span>
        </div>
      ) : (
        <label class="px-field__label" for={id}>
          {label}
        </label>
      )}
      {/* Keyed: the label line changes its tag with a mark, the input must stay the same element. */}
      <div key="box" class="px-field__box">
        {children}
        {readOnly && <Icon name="lock" />}
      </div>
      <div class="px-field__helper" id={`${id}-help`}>
        {error ?? helper}
      </div>
    </div>
  );
}

export const helpAttrs = (id: string, { helper, error, mark }: FieldText) => {
  const described = [mark && `${id}-mark`, (error ?? helper) && `${id}-help`].filter(Boolean);
  return {
    id,
    "aria-invalid": error ? true : undefined,
    "aria-describedby": described.length ? described.join(" ") : undefined,
  };
};

export type TextFieldProps = FieldText &
  Omit<PartialInputHTMLAttributes<HTMLInputElement>, "id" | "size" | "role" | "type"> & {
    size?: "md" | "touch";
  };

export function TextField({ label, helper, error, mark, size = "md", ...rest }: TextFieldProps) {
  const id = useId();
  const t = { label, helper, error, mark };
  return (
    <FieldShell id={id} {...t} size={size} disabled={!!rest.disabled} readOnly={!!rest.readOnly}>
      <input class="px-field__input" {...helpAttrs(id, t)} {...rest} />
    </FieldShell>
  );
}
