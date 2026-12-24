import "./skips.css";
import { useId } from "preact/hooks";
import type { Stage } from "../api";
import { stageLabel } from "../text/labels";
import { Icon } from "../ui/Icon";
import { TextField } from "../ui/TextField";
import type { PanelProps } from "./MainPanel";
import { fieldKeyLabel, STAGES_HELPER } from "./text";

const STAGES: Stage[] = ["code-review", "qa", "pr"];

/** Skip checkboxes, and Reason once the set differs from `baseSkips` (F7). `legend` names the group for screen readers, the Edit page's field name by default. */
export function Skips({
  values: v,
  set,
  field,
  mobile,
  baseSkips,
  legend = fieldKeyLabel("skips"),
}: PanelProps & { baseSkips: Stage[]; legend?: string }) {
  const uid = useId();
  const skips = field("skips", STAGES_HELPER);
  const reason = field("reason");
  const changed = [...v.skips].sort().join() !== [...baseSkips].sort().join();
  // A Task's QA stage follows its declaration, and a Spike's stages are fixed (R1.6, R4.4).
  const stages = v.type === "spec" ? STAGES : STAGES.filter((s) => s !== "qa");
  return (
    <>
      <fieldset
        class="px-form__checks"
        data-field="skips"
        aria-describedby={`${uid}-skips`}
        aria-invalid={!!skips.error || undefined}
      >
        <legend class="px-sr-only">{legend}</legend>
        <div class="px-form__checkrow">
          {stages.map((s) => (
            // ui/Checkbox has no read-only state and is an entry file, so the row is inline.
            <label key={s} class="px-check">
              <input
                type="checkbox"
                class="px-sr-only"
                aria-readonly={skips.readOnly || undefined}
                checked={v.skips.includes(s)}
                onClick={(e) => skips.readOnly && e.preventDefault()}
                onChange={(e) =>
                  set({
                    skips: e.currentTarget.checked
                      ? STAGES.filter((x) => x === s || v.skips.includes(x))
                      : v.skips.filter((x) => x !== s),
                  })
                }
              />
              <span class="px-check__box" aria-hidden="true">
                <Icon name="check" />
              </span>
              {`Skip ${stageLabel(s)}`}
            </label>
          ))}
        </div>
        <p id={`${uid}-skips`} class={`px-field__helper${skips.error ? " px-form__error" : ""}`}>
          {skips.error ?? skips.helper}
        </p>
      </fieldset>
      {changed && (
        <div data-field="reason">
          <TextField
            label={fieldKeyLabel("reason")}
            size={mobile ? "touch" : "md"}
            value={v.reason}
            {...reason}
            onInput={(e) => set({ reason: e.currentTarget.value })}
          />
        </div>
      )}
    </>
  );
}
