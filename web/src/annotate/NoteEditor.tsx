import { useState } from "preact/hooks";
import { MarkdownEditor } from "../editor/MarkdownEditor";
import type { PartProps } from "../item/panels";

export function NoteEditor({ view }: PartProps) {
  const [text, setText] = useState("");
  return (
    <section class="px-panel" aria-label="Note">
      <h2 class="px-panel__title">Note</h2>
      <MarkdownEditor value={text} onInput={setText} item={view.id} label="Note" />
    </section>
  );
}
