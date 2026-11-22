import type { RefObject } from "preact";
import { useEffect, useState } from "preact/hooks";
import type { Status } from "../api";
import { statusLabel } from "../text/labels";
import { IconButton } from "../ui/IconButton";
import { STATUSES } from "./order";

const col = (root: HTMLElement | null, s: Status) =>
  root?.querySelector<HTMLElement>(`.px-col[data-status="${s}"]`) ?? null;

export function Rail({
  counts,
  scroller,
  columnsKey,
}: {
  counts: Map<Status, number>;
  scroller: RefObject<HTMLElement | null>;
  /** changes when the columns remount, so the observer re-attaches to the new nodes */
  columnsKey: string;
}) {
  const [inView, setInView] = useState<ReadonlySet<Status>>(new Set());

  useEffect(() => {
    const root = scroller.current;
    if (!root || typeof IntersectionObserver !== "function") return;
    const seen = new Set<Status>();
    const io = new IntersectionObserver(
      (es) => {
        for (const e of es) {
          const s = (e.target as HTMLElement).dataset.status as Status;
          if (e.isIntersecting) seen.add(s);
          else seen.delete(s);
        }
        setInView(new Set(seen));
      },
      { root, threshold: 0.5 },
    );
    for (const s of STATUSES) {
      const el = col(root, s);
      if (el) io.observe(el);
    }
    return () => io.disconnect();
  }, [scroller, columnsKey]);

  const go = (s: Status | undefined) =>
    s && col(scroller.current, s)?.scrollIntoView({ inline: "start", block: "nearest" });
  const first = STATUSES.findIndex((s) => inView.has(s));
  const last = STATUSES.reduce((l, s, i) => (inView.has(s) ? i : l), -1);

  return (
    // biome-ignore lint/a11y/useSemanticElements: a group of column shortcuts, not a site navigation landmark
    <div class="px-rail" role="group" aria-label="Columns">
      <span class="px-rail__title" aria-hidden="true">
        Columns
      </span>
      <span class="px-rail__segs">
        {STATUSES.map((s) => (
          <button
            key={s}
            type="button"
            class={inView.has(s) ? "px-rail__seg px-rail__seg--on" : "px-rail__seg"}
            onClick={() => go(s)}
          >
            <span class={`px-dot px-dot--${s}`} aria-hidden="true" />
            {statusLabel(s)}
            <span class="px-rail__count">{counts.get(s) ?? 0}</span>
          </button>
        ))}
      </span>
      <span class="px-rail__hint">Shift + scroll moves sideways</span>
      <IconButton
        icon="chevron-left"
        label="Previous column"
        variant="secondary"
        size="sm"
        disabled={first <= 0}
        onClick={() => go(STATUSES[first - 1])}
      />
      <IconButton
        icon="chevron-right"
        label="Next column"
        variant="secondary"
        size="sm"
        disabled={last < 0 || last >= STATUSES.length - 1}
        onClick={() => go(STATUSES[first + 1])}
      />
    </div>
  );
}
