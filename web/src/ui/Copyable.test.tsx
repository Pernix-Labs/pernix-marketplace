import { renderToString } from "preact-render-to-string";
import { expect, test, vi } from "vitest";
import { Copyable } from "./Copyable";

const copy = vi.hoisted(() => vi.fn());
vi.mock("./copy", () => ({ copyFrom: copy }));

const ID = "it_0000000001";

test("the copy button comes after the children and is named Copy <id>", () => {
  expect(renderToString(<Copyable text={ID}>{ID}</Copyable>)).toMatch(
    new RegExp(
      `^<span class="px-copyable">${ID}<button type="button" class="px-copy" aria-label="Copy ${ID}">`,
    ),
  );
});

test("a press copies exactly the id and stops at the button", () => {
  const el = Copyable({ text: ID, children: ID }) as unknown as {
    props: { children: { props: { onClick: (e: unknown) => void } }[] };
  };
  const btn = el.props.children[1];
  const stopPropagation = vi.fn();
  const target = {};
  btn.props.onClick({ currentTarget: target, stopPropagation });
  expect(stopPropagation).toHaveBeenCalledOnce();
  expect(copy).toHaveBeenCalledWith(target, ID);
});
