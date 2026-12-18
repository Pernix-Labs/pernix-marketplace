import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import { Context } from "./Context";

test("a note shows its title, machine and text, and no path or link", () => {
  const html = renderToString(
    <Context
      context={[
        {
          id: "pe_0000000001",
          note: "Run bin/pnpm.mjs\nwith node 22.",
          machine: "mac-1",
          why: "pnpm does not start",
          by: "human",
          at: 1,
        },
      ]}
    />,
  );
  const text = html.replace(/<[^>]+>/g, "|");
  expect(text).toContain("pnpm does not start");
  expect(text).toContain("Only on mac-1");
  expect(text).toContain("Run bin/pnpm.mjs\nwith node 22.");
  expect(html).not.toContain("px-proj__mono");
});
