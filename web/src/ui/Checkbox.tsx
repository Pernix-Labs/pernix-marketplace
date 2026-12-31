import type { ComponentChildren } from "preact";
import { Icon } from "./Icon";

export function Checkbox({
  label,
  checked,
  disabled,
  onChange,
}: {
  label: ComponentChildren;
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <label class="px-check">
      <input
        type="checkbox"
        class="px-sr-only"
        checked={checked}
        disabled={disabled}
        onChange={(e) => onChange(e.currentTarget.checked)}
      />
      <span class="px-check__box" aria-hidden="true">
        <Icon name="check" />
      </span>
      {label}
    </label>
  );
}
