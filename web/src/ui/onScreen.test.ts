import { expect, test } from "vitest";
import { inside } from "./onScreen";

const at = (left: number, top: number, width = 264, height = 200) => ({
  left,
  top,
  height,
  right: left + width,
  bottom: top + height,
});
const opener = (top: number) => ({ top, bottom: top + 30 });

test("a popup that fits stays where its CSS put it", () => {
  expect(inside(at(100, 134), opener(100), 1440, 900)).toEqual({
    x: 0,
    y: 0,
    max: null,
    up: false,
  });
});

test("moves in from the right and from the left edge", () => {
  expect(inside(at(1201, 134), opener(100), 1440, 900).x).toBe(-33);
  expect(inside(at(-20, 134), opener(100), 1440, 900).x).toBe(28);
});

test("wider than the window: the left edge stays readable", () => {
  expect(inside(at(50, 134, 400), opener(100), 360, 900).x).toBe(-42);
});

test("opens above the opener, with the same gap, when only that fits", () => {
  const p = inside(at(100, 834), opener(800), 1440, 900);
  expect(834 + p.y).toBe(596);
  expect(p.max).toBeNull();
});

test("fits neither side: the larger side, limited in height", () => {
  expect(inside(at(100, 134, 264, 600), opener(100), 1440, 400)).toEqual({
    x: 0,
    y: 0,
    max: 258,
    up: false,
  });
  const up = inside(at(100, 304, 264, 600), opener(270), 1440, 400);
  expect(up.max).toBe(258);
  expect(304 + up.y).toBe(8);
});

test("a side kept from the first placing holds when the popup grows past it", () => {
  // Opened below, then grown taller than the 258 px below: alone it would go above, kept it stays below, limited in height.
  expect(inside(at(100, 634, 264, 300), opener(600), 1440, 900).up).toBe(true);
  expect(inside(at(100, 634, 264, 300), opener(600), 1440, 900, false)).toEqual({
    x: 0,
    y: 0,
    max: 258,
    up: false,
  });
});
