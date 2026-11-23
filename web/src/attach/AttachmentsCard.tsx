import type { PartProps } from "../item/panels";
import { ADD_FILE, ATTACHMENTS } from "./text";

// shortcut: shell for task 1 sizing; the list and upload rows land with the attachments tasks.
export function AttachmentsCard({ view }: PartProps) {
  return (
    <section class="px-panel" aria-label={ATTACHMENTS}>
      <p>{view.attachments.length}</p>
      <button type="button" onClick={() => import("./upload").catch(() => {})}>
        {ADD_FILE}
      </button>
    </section>
  );
}
