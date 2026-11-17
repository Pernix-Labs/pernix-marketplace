import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import { App } from "./app";

test("App renders placeholder", () => {
  expect(renderToString(<App />)).toContain("Pernix");
});
