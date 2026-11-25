import { useEffect, useState } from "preact/hooks";
import type { ItemView, NoteView } from "../api";
import { notes } from "../client/attachments";

export type NotesState =
  | { state: "loading" }
  | { state: "ok"; notes: NoteView[] }
  | { state: "failed"; retry(): void };

const LOADING: NotesState = { state: "loading" };

/** DS12/D17: `.../notes` for `at`, read again whenever `view` changes identity (event re-read or own command 200). */
export function useNotes(item: string, at: string | null, view: ItemView): NotesState {
  // State is tagged with its attachment, so a new `at` reads as loading and never shows the old cards.
  const [s, setS] = useState<{ at: string | null; v: NotesState }>({ at, v: LOADING });
  const [tries, setTries] = useState(0);
  useEffect(() => {
    if (!at) return;
    let live = true;
    notes(item, at).then((r) => {
      if (!live) return;
      // A failed re-read keeps the cards already shown.
      if (r.ok) setS({ at, v: { state: "ok", notes: r.value.notes } });
      else
        setS((p) =>
          p.at === at && p.v.state === "ok"
            ? p
            : { at, v: { state: "failed", retry: () => setTries((n) => n + 1) } },
        );
    });
    return () => {
      live = false;
    };
  }, [item, at, view, tries]);
  return s.at === at ? s.v : LOADING;
}
