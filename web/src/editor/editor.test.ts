import { h } from "preact";
import { renderToString } from "preact-render-to-string";
import { describe, expect, test, vi } from "vitest";
import { MarkdownEditor, prefix, spots, takeFiles, wrap } from "./MarkdownEditor";

describe("wrap", () => {
  test("empty selection inserts the pair and puts the caret between", () =>
    expect(wrap("ab", 1, 1, "**", "**")).toEqual({ text: "a****b", start: 3, end: 3 }));
  test("empty text", () =>
    expect(wrap("", 0, 0, "`", "`")).toEqual({ text: "``", start: 1, end: 1 }));
  test("selection keeps the inner text selected", () =>
    expect(wrap("one two", 4, 7, "_", "_")).toEqual({ text: "one _two_", start: 5, end: 8 }));
  test("multi-line selection wraps once", () =>
    expect(wrap("a\nb", 0, 3, "[", "](url)")).toEqual({ text: "[a\nb](url)", start: 1, end: 4 }));
  test("whole text from both edges", () =>
    expect(wrap("x", 0, 1, "**", "**")).toEqual({ text: "**x**", start: 2, end: 3 }));
});

describe("prefix", () => {
  test("empty selection marks the caret's line", () =>
    expect(prefix("ab\ncd", 4, 4, "- ")).toEqual({ text: "ab\n- cd", start: 6, end: 6 }));
  test("empty text", () =>
    expect(prefix("", 0, 0, "## ")).toEqual({ text: "## ", start: 3, end: 3 }));
  test("multi-line selection marks every touched line", () =>
    expect(prefix("a\nb\nc", 1, 4, "1. ")).toEqual({
      text: "1. a\n1. b\n1. c",
      start: 4,
      end: 13,
    }));
  test("start of text", () =>
    expect(prefix("a\nb", 0, 0, "- [ ] ")).toEqual({ text: "- [ ] a\nb", start: 6, end: 6 }));
  test("end of text after a trailing newline", () =>
    expect(prefix("a\n", 2, 2, "- ")).toEqual({ text: "a\n- ", start: 4, end: 4 }));
  test("start of text that begins with a newline", () =>
    expect(prefix("\nabc", 0, 0, "## ")).toEqual({ text: "## \nabc", start: 3, end: 3 }));
});

describe("image button", () => {
  const ed = (p: Record<string, unknown>) =>
    renderToString(
      h(MarkdownEditor, { value: "", onInput: () => {}, item: "i1", label: "Description", ...p }),
    );
  const button = (s: string) => s.match(/<button[^>]*aria-label="Attach image"[^>]*>/)?.[0];

  test("hidden without onFiles or imageOff", () => expect(button(ed({}))).toBeUndefined());
  test("enabled with onFiles, file input without accept", () => {
    const s = ed({ onFiles: () => {} });
    expect(button(s)).not.toContain("disabled");
    expect(button(s)).not.toContain("aria-describedby");
    expect(s).toMatch(/<input type="file" multiple hidden\/?>/);
    expect(s).not.toContain("accept");
  });
  test("disabled with imageOff, described by its helper", () => {
    const s = ed({ imageOff: "Add images after the item is created." });
    const b = button(s) ?? "";
    expect(b).toContain("disabled");
    const id = b.match(/aria-describedby="([^"]+)"/)?.[1];
    expect(s).toContain(`id="${id}">Add images after the item is created.</div>`);
    expect(s).not.toContain('type="file"');
  });
  test("hidden when read-only", () => {
    const s = ed({ readOnly: true, onFiles: () => {}, imageOff: "x" });
    expect(button(s)).toBeUndefined();
    expect(s).not.toContain('type="file"');
  });
});

describe("takeFiles", () => {
  const f = new File(["x"], "a.png", { type: "image/png" });
  const ev = (files: File[], key: "clipboardData" | "dataTransfer" = "clipboardData") => ({
    preventDefault: vi.fn(),
    [key]: { files } as unknown as DataTransfer,
  });

  test("paste with files calls onFiles and keeps the text", () => {
    const e = ev([f]);
    const on = vi.fn();
    expect(takeFiles(e, false, on)).toBe(true);
    expect(e.preventDefault).toHaveBeenCalled();
    expect(on).toHaveBeenCalledWith([f]);
  });
  test("drop with files calls onFiles", () => {
    const e = ev([f, f], "dataTransfer");
    const on = vi.fn();
    takeFiles(e, false, on);
    expect(on).toHaveBeenCalledWith([f, f]);
  });
  test("files without onFiles are refused, text unchanged", () => {
    const e = ev([f]);
    expect(takeFiles(e, false, undefined)).toBe(true);
    expect(e.preventDefault).toHaveBeenCalled();
  });
  test("text paste stays native", () => {
    const e = ev([]);
    const on = vi.fn();
    expect(takeFiles(e, false, on)).toBe(false);
    expect(e.preventDefault).not.toHaveBeenCalled();
    expect(on).not.toHaveBeenCalled();
  });
  test("read-only ignores the files", () => {
    const e = ev([f], "dataTransfer");
    const on = vi.fn();
    takeFiles(e, true, on);
    expect(on).not.toHaveBeenCalled();
  });
});

describe("spots (onReady insertAt)", () => {
  test("inserts at the gesture point and keeps a later selection on the same text", () => {
    const t = spots("ab cd");
    expect(t.insert(t.gesture(2), "![x](a1)", 3, 5)).toEqual({
      text: "ab![x](a1) cd",
      start: 11,
      end: 13,
    });
  });
  test("caret at the point moves past the insert", () => {
    const t = spots("ab");
    expect(t.insert(t.gesture(1), "X", 1, 1)).toEqual({ text: "aXb", start: 2, end: 2 });
  });
  test("a selection ending at the point does not grow", () => {
    const t = spots("abcd");
    expect(t.insert(t.gesture(3), "!", 1, 3)).toEqual({ text: "abc!d", start: 1, end: 3 });
  });
  test("text pasted before a pending upload shifts its point; pasted after leaves it", () => {
    const t = spots("ab cd");
    const s = t.gesture(3);
    t.edit("PASTEab cd", 5);
    t.edit("PASTEab cdZZ", 12);
    expect(t.insert(s, "!", 0, 0).text).toBe("PASTEab !cdZZ");
  });
  test("a newline typed before the point in repeated text still shifts it", () => {
    const t = spots("a\n\nb");
    const s = t.gesture(2);
    t.edit("a\n\n\nb", 2);
    expect(t.insert(s, "!", 0, 0).text).toBe("a\n\n!\nb");
  });
  test("deleting text around the point moves it to the deletion", () => {
    const t = spots("abcdef");
    const s = t.gesture(3);
    t.edit("af", 1);
    expect(t.insert(s, "!", 0, 0).text).toBe("a!f");
  });
  test("two overlapping uploads each insert at their own gesture point", () => {
    const t = spots("one two");
    const a = t.gesture(3);
    const b = t.gesture(7);
    const r1 = t.insert(b, "[B]", 0, 0);
    expect(r1.text).toBe("one two[B]");
    expect(t.insert(a, "[A]", 0, 0).text).toBe("one[A] two[B]");
    expect(t.insert(b, "[B2]", 0, 0).text).toBe("one[A] two[B][B2]");
  });
});
