import { renderToString } from "preact-render-to-string";
import { expect, test, vi } from "vitest";
import { PathLink } from "./PathLink";

const copy = vi.hoisted(() => vi.fn());
vi.mock("./copy", () => ({ copyWithTip: copy }));

test("a button named Copy path <p> with the path as its text", () => {
  expect(renderToString(<PathLink path="/w/spec-4.1" />)).toBe(
    '<button type="button" class="px-link px-link--mono" aria-label="Copy path /w/spec-4.1">/w/spec-4.1</button>',
  );
});

test("click copies the exact path anchored to the button", () => {
  const vnode = PathLink({ path: "/w/a b.md" }) as { props: { onClick: (e: unknown) => void } };
  const el = {};
  vnode.props.onClick({ currentTarget: el });
  expect(copy).toHaveBeenCalledWith(el, "/w/a b.md");
});
