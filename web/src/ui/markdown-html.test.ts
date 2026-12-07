import { expect, test } from "vitest";
import { wrapTables } from "./MarkdownHtml";

/** The slice of the DOM wrapTables uses; the unit runner has no DOM. */
class Node {
  parentElement: Node | null = null;
  children: Node[] = [];
  attrs: Record<string, string> = {};
  className = "";
  tabIndex = -1;
  ownerDocument = { createElement: (tag: string) => new Node(tag) };
  constructor(public tagName: string) {}
  get classList() {
    return { contains: (c: string) => this.className.split(" ").includes(c) };
  }
  setAttribute(n: string, v: string) {
    this.attrs[n] = v;
  }
  append(c: Node) {
    c.parentElement = this;
    this.children.push(c);
    return this;
  }
  replaceWith(n: Node) {
    const p = this.parentElement as Node;
    p.children[p.children.indexOf(this)] = n;
    n.parentElement = p;
    this.parentElement = null;
  }
  querySelectorAll(tag: string): Node[] {
    return this.children.flatMap((c) => [
      ...(c.tagName === tag ? [c] : []),
      ...c.querySelectorAll(tag),
    ]);
  }
}

test("wrapTables: every table wrapped once in a labelled, focusable region; marks kept", () => {
  const root = new Node("div");
  const marked = new Node("table");
  marked.setAttribute("data-sl", "3-5");
  root.append(new Node("div").append(marked)).append(new Node("p")).append(new Node("table"));
  const wrap = () => wrapTables(root as unknown as ParentNode);
  wrap();
  wrap(); // a re-render must not double-wrap
  const tables = root.querySelectorAll("table");
  expect(tables).toHaveLength(2);
  for (const t of tables) {
    const w = t.parentElement as Node;
    expect(w.className).toBe("px-md__table");
    expect(w.tabIndex).toBe(0);
    expect(w.attrs).toEqual({ role: "region", "aria-label": "Table, scrolls sideways" });
    expect((w.parentElement as Node).className).not.toBe("px-md__table");
  }
  expect(root.querySelectorAll("div").filter((d) => d.className === "px-md__table")).toHaveLength(
    2,
  );
  expect(marked.attrs).toEqual({ "data-sl": "3-5" });
});
