import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import { App } from "./app";
import { live } from "./live";

test("App renders the shell around the routed page", () => {
  live.state.set({ ...live.state.get(), conn: "ready" });
  const html = renderToString(<App />);
  expect(html).toContain("Skip to content");
  expect(html).toContain('<main id="main" tabindex="-1">');
  expect(html).toContain(">Board</h1>");
});
