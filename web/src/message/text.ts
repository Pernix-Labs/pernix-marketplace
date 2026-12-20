import type { ForemanState, MessageKind } from "../api";

export const TITLES: Record<MessageKind, string> = {
  "new-item": "New item",
  settings: "Change settings",
};
export const SUMMARIES: Record<MessageKind, string> = {
  "new-item": "Tell the foreman what you need. The foreman creates the item.",
  settings: "Tell the foreman which settings to change.",
};
export const MESSAGE = "Message";
export const CREATE_MANUALLY = "Create manually";
export const SUBMIT = "Submit";
export const RETRY = "Retry";
export const SENDING = "Sending…";
export const SENT = "Sent to the foreman.";
export const MESSAGES = "Messages";
export const OPEN = "Open";
export const SEND_FAILED = "Couldn't send your message to the foreman.";
export const IMAGES_EXPIRED = "The images expired. Retry each image, then submit again.";
export const UPLOAD_FAILED = "Couldn't start the upload. Try again.";
export const START_FOREMAN = "Start a foreman";
export const projectText = (name: string) => `Project: ${name}`;

export const NOTICES: Record<ForemanState, string | null> = {
  running: null,
  none: "No foreman is running. Your message waits until you start one.",
  unknown: "Can't tell if a foreman is running. Your message waits until one reads it.",
};
