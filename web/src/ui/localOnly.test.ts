import { expect, test } from "vitest";
import { keepAttribute, keepElement, keepProperty } from "./localOnly";

const SVG = "http://www.w3.org/2000/svg";
const HTML = "http://www.w3.org/1999/xhtml";
const ids = new Set(["arrow"]);

test("an unknown element is dropped", () => {
  expect(keepElement(SVG, "path")).toBe(true);
  expect(keepElement(HTML, "span")).toBe(true);
  for (const [ns, name] of [
    [SVG, "brand-new"],
    [SVG, "image"],
    [SVG, "feImage"],
    [SVG, "set"],
    [SVG, "style"],
    [HTML, "path"],
    [HTML, "button"],
    [HTML, "img"],
    ["urn:other", "path"],
    [null, "path"],
  ] as const)
    expect(keepElement(ns, name), name).toBe(false);
});

test("an unknown attribute is dropped", () => {
  expect(keepAttribute("path", "d", "M0 0", ids)).toBe(true);
  for (const name of ["brand-new", "popover", "popovertarget", "commandfor", "onclick", "src"])
    expect(keepAttribute("path", name, "x", ids), name).toBe(false);
});

test("an unknown property is dropped", () => {
  expect(keepProperty("stroke-width", "4px", ids)).toBe(true);
  expect(keepProperty("--mermaid-usecase-font-size", "14px", ids)).toBe(true);
  for (const name of ["brand-new", "position", "background-image", "mask-image", "--c"])
    expect(keepProperty(name, "0", ids), name).toBe(false);
});

test("a reference stays only where SVG needs it and only to an element of the drawing", () => {
  expect(keepProperty("fill", "url(#arrow)", ids)).toBe(true);
  expect(keepProperty("marker-end", 'url("#arrow")', ids)).toBe(true);
  expect(keepAttribute("path", "marker-end", "url(#arrow)", ids)).toBe(true);
  expect(keepAttribute("use", "href", "#arrow", ids)).toBe(true);
  for (const [name, value] of [
    ["fill", "url(#zz)"],
    ["fill", "url(/x)"],
    ["fill", "url(#arrow) url(/x)"],
    ["fill", "u\\72l(/x)"],
    ["color", "url(#arrow)"],
    ["cursor", "url(#arrow), auto"],
    ["--mermaid-x", "url(#arrow)"],
    ["filter", 'image-set("#arrow" 1x)'],
  ])
    expect(keepProperty(name, value, ids), `${name}: ${value}`).toBe(false);
  expect(keepAttribute("use", "href", "#zz", ids)).toBe(false);
  expect(keepAttribute("use", "xlink:href", "/x#arrow", ids)).toBe(false);
});

test("a link keeps web, mail and page addresses only", () => {
  for (const href of ["https://example.com", "mailto:a@example.com", "/board", "#a", "a/b.md"])
    expect(keepAttribute("a", "xlink:href", href, ids), href).toBe(true);
  for (const href of ["javascript:alert(1)", " javascript:alert(1)", "data:text/html,x"])
    expect(keepAttribute("a", "xlink:href", href, ids), href).toBe(false);
});

test("an animation may change nothing but the transform", () => {
  expect(keepAttribute("animateTransform", "attributeName", "transform", ids)).toBe(true);
  for (const value of ["href", "xlink:href", "Transform", " transform", "fill"])
    expect(keepAttribute("animateTransform", "attributeName", value, ids), value).toBe(false);
});
