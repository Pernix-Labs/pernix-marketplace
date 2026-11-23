import { describe, expect, test } from "vitest";
import { prefix, wrap } from "./MarkdownEditor";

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
