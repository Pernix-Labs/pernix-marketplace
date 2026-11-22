import { renderToString } from "preact-render-to-string";
import { describe, expect, test } from "vitest";
import { BottomSheet } from "./BottomSheet";
import { Connection } from "./Connection";
import { Dialog } from "./Dialog";
import { IconButton } from "./IconButton";
import { NavItem } from "./NavItem";

const noop = () => {};

test("IconButton carries its label as aria-label", () => {
  const html = renderToString(<IconButton icon="close" label="Close" />);
  expect(html).toContain('aria-label="Close"');
  expect(html).toContain('aria-hidden="true"');
});

describe.each([
  ["Dialog", Dialog],
  ["BottomSheet", BottomSheet],
] as const)("%s", (_, Modal) => {
  test("is a labelled modal dialog", () => {
    const html = renderToString(<Modal title="Your session ended" onClose={noop} />);
    expect(html).toContain('role="dialog"');
    expect(html).toContain('aria-modal="true"');
    const id = html.match(/aria-labelledby="([^"]+)"/)?.[1];
    expect(id).toBeTruthy();
    expect(html).toMatch(new RegExp(`<h2 id="${id}"[^>]*>Your session ended</h2>`));
    expect(html).toContain('aria-label="Close"');
  });
});

test.each([
  ["connected", "pernixd"],
  ["reconnecting", "Reconnecting…"],
  ["offline", "pernixd offline"],
] as const)("Connection %s renders its word", (state, word) => {
  expect(renderToString(<Connection state={state} />)).toContain(`${word}</span>`);
});

test("NavItem marks the active destination", () => {
  expect(renderToString(<NavItem href="/board" icon="board" label="Board" active />)).toContain(
    'aria-current="page"',
  );
  expect(renderToString(<NavItem href="/board" icon="board" label="Board" />)).not.toContain(
    "aria-current",
  );
});

test("NavItem folds the count into its name", () => {
  const html = renderToString(
    <NavItem href="/needs-you" icon="inbox" label="Needs you" count={7} />,
  );
  expect(html).toContain('<span class="px-sr-only">, 7 waiting</span>');
});
