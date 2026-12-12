import { expect, test } from "vitest";
import { loads } from "./localOnly";

test.each([
  "url(/x)",
  'URL( "/x" )',
  "url(/x) var(--c)",
  "url(#a), url(/x)",
  'image-set("#a" 1x, "/x" 1x)',
  '-webkit-image-set("/x" 1x)',
  "cross-fade(url(#a), red)",
  'src("/x")',
  "u\\72l(/x)",
  "url(#a\\)/x)",
  '@import "/x"',
])("loads: %s", (css) => expect(loads(css)).toBe(true));

test.each(["red", "url(#arrow)", "url( '#arrow' )", "translate(3, 4)", "var(--c)", "#a1b2c3"])(
  "stays: %s",
  (css) => expect(loads(css)).toBe(false),
);
