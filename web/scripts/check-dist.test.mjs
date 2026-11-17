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

test("srcset", () => {
  expect(findExternalRefs('<img srcset="/a.png 1x, https://cdn.example/b.png 2x">')).toEqual([
    "https://cdn.example/b.png",
  ]);
  expect(findExternalRefs("<img srcset='//cdn.example/a.png 480w, /b.png 800w'>")).toEqual([
    "//cdn.example/a.png",
  ]);
});

test("poster", () => {
  expect(findExternalRefs('<video poster="https://cdn.example/p.jpg">')).toEqual([
    "https://cdn.example/p.jpg",
  ]);
});

test("meta refresh", () => {
  expect(
    findExternalRefs('<meta http-equiv="refresh" content="0; url=https://x.example/">'),
  ).toEqual(["https://x.example/"]);
  expect(findExternalRefs(`<meta http-equiv="refresh" content="0;URL='//x.example/'">`)).toEqual([
    "//x.example/",
  ]);
  expect(findExternalRefs('<meta name="viewport" content="width=device-width">')).toEqual([]);
});

test("image-set", () => {
  expect(
    findExternalRefs('a{background:image-set("https://x.example/a.png" 1x, "/b.png" 2x)}'),
  ).toEqual(["https://x.example/a.png"]);
  expect(
    findExternalRefs("a{background:image-set(url(//x.example/a.png) 1x, url(/b.png) 2x)}"),
  ).toEqual(["//x.example/a.png"]);
});

test("SVG href and xlink:href", () => {
  expect(findExternalRefs('<image href="https://x.example/a.png"/>')).toEqual([
    "https://x.example/a.png",
  ]);
  expect(findExternalRefs('<use xlink:href="//x.example/s.svg#i"/>')).toEqual([
    "//x.example/s.svg#i",
  ]);
});

test("SVG xmlns passes", () => {
  const svg =
    '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><use href="#a"/></svg>';
  expect(findExternalRefs(svg)).toEqual([]);
});
