export const NOTE_DELETED = "Note deleted";
export const UNDO = "Undo";
export const DELETE_FAILED = "Couldn't delete the note.";
export const ADD_NOTE = "Add note";
export const REQUEST_CHANGES = "Request changes";
export const SENDING = "Sending…";
export const SENT = "Sent";
export const SEND_FAILED = "Couldn't send. Try again.";

export const linesText = (s: number, e: number) => (s === e ? `Line ${s}` : `Lines ${s}–${e}`);
export const notesText = (n: number) => (n === 1 ? "1 note" : `${n} notes`);
export const sentText = (id: string) => `Changes requested. Agents watching ${id} were notified.`;
export const cliLine = (id: string, file: string) => `pernix item notes ${id} ${file}`;
