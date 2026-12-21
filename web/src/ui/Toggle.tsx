import type { Ref } from "preact";
import { useId } from "preact/hooks";
import "./toggle.css";

export function Switch({
  btn,
  labelledBy,
  describedBy,
  checked,
  disabled,
  invalid,
  readOnly,
  size = "md",
  onChange,
}: {
  btn?: Ref<HTMLButtonElement>;
  labelledBy?: string;
  describedBy?: string;
  checked: boolean;
  disabled?: boolean;
  invalid?: boolean;
  readOnly?: boolean;
  size?: "md" | "touch";
  onChange: (checked: boolean) => void;
}) {
  return (
    <button
      ref={btn}
      type="button"
      role="switch"
      class={`px-toggle px-toggle--${size}`}
      aria-checked={checked}
      aria-labelledby={labelledBy}
      aria-describedby={describedBy}
      disabled={disabled}
      aria-invalid={invalid || undefined}
      aria-readonly={readOnly || undefined}
      onClick={() => readOnly || onChange(!checked)}
    />
  );
}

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
      <Switch
        labelledBy={id}
        describedBy={description && `${id}-d`}
        checked={checked}
        disabled={disabled}
        invalid={invalid}
        readOnly={readOnly}
        size={size}
        onChange={onChange}
      />
    </div>
  );
}
