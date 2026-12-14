import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import { Ids } from "./Ids";

const html = (text: string) => renderToString(<Ids text={text} />);

test("plain text is unchanged", () => {
  expect(html("Waits until the review is done.")).toBe("Waits until the review is done.");
});

test("an item id gets a copy button after it", () => {
  expect(html("Lets it_0123456789 enter round 2.")).toBe(
    'Lets <span class="px-copyable">it_0123456789<button type="button" class="px-copy" aria-label="Copy it_0123456789"></button></span> enter round 2.',
  );
});

test("a terminal handle is a terminal link with its copy button", () => {
  const s = html("Abandoned by term_8ca9cf0a-1 now");
  expect(s).toContain('aria-label="Focus terminal term_8ca9cf0a-1"');
  expect(s).toContain('aria-label="Copy term_8ca9cf0a-1"');
});

test("a short commit with a digit and a letter is copyable, a plain word is not", () => {
  expect(html("Merged 4e1b9c0")).toContain('aria-label="Copy 4e1b9c0"');
  expect(html("Merged deadbee")).not.toContain("Copy");
});

test("an id inside a longer word and a quoted reason stay plain", () => {
  expect(html("split_it_0123456789 done")).not.toContain("Copy");
  expect(html("“Superseded by it_0123456789.”")).not.toContain("Copy");
});
