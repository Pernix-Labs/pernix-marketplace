import type { RefObject, TextareaHTMLAttributes } from "preact";
import { useId, useRef } from "preact/hooks";
import { submitKey, useGrow } from "./media";
import { FieldShell, type FieldText, helpAttrs } from "./TextField";

export type TextareaProps = FieldText &
  Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, "id" | "size"> & {
    size?: "md" | "touch" | "tall" | "touch-tall";
    submit?: RefObject<HTMLButtonElement | null>;
  };

export function Textarea({
  label,
  helper,
  error,
  mark,
  size = "md",
  submit,
  ...rest
}: TextareaProps) {
  const id = useId();
  const ta = useRef<HTMLTextAreaElement>(null);
  useGrow(ta);
  const t = { label, helper, error, mark };
  return (
    <FieldShell
      id={id}
      {...t}
      size={size}
      area
      disabled={!!rest.disabled}
      readOnly={!!rest.readOnly}
    >
      <textarea
        ref={ta}
        class="px-field__input"
        onKeyDown={(e) => submitKey(e, submit)}
        {...helpAttrs(id, t)}
        {...rest}
      />
    </FieldShell>
  );
}
