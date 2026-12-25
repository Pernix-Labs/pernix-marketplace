import { renderToString } from "preact-render-to-string";
import { afterEach, expect, test, vi } from "vitest";
import { AT, attachment, docBody, item, oneOff, spec } from "../../e2e/fake/fixtures";
import type { ItemView } from "../api";
import type { RenderedState } from "../docs/rendered";

const f = vi.hoisted(() => ({
  body: { state: "loading" } as RenderedState,
  asked: [] as unknown[],
}));
vi.mock("../docs/rendered", () => ({
  useRendered: (_: string, at: string | null) => {
    f.asked.push(at);
    return f.body;
  },
}));
vi.mock("../ui/media", () => ({ useMobile: () => false, isMac: () => false }));
// No DOM in this env: split the fixture's flat `<div data-l>` blocks like the browser parser would.
vi.stubGlobal(
  "DOMParser",
  class {
    parseFromString(html: string) {
      const children = [...html.matchAll(/<div data-l="([^"]*)">([\s\S]*?)<\/div>\n/g)].map(
        (m) => ({
          tagName: "DIV",
          getAttribute: () => m[1],
          innerHTML: m[2],
        }),
      );
      return { body: { children } };
    }
  },
);
const { AnnotateView } = await import("./AnnotateView");

const view = (v: ItemView, at: string) =>
  renderToString(<AnnotateView view={v} at={at} set={() => {}} fresh={async () => null} />);

afterEach(() => {
  f.body = { state: "loading" };
  f.asked = [];
});

test("unknown attachment: File not found + link to Overview, nothing fetched", () => {
  const h = view(spec, "at_missing");
  expect(h).toContain("File not found");
  expect(h).toContain(`href="/items/${spec.id}"`);
  expect(f.asked).toEqual([null]);
});

test("non-markdown: can't be annotated + download link", () => {
  const png = attachment({ id: "at_img", name: "shot.png", media: "png" });
  const h = view({ ...item("it_1"), attachments: [png] }, "at_img");
  expect(h).toContain("This file can't be annotated.");
  expect(h).toMatch(/href="[^"]*at_img[^"]*" download="shot.png"/);
  expect(f.asked).toEqual([null]);
});

test("markdown: one gutter button per fixture block", () => {
  f.body = { state: "ok", html: docBody("design.md"), lines: 12 };
  const h = view(spec, AT.design);
  expect(f.asked).toEqual([AT.design]);
  for (const [a, b] of [
    [1, 1],
    [3, 4],
    [6, 8],
    [10, 12],
  ])
    expect(h).toContain(`aria-label="Lines ${a} to ${b}" data-row`);
  expect(h.match(/class="px-annotate__gutter"/g)).toHaveLength(4);
  expect(h).toContain("<li>two</li>");
  expect(h).not.toMatch(/px-annotate__gutter"[^>]*disabled/);
});

test("spec doc: DocHead above the blocks, no custom title row", () => {
  const h = view(spec, AT.design);
  expect(h).toContain('aria-label="Spec docs"');
  expect(h).toContain("px-dochead__title");
  expect(h).not.toContain("px-annotate__file");
});

test("spec doc: Approve on the doc's current version only", () => {
  expect(view(spec, AT.design)).toContain(">Approve<");
  const old = attachment({ id: "at_old", name: "design.md", kind: { "spec-doc": "design" } });
  const h = view({ ...spec, attachments: [...spec.attachments, old] }, "at_old");
  expect(h).toContain("px-dochead__title");
  expect(h).not.toContain(">Approve<");
});

test("custom file: title row with name, detail and Close", () => {
  const h = view(oneOff, AT.file);
  expect(h).not.toContain('aria-label="Spec docs"');
  expect(h).toContain("plan.md");
  expect(h).toContain("Attachment · added by you · 400 B");
  expect(h).toMatch(new RegExp(`href="/items/${oneOff.id}"[^>]*>Close<`));
});

test("read-only: gutter buttons disabled, no Add note", () => {
  f.body = { state: "ok", html: docBody("plan.md"), lines: 12 };
  const h = view({ ...oneOff, writable: false }, AT.file);
  expect(h.match(/disabled/g)).toHaveLength(4);
  expect(h).toContain("another login");
  expect(h).not.toContain("Add note");
});
