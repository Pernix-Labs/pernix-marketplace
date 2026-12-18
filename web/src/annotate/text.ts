export const NOTE_DELETED = "Note deleted";
export const UNDO = "Undo";
export const DELETE_FAILED = "Couldn't delete the note.";
export const ADD_NOTE = "Add note";
export const REQUEST_CHANGES = "Request changes";
export const SENDING = "Sending…";
export const SEND_FAILED = "Couldn't send. Try again.";

export const linesText = (s: number, e: number) => (s === e ? `Line ${s}` : `Lines ${s}–${e}`);
export const requestText = (n: number) => `${REQUEST_CHANGES} (${n})`;
export const cliLine = (id: string, file: string | null) =>
  `pernix item notes ${id} ${file ?? "--description"}`;
export const showNotes = (n: number) => `Show notes (${n})`;
export const NOTE = "Note";
export const COPY_NOTE = "Copy note";
export const SEND_NOTE = "Send note";
export const EDIT_NOTE = "Edit note";
export const DELETE_NOTE = "Delete note";
export const sentNotes = (n: number) => `Sent notes (${n})`;
export const DESCRIPTION = "Description";
export const CHANGED = "This text in the description has changed since the note was written.";
export const ON_CHANGED = "On changed text";
export const PENDING_WARN =
  "This document waits for approval. Sending a note, also a single one, requests changes on it.";
export const APPROVED_WARN =
  "This document is approved. Sending a note, also a single one, takes the approval back and requests changes.";
export const openNote = (n: number) => `Open note ${n}`;
export const LINES_HINT = "Arrow keys choose lines, Shift extends, Enter adds a note.";
export const NOT_FOUND = "File not found";
export const NOT_MARKDOWN = "This file can't be annotated.";
export const DOWNLOAD = "Download";
export const TO_OVERVIEW = "Go to Overview";
export const CLOSE = "Close";
export const LOAD_FAILED = "Couldn't load this file.";
export const gutterLabel = (from: number, to: number) => `Lines ${from} to ${to}`;
export const unitLabel = (from: number, to: number) =>
  from === to ? `Line ${from}` : gutterLabel(from, to);
export const ADDED_BY = "Attachment · added by";
export const SAVE = "Save";
export const CANCEL = "Cancel";
export const RETRY = "Retry";
export const SAVE_FAILED = "Couldn't save the note. Try again.";
export const NOTE_SAVED = "Note saved";
export const NOTES_FAILED = "Couldn't load notes.";
export const EDITOR_FAILED = "Can't load the note editor.";
export const COPY = "Copy";
