import { describe, expect, it } from "vitest";
import type { Block } from "./blocks";
import { extend, snap } from "./range";

const b = (from: number, to: number): Block => ({ from, to, html: "" });
const blocks = [b(1, 1), b(3, 4), b(7, 9), b(11, 11)];

describe("snap", () => {
  it("covers whole blocks of one row", () => {
    expect(snap(blocks, 2, 2)).toEqual({ start: 7, end: 9 });
  });
  it("spans rows in either order", () => {
    expect(snap(blocks, 1, 2)).toEqual({ start: 3, end: 9 });
    expect(snap(blocks, 2, 1)).toEqual({ start: 3, end: 9 });
  });
  it("covers the first and last rows", () => {
    expect(snap(blocks, 0, 3)).toEqual({ start: 1, end: 11 });
  });
});

describe("extend", () => {
  it("grows by one block down and up", () => {
    expect(extend({ start: 3, end: 4 }, blocks, 1)).toEqual({ start: 3, end: 9 });
    expect(extend({ start: 3, end: 4 }, blocks, -1)).toEqual({ start: 1, end: 4 });
  });
  it("clamps at the document edges", () => {
    expect(extend({ start: 1, end: 11 }, blocks, 1)).toEqual({ start: 1, end: 11 });
    expect(extend({ start: 1, end: 11 }, blocks, -1)).toEqual({ start: 1, end: 11 });
  });
});
