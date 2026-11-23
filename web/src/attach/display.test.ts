import { describe, expect, test } from "vitest";
import type { AttachmentView, MediaType } from "../api";
import { display, isImage } from "./display";
import { bytes, mediaText } from "./text";

const view = (media: MediaType): AttachmentView => ({
  id: "at_1",
  name: "f",
  media,
  size: 1,
  hash: "h",
  lines: null,
  kind: "file",
  origin: "item",
  by: "human",
  at: 0,
});

const cases: [MediaType, "image" | "download", string][] = [
  ["png", "image", "PNG"],
  ["jpeg", "image", "JPEG"],
  ["gif", "image", "GIF"],
  ["webp", "image", "WebP"],
  ["markdown", "download", "Markdown"],
  [{ other: "image/svg+xml" }, "download", "File"],
  [{ other: "text/html" }, "download", "File"],
  [{ other: "application/pdf" }, "download", "File"],
];

describe("display (D13)", () => {
  test.each(cases)("%j -> %s, %s", (m, d, t) => {
    expect(display(view(m))).toBe(d);
    expect(isImage(m)).toBe(d === "image");
    expect(mediaText(m)).toBe(t);
  });
});

describe("bytes", () => {
  test.each([
    [0, "0 B"],
    [1023, "1023 B"],
    [1024, "1 KB"],
    [212 * 1024, "212 KB"],
    [1024 * 1024 - 1, "1 MB"],
    [1024 * 1024, "1 MB"],
    [10 * 1024 * 1024, "10 MB"],
    [Math.round(11.8 * 1024 * 1024), "11.8 MB"],
  ])("%d -> %s", (n, s) => expect(bytes(n)).toBe(s));
});

test("isImage is an exhaustive switch ending in assertNever, so a new MediaType fails tsc (R14, F9)", async () => {
  const { readFileSync } = await import("node:fs");
  const src = readFileSync(new URL("./display.ts", import.meta.url), "utf8");
  expect(src).toMatch(/switch \(m\)[\s\S]*default:[\s\S]*?assertNever\(m,/);
  expect(src).not.toMatch(/m === "(png|jpeg|gif|webp)"/);
});
