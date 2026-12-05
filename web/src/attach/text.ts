import type { MediaType } from "../api";
import { assertNever } from "../text/never";

export const ATTACHMENTS = "Attachments";
export const NO_ATTACHMENTS = "No attachments yet.";
export const ADD_FILE = "Add file";

export const earlierText = (n: number) => (n === 1 ? "1 earlier version" : `${n} earlier versions`);

export const notesText = (n: number) => (n === 1 ? "1 note" : `${n} notes`);

export function fromThread(title: string): string {
  return `from thread ${title}`;
}

export function mediaText(m: MediaType): string {
  if (typeof m === "object") return "File";
  switch (m) {
    case "png":
      return "PNG";
    case "jpeg":
      return "JPEG";
    case "gif":
      return "GIF";
    case "webp":
      return "WebP";
    case "markdown":
      return "Markdown";
    default:
      return assertNever(m, String(m));
  }
}

/** "512 B", "212 KB", "11.8 MB" (1024 base, matching the daemon's limits). */
export function bytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const kb = Math.round(n / 1024);
  if (kb < 1024) return `${kb} KB`;
  return `${Number((n / 1024 / 1024).toFixed(1))} MB`;
}

export const RETRY = "Retry";
export const REMOVE = "Remove";
export const COULDNT_UPLOAD = "Couldn't upload.";
export const OPEN_FAILED = "Couldn't open the image. Try again.";
export const IMAGES_ADDED = "Images are added to the item when they upload.";

export function uploadingText(size: number): string {
  return `Uploading · ${bytes(size)}`;
}

export function limitText(size: number, limit: number): string {
  return `${bytes(size)} · limit is ${bytes(limit)}`;
}
