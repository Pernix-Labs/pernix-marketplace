import { useEffect, useState } from "preact/hooks";
import type { ItemView, NoteView } from "../api";
import { notes } from "../client/routes";

export type NotesState =
  | { state: "loading" }
  | { state: "ok"; notes: NoteView[] }
  | { state: "failed"; retry(): void };

/** DS12/D17: `.../notes` for `at`, read again whenever `view` changes identity (event re-read or own command 200). */
export function useNotes(item: string, at: string | null, view: ItemView): NotesState {
  const [s, setS] = useState<NotesState>({ state: "loading" });
  const [tries, setTries] = useState(0);
  useEffect(() => {
    if (!at) return;
    let live = true;
    notes(item, at).then((r) => {
      if (!live) return;
      // A failed re-read keeps the cards already shown.
      if (r.ok) setS({ state: "ok", notes: r.value.notes });
      else
        setS((p) =>
          p.state === "ok" ? p : { state: "failed", retry: () => setTries((n) => n + 1) },
        );
    });
    return () => {
      live = false;
    };
  }, [item, at, view, tries]);
  return s;
}
