import type { TextareaHTMLAttributes } from "preact";
import { useId } from "preact/hooks";
import { FieldShell, type FieldText, helpAttrs } from "./TextField";

export type TextareaProps = FieldText &
  Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, "id" | "size"> & {
    size?: "md" | "touch" | "tall" | "touch-tall";
  };

export function Textarea({ label, helper, error, size = "md", ...rest }: TextareaProps) {
  const id = useId();
  const t = { label, helper, error };
  return (
    <FieldShell
      id={id}
      {...t}
      size={size}
      area
      disabled={!!rest.disabled}
      readOnly={!!rest.readOnly}
    >
      <textarea class="px-field__input" {...helpAttrs(id, t)} {...rest} />
    </FieldShell>
  );
}
