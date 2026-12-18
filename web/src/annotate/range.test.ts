import { describe, expect, it } from "vitest";
import type { Block } from "./blocks";
import { extend, rowsOf, snap } from "./range";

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

describe("nested list items", () => {
  const list = [b(10, 10), b(12, 15), b(13, 13), b(14, 15), b(15, 15), b(17, 17)];
  it("rowsOf finds the item with exactly the lines, else the ones inside, else the ones touched", () => {
    expect(rowsOf(list, { start: 12, end: 15 })).toEqual([1, 1]);
    expect(rowsOf(list, { start: 13, end: 13 })).toEqual([2, 2]);
    expect(rowsOf(list, { start: 15, end: 15 })).toEqual([4, 4]);
    expect(rowsOf(list, { start: 13, end: 15 })).toEqual([2, 4]);
    expect(rowsOf(list, { start: 12, end: 12 })).toEqual([1, 1]);
    expect(rowsOf(list, { start: 11, end: 11 })).toEqual([-1, -1]);
  });
  it("rowsOf spans units with the same lines (`- - a`)", () => {
    expect(rowsOf([b(1, 1), b(1, 1), b(2, 2)], { start: 1, end: 1 })).toEqual([0, 1]);
  });
  it("extend up from the first nested item takes its whole parent", () => {
    expect(extend({ start: 13, end: 13 }, list, -1)).toEqual({ start: 12, end: 15 });
  });
});
