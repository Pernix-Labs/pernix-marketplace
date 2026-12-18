import { useEffect, useRef, useState } from "preact/hooks";
import type { Kept } from "../annotate/DescriptionNotes";
import type { ItemView, NoteView } from "../api";
import { Link } from "../router";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { Dependencies } from "./Dependencies";
import { HistoryList } from "./HistoryList";
import { descriptionNotes, type PartProps, useGesture } from "./panels";
import { StageCard } from "./StageCard";

const onText = (n: NoteView) => !n.target && n.file === "description";

function Description(p: PartProps) {
  const v = p.view;
  const [mod, load] = useGesture(descriptionNotes);
  const text = useRef<HTMLDivElement>(null);
  // A pointer is down in the card: replacing the text now would end the selection the human is making.
  const [held, setHeld] = useState(false);
  const was = useRef<Kept | null>(null);
  const has = v.notes.some(onText);
  const can = v.writable && v.status !== "done" && v.status !== "abandoned";
  useEffect(() => {
    if (has && mod === null) void load();
  }, [has]);
  useEffect(() => {
    const on = (e: Event) => {
      const down = e.type === "pointerdown";
      setHeld(down && !!(e.target as Element).closest?.(".px-dnotes"));
      const s = getSelection();
      if (down || mod !== null || !can || !text.current || !s?.rangeCount || s.isCollapsed) return;
      if (s.getRangeAt(0).intersectsNode(text.current)) void load();
    };
    const types = ["pointerdown", "pointerup", "pointercancel", "touchend"];
    for (const t of types) document.addEventListener(t, on);
    return () => {
      for (const t of types) document.removeEventListener(t, on);
    };
  }, [mod, can]);
  if (mod && mod !== "failed" && (was.current || !held)) {
    was.current ??= mod.keep(text.current);
    return <mod.DescriptionNotes {...p} was={was.current} held={held} />;
  }
  return (
    <section class="px-panel px-dnotes">
      <header class="px-dnotes__head">
        <h2 class="px-panel__title">Description</h2>
      </header>
      <div class="px-dnotes__body">
        {/* biome-ignore lint/a11y/useSemanticElements: a focusable text region whose arrow keys choose lines, not a form group */}
        <div
          ref={text}
          class="px-dnotes__text"
          role="group"
          tabIndex={can ? 0 : undefined}
          aria-label={can ? "Description" : undefined}
          onFocus={() => {
            if (mod === null && can) void load();
          }}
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
      {(v.descriptionHtml || v.notes.some(onText)) && (
        <Description view={v} set={set} fresh={fresh} />
      )}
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
