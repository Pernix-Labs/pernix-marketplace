import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import { charterView } from "../../e2e/fake/fixtures";
import { label } from "../ui/TermLink";
import { Version } from "./Charter";
import { versionText } from "./text";

const H = "term_0b1c2d3e-4f50-6172-8394-a5b6c7d8e9f0";

test("C8, R1.1: a charter version row shows its handle as a TermLink", () => {
  const c = charterView(2, {
    by: { agent: { handle: H, agent: "claude", model: "opus", foreman: true } },
  });
  const html = renderToString(<Version c={c} />);
  expect(html).toContain(
    `<button type="button" class="px-link px-link--mono" aria-label="${label(H)}" title="${H}">term_0b1c2d3e…</button>`,
  );
  expect(html.replace(/<[^>]+>/g, "")).toBe(versionText(c).replace(H, "term_0b1c2d3e…"));
  expect(renderToString(<Version c={charterView(1)} />)).not.toContain("<button");
});
