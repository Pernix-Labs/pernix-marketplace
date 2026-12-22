import type { AttachmentView, MediaType } from "../api";
import { assertNever } from "../text/never";

/** D13: only these media render as `<img>`; everything else (markdown, svg, html, any `other`) downloads. */
export function isImage(m: MediaType): boolean {
  if (typeof m === "object") return false;
  switch (m) {
    case "png":
    case "jpeg":
    case "gif":
    case "webp":
      return true;
    case "markdown":
      return false;
    default:
      // R14: a new MediaType fails tsc here; at runtime it downloads.
      assertNever(m, "");
      return false;
  }
}

export function display(a: Pick<AttachmentView, "media">): "image" | "download" {
  return isImage(a.media) ? "image" : "download";
}
