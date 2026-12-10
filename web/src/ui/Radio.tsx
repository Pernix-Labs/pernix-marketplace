import { useId } from "preact/hooks";
import "./controls.css";

export type RadioOption = { value: string; label: string; disabled?: boolean };

export function Radio({
  label,
  helper,
  options,
  value,
  disabled,
  invalid,
  readOnly,
  hideLabel,
  onChange,
}: {
  label: string;
  /** The label stays the group's accessible name but is not shown: a heading next to it already says it. */
  hideLabel?: boolean;
  helper?: string;
  options: RadioOption[];
  value: string | null;
  disabled?: boolean;
  invalid?: boolean;
  readOnly?: boolean;
  onChange: (value: string) => void;
}) {
  const name = useId();
  return (
    <fieldset
      class="px-radios"
      disabled={disabled}
      aria-describedby={helper && `${name}-help`}
      // biome-ignore lint/a11y/noNoninteractiveElementToInteractiveRole: keeps the legend as its name; radiogroup supports aria-readonly (R13.5).
      role="radiogroup"
      aria-invalid={invalid || undefined}
      aria-readonly={readOnly || undefined}
    >
      <legend class={hideLabel ? "px-sr-only" : "px-field__label"}>{label}</legend>
      <div class="px-radios__row">
        {options.map((o) => (
          <label key={o.value} class="px-radio">
            <input
              type="radio"
              class="px-radio__input"
              name={name}
              value={o.value}
              checked={o.value === value}
              disabled={o.disabled}
              onClick={(e) => readOnly && e.preventDefault()}
              onChange={() => onChange(o.value)}
            />
            {o.label}
          </label>
        ))}
      </div>
      {helper && (
        <div class="px-field__helper" id={`${name}-help`}>
          {helper}
        </div>
      )}
    </fieldset>
  );
}
