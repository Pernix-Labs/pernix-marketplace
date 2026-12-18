import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import { Context } from "./Context";

test("a note shows its title, machine and text, and no path or link", () => {
  const html = renderToString(
    <Context
      context={[
        {
          id: "pe_0000000001",
          kind: "note",
          text: "Run bin/pnpm.mjs\nwith node 22.",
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

test("two notes that change one note name each other", () => {
  const note = (id: string) =>
    ({
      id,
      kind: "note",
      text: "x",
      replaces: "pe_0000000009",
      why: id,
      by: "human",
      at: 1,
    }) as const;
  const html = renderToString(<Context context={[note("pe_0000000001"), note("pe_0000000002")]} />);
  expect(html).toContain("Changed apart from pe_0000000002: merge into one note.");
  expect(html).toContain("Changed apart from pe_0000000001: merge into one note.");
});

test("a note has no Remove button, a link has one", () => {
  const html = renderToString(
    <Context
      context={[
        { id: "pe_0000000001", kind: "note", text: "x", why: "n", by: "human", at: 1 },
        { id: "pe_0000000002", kind: "link", link: "https://x.test", why: "l", by: "human", at: 1 },
      ]}
      remove={(c) => <span>{`Remove ${c.id}`}</span>}
    />,
  );
  expect(html).not.toContain("Remove pe_0000000001");
  expect(html).toContain("Remove pe_0000000002");
});
