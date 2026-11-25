import type { NoteState } from "../api";
import { noteStateText } from "../text/review";

export const NOTE_DELETED = "Note deleted";
export const UNDO = "Undo";
export const DELETE_FAILED = "Couldn't delete the note.";
export const ADD_NOTE = "Add note";
export const REQUEST_CHANGES = "Request changes";
export const SENDING = "Sending…";
export const SEND_FAILED = "Couldn't send. Try again.";

export const linesText = (s: number, e: number) => (s === e ? `Line ${s}` : `Lines ${s}–${e}`);
export const notesText = (n: number) => (n === 1 ? "1 note" : `${n} notes`);
export const sentText = (id: string) => `Changes requested. Agents watching ${id} were notified.`;
export const cliLine = (id: string, file: string) => `pernix item notes ${id} ${file}`;
export const NOT_FOUND = "File not found";
export const NOT_MARKDOWN = "This file can't be annotated.";
export const DOWNLOAD = "Download";
export const TO_OVERVIEW = "Go to Overview";
export const CLOSE = "Close";
export const LOAD_FAILED = "Couldn't load this file.";
export const gutterLabel = (from: number, to: number) => `Lines ${from} to ${to}`;
export const unitLabel = (from: number, to: number) =>
  from === to ? `Line ${from}` : gutterLabel(from, to);
export const addedText = (actor: string, size: string) =>
  `Attachment · added by ${actor} · ${size}`;
export const EDIT = "Edit";
export const DELETE = "Delete";
export const SAVE = "Save";
export const CANCEL = "Cancel";
export const RETRY = "Retry";
export const SAVE_FAILED = "Couldn't save the note. Try again.";
export const NOTE_SAVED = "Note saved";
export const NOTES_FAILED = "Couldn't load notes.";
export const EDITOR_FAILED = "Can't load the note editor.";
export const metaText = (actor: string, time: string) => `${actor} · ${time}`;
/** "2 drafts · 1 sent": state words from noteStateText (R14.1); "sent" has no plural. */
export const countsText = (n: Record<NoteState, number>) =>
  (Object.keys(n) as NoteState[])
    .filter((s) => n[s])
    .map(
      (s) => `${n[s]} ${noteStateText(s).toLowerCase()}${s === "draft" && n[s] !== 1 ? "s" : ""}`,
    )
    .join(" · ");
export const COPY = "Copy";
export const COPIED = "Copied";
