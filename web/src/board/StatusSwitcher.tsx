import { useState } from "preact/hooks";
import type { Status } from "../api";
import { statusLabel } from "../text/labels";
import { BottomSheet } from "../ui/BottomSheet";
import { Icon } from "../ui/Icon";
import { IconButton } from "../ui/IconButton";
import { STATUSES } from "./order";

export function StatusSwitcher({
  status,
  counts,
  onChange,
}: {
  status: Status;
  counts: Map<Status, number> | null;
  onChange: (s: Status) => void;
}) {
  const [open, setOpen] = useState(false);
  const i = STATUSES.indexOf(status);
  return (
    <div class="px-switch">
      <IconButton
        icon="chevron-left"
        label="Previous status"
        size="touch"
        disabled={i === 0}
        onClick={() => onChange(STATUSES[i - 1])}
      />
      <button
        type="button"
        class="px-switch__current"
        aria-haspopup="dialog"
        onClick={() => setOpen(true)}
      >
        <span class={`px-dot px-dot--${status}`} aria-hidden="true" />
        <span class="px-switch__name">{statusLabel(status)}</span>
        {counts && <span class="px-switch__count">{counts.get(status) ?? 0}</span>}
        <Icon name="chevron-down" />
      </button>
      <IconButton
        icon="chevron-right"
        label="Next status"
        size="touch"
        disabled={i === STATUSES.length - 1}
        onClick={() => onChange(STATUSES[i + 1])}
      />
      {open && (
        <BottomSheet title="Status" onClose={() => setOpen(false)}>
          <div class="px-switch__list">
            {STATUSES.map((s) => (
              <button
                key={s}
                type="button"
                class="px-switch__row"
                aria-current={s === status ? "true" : undefined}
                onClick={() => {
                  onChange(s);
                  setOpen(false);
                }}
              >
                <span class={`px-dot px-dot--${s}`} aria-hidden="true" />
                <span class="px-switch__name">{statusLabel(s)}</span>
                {counts && <span class="px-switch__count">{counts.get(s) ?? 0}</span>}
                {s === status && <Icon name="check" />}
              </button>
            ))}
          </div>
        </BottomSheet>
      )}
    </div>
  );
}
