import type { NoteView } from "../api";
import { NoteCard } from "./NotesPanel";
import { sentNotes } from "./text";

export function SentNotes({ notes }: { notes: NoteView[] }) {
  const sent = notes.filter((n) => n.state === "sent");
  if (!sent.length) return null;
  return (
    <details class="px-sentnotes">
      <summary>{sentNotes(sent.length)}</summary>
      {sent.map((n) => (
        <NoteCard key={n.id} n={n} />
      ))}
    </details>
  );
}
