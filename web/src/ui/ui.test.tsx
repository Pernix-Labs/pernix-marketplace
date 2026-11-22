import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { renderToString } from "preact-render-to-string";
import { describe, expect, test } from "vitest";
import { Banner } from "./Banner";
import { BottomSheet } from "./BottomSheet";
import { Connection } from "./Connection";
import { Dialog } from "./Dialog";
import { IconButton } from "./IconButton";
import { ICONS } from "./icons";
import { NavItem } from "./NavItem";
import { Toast } from "./Toast";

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

test("BottomSheet stacks the Dialog footer with the primary action on top", () => {
  const css = readFileSync(fileURLToPath(new URL("./ui.css", import.meta.url)), "utf8");
  const foot = css.slice(
    css.indexOf(".px-sheet__foot {"),
    css.indexOf("}", css.indexOf(".px-sheet__foot {")),
  );
  expect(foot).toContain("flex-direction: column-reverse");
  const html = renderToString(
    <BottomSheet
      title="Delete"
      onClose={noop}
      footer={[<span>Cancel</span>, <span>Delete</span>]}
    />,
  );
  expect(html.indexOf("Cancel")).toBeLessThan(html.indexOf(">Delete</span>"));
});

test("Toast Info and Banner Info use the info icon", () => {
  const d = `d="${ICONS.info.d}"`;
  expect(renderToString(<Toast tone="info">Copied</Toast>)).toContain(d);
  expect(renderToString(<Banner tone="info" title="Edited on two machines" />)).toContain(d);
  expect(renderToString(<Banner tone="warning" title="Paused" />)).not.toContain(d);
});
