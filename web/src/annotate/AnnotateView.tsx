import { useState } from "preact/hooks";
import { Panel, type PartProps, part } from "../item/panels";
import { Button } from "../ui/Button";

const editor = part("NoteEditor", () => import("./NoteEditor"));

export function AnnotateView(props: PartProps) {
  const [note, setNote] = useState(false);
  return (
    <section class="px-panel" aria-label="Annotation">
      <h2 class="px-panel__title">{props.at}</h2>
      {note ? (
        <Panel of={editor} props={props} failed="Can't load the note editor" />
      ) : (
        <Button
          variant="secondary"
          size="md"
          onClick={() => setNote(true)}
          onPointerEnter={editor.prefetch}
        >
          Add note
        </Button>
      )}
    </section>
  );
}
