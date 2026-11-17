import { expect, test } from "vitest";
import { findExternalRefs } from "./check-dist.mjs";

test("CDN script", () => {
  expect(findExternalRefs('<script src="https://cdn.example/x.js"></script>')).toEqual([
    "https://cdn.example/x.js",
  ]);
});

test("protocol-relative link", () => {
  expect(findExternalRefs('<link rel="stylesheet" href="//cdn.example/x.css">')).toEqual([
    "//cdn.example/x.css",
  ]);
});

test("CSS url(https:..)", () => {
  expect(findExternalRefs("a{background:url(https://fonts.example/f.woff2)}")).toEqual([
    "https://fonts.example/f.woff2",
  ]);
});

test("@import", () => {
  expect(findExternalRefs('@import "http://x.example/a.css";')).toEqual(["http://x.example/a.css"]);
  expect(findExternalRefs("@import url(https://x.example/b.css);")).toEqual([
    "https://x.example/b.css",
  ]);
});

test("local refs pass", () => {
  const html =
    '<script type="module" src="/assets/index-abc.js"></script><link href="./a.css"><a href="#top">';
  expect(findExternalRefs(`${html} a{background:url(/img.png)} @import "./b.css";`)).toEqual([]);
});

test("SVG namespace string passes", () => {
  expect(findExternalRefs('const ns="http://www.w3.org/2000/svg";')).toEqual([]);
});
