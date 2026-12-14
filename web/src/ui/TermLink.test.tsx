import { renderToString } from "preact-render-to-string";
import { beforeEach, expect, test, vi } from "vitest";
import { TERM_RE, TermLink } from "./TermLink";

const focus = vi.hoisted(() => vi.fn());
const copy = vi.hoisted(() => vi.fn());
vi.mock("../client/terminal", () => ({ focusTerminal: focus }));
vi.mock("./copy", () => ({ copyWithTip: copy, copyFrom: vi.fn() }));

const H = "term_0b1c2d3e-4f50-6172-8394-a5b6c7d8e9f0";
type Btn = { props: { onClick: (e: unknown) => Promise<void> } };
const click = (el: object) =>
  (TermLink({ handle: H }) as unknown as { props: { children: Btn } }).props.children.props.onClick(
    {
      currentTarget: el,
    },
  );

beforeEach(() => {
  focus.mockReset();
  copy.mockReset();
});

test("a link-styled button named Focus terminal <h> with the handle as its text, and a copy button after it", () => {
  const out = renderToString(<TermLink handle={H} />);
  expect(out).toContain(
    `<span class="px-copyable"><button type="button" class="px-link px-link--mono" aria-label="Focus terminal ${H}">${H}</button>`,
  );
  expect(out).toContain(`<button type="button" class="px-copy" aria-label="Copy ${H}">`);
});

test("focus ok: no copy, no tip", async () => {
  focus.mockResolvedValue(true);
  await click({});
  expect(focus).toHaveBeenCalledWith(H);
  expect(copy).not.toHaveBeenCalled();
});

test("focus fails: copies the handle with the tooltip on the button", async () => {
  focus.mockResolvedValue(false);
  const el = {};
  await click(el);
  expect(copy).toHaveBeenCalledWith(el, H);
});

test("TERM_RE mirrors parse_handle: term_ + 1-43 of [0-9a-f-]", () => {
  expect(TERM_RE.test(H)).toBe(true);
  expect(TERM_RE.test("term_a")).toBe(true);
  expect(TERM_RE.test(`term_${"a".repeat(44)}`)).toBe(false);
  expect(TERM_RE.test("term_")).toBe(false);
  expect(TERM_RE.test("term_ABC")).toBe(false);
  expect(TERM_RE.test(`see ${H}`)).toBe(false);
});
