import type { AttachmentView, MediaType } from "../api";

/** D13: only these media render as `<img>`; everything else (markdown, svg, html, any `other`) downloads. */
export function isImage(m: MediaType): boolean {
  return m === "png" || m === "jpeg" || m === "gif" || m === "webp";
}

export function display(a: AttachmentView): "image" | "download" {
  return isImage(a.media) ? "image" : "download";
}
