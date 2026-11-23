import { useId } from "preact/hooks";
import "./controls.css";

export function Toggle({
  label,
  description,
  checked,
  disabled,
  invalid,
  readOnly,
  size = "md",
  onChange,
}: {
  label: string;
  description?: string;
  checked: boolean;
  disabled?: boolean;
  invalid?: boolean;
  readOnly?: boolean;
  size?: "md" | "touch";
  onChange: (checked: boolean) => void;
}) {
  const id = useId();
  return (
    <div class="px-toggle-row">
      <div class="px-toggle-row__text">
        <span id={id} class="px-toggle-row__label">
          {label}
        </span>
        {description && (
          <span id={`${id}-d`} class="px-toggle-row__desc">
            {description}
          </span>
        )}
      </div>
      <button
        type="button"
        role="switch"
        class={`px-toggle px-toggle--${size}`}
        aria-checked={checked}
        aria-labelledby={id}
        aria-describedby={description && `${id}-d`}
        disabled={disabled}
        aria-invalid={invalid || undefined}
        aria-readonly={readOnly || undefined}
        onClick={() => readOnly || onChange(!checked)}
      />
    </div>
  );
}
