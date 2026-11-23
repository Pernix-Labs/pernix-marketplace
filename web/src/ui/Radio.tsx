import { useId } from "preact/hooks";
import "./controls.css";

export type RadioOption = { value: string; label: string; disabled?: boolean };

export function Radio({
  label,
  helper,
  options,
  value,
  disabled,
  onChange,
}: {
  label: string;
  helper?: string;
  options: RadioOption[];
  value: string | null;
  disabled?: boolean;
  onChange: (value: string) => void;
}) {
  const name = useId();
  return (
    <fieldset class="px-radios" disabled={disabled} aria-describedby={helper && `${name}-help`}>
      <legend class="px-field__label">{label}</legend>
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
