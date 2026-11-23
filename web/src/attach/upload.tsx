import * as client from "../client/routes";

// shortcut: stub for task 1 sizing; staging state and rows land with the upload task.
export const start = (item: string, file: File) => client.upload(item, file, file.type);
