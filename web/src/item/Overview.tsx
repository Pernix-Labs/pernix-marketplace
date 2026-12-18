import { useEffect, useState } from "preact/hooks";
import type { ItemView } from "../api";
import { Link } from "../router";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { Dependencies } from "./Dependencies";
import { HistoryList } from "./HistoryList";
import { descriptionNotes, type PartProps, useGesture } from "./panels";
import { StageCard } from "./StageCard";

function Description(p: PartProps) {
  const v = p.view;
  const [mod, load] = useGesture(descriptionNotes);
  const [wake, setWake] = useState<{ pending?: string; focus?: boolean }>({});
  const has = v.notes.some((n) => !n.target && n.file === "description");
  const can = v.writable && v.status !== "done" && v.status !== "abandoned";
  useEffect(() => {
    if (has && mod === null) void load();
  }, [has]);
  if (mod && mod !== "failed") return <mod.DescriptionNotes {...p} {...wake} />;
  const go = (w: typeof wake) => {
    if (mod !== null || !can) return;
    setWake(w);
    void load();
  };
  return (
    <section
      class="px-panel px-dnotes"
      onPointerUp={() => {
        const s = getSelection();
        if (s && !s.isCollapsed) go({ pending: s.toString() });
      }}
    >
      <header class="px-dnotes__head">
        <h2 class="px-panel__title">Description</h2>
      </header>
      <div class="px-dnotes__body">
        {/* biome-ignore lint/a11y/useSemanticElements: a focusable text region whose arrow keys choose lines, not a form group */}
        <div
          class="px-dnotes__text"
          role="group"
          tabIndex={can ? 0 : undefined}
          aria-label={can ? "Description" : undefined}
          onFocus={() => go({ focus: true })}
        >
          <MarkdownHtml html={v.descriptionHtml} />
        </div>
      </div>
    </section>
  );
}

export function Overview({
  view: v,
  now,
  mobile,
  set,
  fresh,
}: {
  view: ItemView;
  now: number;
  mobile: boolean;
  set: PartProps["set"];
  fresh: PartProps["fresh"];
}) {
  return (
    <>
      {v.descriptionHtml && <Description view={v} set={set} fresh={fresh} />}
      <StageCard view={v} now={now} />
      <Dependencies deps={v.deps} flags={v.flags} mobile={mobile} />
      {!mobile && v.history.length > 0 && (
        <HistoryList
          view={v}
          now={now}
          limit={3}
          title="Recent history"
          meta={<Link href={`/items/${v.id}/history`}>All in History</Link>}
        />
      )}
    </>
  );
}
