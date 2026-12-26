import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { renderToString } from "preact-render-to-string";
import { describe, expect, test, vi } from "vitest";
import { Banner } from "./Banner";
import { BottomSheet } from "./BottomSheet";
import { Connection } from "./Connection";
import { Copyable } from "./Copyable";
import { LIVE_ATTR } from "./copy";
import { Dialog, inertOutside, restoreTarget, startTarget } from "./Dialog";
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
  test("a copyable id in the heading does not join the dialog's name", () => {
    const html = renderToString(
      <Modal
        title="Move it_0123456789 to Done?"
        heading={
          <>
            Move <Copyable text="it_0123456789">it_0123456789</Copyable> to Done?
          </>
        }
        onClose={noop}
      />,
    );
    expect(html).toContain('aria-label="Move it_0123456789 to Done?"');
    expect(html).toContain('aria-label="Copy it_0123456789"');
  });
  test("is a labelled modal dialog", () => {
    const html = renderToString(<Modal title="Your session ended" onClose={noop} />);
    expect(html).toContain('role="dialog"');
    expect(html).toContain('aria-modal="true"');
    expect(html).toMatch(/aria-label="Your session ended"|aria-labelledby="[^"]+"/);
    expect(html).toMatch(/<h2 (id="[^"]+" )?class="px-dialog__title">Your session ended<\/h2>/);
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
  expect(html).toContain('aria-label="Needs you, 7 waiting"');
});

test("BottomSheet stacks the Dialog footer with the primary action on top", () => {
  const css = readFileSync(fileURLToPath(new URL("./ui.css", import.meta.url)), "utf8");
  const foot = css.slice(
    css.indexOf(".px-sheet__foot {"),
    css.indexOf("}", css.indexOf(".px-sheet__foot {")),
  );
  expect(foot).toContain("flex-direction: column;");
  const html = renderToString(
    <BottomSheet
      title="Delete"
      onClose={noop}
      footer={[<span>Cancel</span>, <span>Delete</span>]}
    />,
  );
  expect(html.indexOf(">Delete</span>")).toBeLessThan(html.indexOf("Cancel"));
});

test("initialFocus close takes the modal's own Close over its footer primary", () => {
  const close = { matches: () => false };
  const primary = {};
  const root = {
    contains: () => false,
    querySelector: (sel: string) => (sel.includes('aria-label="Close"') ? close : primary),
    querySelectorAll: () => [close],
  };
  vi.stubGlobal("document", { activeElement: { id: "opener" } });
  try {
    expect(startTarget(root as unknown as HTMLElement, "close")).toBe(close);
    expect(startTarget(root as unknown as HTMLElement)).toBe(primary);
  } finally {
    vi.unstubAllGlobals();
  }
});

test("contentHeight adds the content-height class to the dialog and the sheet", () => {
  expect(renderToString(<Dialog title="Chat" contentHeight onClose={noop} />)).toContain(
    "px-dialog--content",
  );
  expect(renderToString(<BottomSheet full contentHeight title="Chat" onClose={noop} />)).toContain(
    "px-sheet px-sheet--full px-sheet--content",
  );
  expect(renderToString(<Dialog title="Chat" onClose={noop} />)).not.toContain("--content");
});

test("Toast Info and Banner Info use the info icon", () => {
  const d = `d="${ICONS.info.d}"`;
  expect(renderToString(<Toast tone="info">Copied</Toast>)).toContain(d);
  expect(renderToString(<Banner tone="info" title="Edited on two machines" />)).toContain(d);
  expect(renderToString(<Banner tone="warning" title="Paused" />)).not.toContain(d);
});

test("Banner Sealed: sealed tone class and seal icon", () => {
  const s = renderToString(<Banner tone="sealed" title="Done · sealed 14 Nov" />);
  expect(s).toContain("px-banner--sealed");
  expect(s).toContain(`d="${ICONS.seal.d}"`);
});

test("Banner action: beside the text on desktop, under it on mobile", () => {
  const act = <button type="button">Retry</button>;
  const desk = renderToString(<Banner tone="error" title="T" action={act} />);
  expect(desk).toMatch(/<\/div><button[^>]*>Retry<\/button><\/div>$/);
  const mob = renderToString(<Banner tone="error" title="T" size="mobile" action={act} />);
  expect(mob).toContain(
    '<div class="px-banner__action"><button type="button">Retry</button></div></div></div>',
  );
});

test("modal inerts its outside siblings but not the toast host", () => {
  class El {
    inert = false;
    parentElement: El | null = null;
    children: El[] = [];
    attrs = new Set<string>();
    constructor(readonly cls = "") {}
    classList = { contains: (c: string) => this.cls === c };
    hasAttribute = (name: string) => this.attrs.has(name);
    add(...kids: El[]) {
      for (const k of kids) k.parentElement = this;
      this.children.push(...kids);
      return this;
    }
  }
  const body = new El();
  const dialog = new El("px-dialog");
  const scrim = new El("px-scrim").add(dialog);
  const header = new El("px-header");
  const toasts = new El("px-toasts");
  const live = new El("px-sr-only");
  live.attrs.add(LIVE_ATTR);
  body.add(new El("px-shell").add(header, new El("main"), scrim, toasts, live));
  vi.stubGlobal("HTMLElement", El);
  vi.stubGlobal("document", { body });
  try {
    const got = inertOutside(dialog as unknown as HTMLElement) as unknown as El[];
    expect(got.map((e) => e.cls)).toEqual(["px-header", "main"]);
    expect(toasts.inert).toBe(false);
    expect(live.inert).toBe(false);
  } finally {
    vi.unstubAllGlobals();
  }
});

test("Dialog lg and the full-height sheet carry their size classes", () => {
  expect(renderToString(<Dialog size="lg" title="Design" onClose={noop} />)).toContain(
    'class="px-dialog px-dialog--lg"',
  );
  expect(renderToString(<BottomSheet full title="Design" onClose={noop} />)).toContain(
    'class="px-sheet px-sheet--full"',
  );
  expect(renderToString(<BottomSheet title="Design" onClose={noop} />)).toContain(
    'class="px-sheet"',
  );
});

test("focus restore: opener, else the main h1, else main (R4.3)", () => {
  const h1 = { id: "h1" };
  const main = { id: "main", querySelector: vi.fn((): unknown => h1) };
  const body = { isConnected: true };
  vi.stubGlobal("document", {
    body,
    getElementById: (id: string) => (id === "main" ? main : null),
  });
  try {
    const opener = { isConnected: true } as unknown as HTMLElement;
    expect(restoreTarget(opener)).toBe(opener);
    expect(restoreTarget({ isConnected: false } as unknown as HTMLElement)).toBe(h1);
    expect(restoreTarget(body as unknown as HTMLElement)).toBe(h1);
    expect(restoreTarget(null)).toBe(h1);
    expect(main.querySelector).toHaveBeenCalledWith('h1[tabindex="-1"]');
    main.querySelector.mockReturnValue(null);
    expect(restoreTarget(null)).toBe(main);
  } finally {
    vi.unstubAllGlobals();
  }
});

test("modal open focus: a child that focused itself keeps it, else the first focusable", () => {
  const close = { matches: () => false };
  const item = {};
  const root = {
    contains: (n: unknown) => n === item || n === close,
    querySelector: () => null,
    querySelectorAll: () => [close],
  };
  vi.stubGlobal("document", { activeElement: item });
  try {
    expect(startTarget(root as unknown as HTMLElement)).toBe(null);
    vi.stubGlobal("document", { activeElement: { id: "opener" } });
    expect(startTarget(root as unknown as HTMLElement)).toBe(close);
  } finally {
    vi.unstubAllGlobals();
  }
});
