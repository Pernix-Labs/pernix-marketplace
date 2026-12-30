import { renderToString } from "preact-render-to-string";
import { describe, expect, test } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { DocGate, DocState, ItemView } from "../api";
import { DocTabPips } from "../docs/TabPips";
import { Tabs } from "../ui/Tabs";
import { Header } from "./Header";

const ID = "it_0123456789";
const ds = (gate: DocGate): DocState => ({
  gate,
  current: gate === "missing" ? null : `at_${gate}`,
  submittedAt: null,
  approval: null,
  changesOn: null,
});
const spec = (o: Partial<ItemView> = {}): ItemView => ({
  ...item(ID),
  type: "spec",
  status: "specifying",
  agent: "claude",
  docs: [ds("approved"), ds("pending-review"), ds("missing"), ds("draft")],
  ...o,
});
const header = (view: ItemView, mobile = false) =>
  renderToString(
    <Header
      view={view}
      mobile={mobile}
      canMove
      system={null}
      now={0}
      set={() => {}}
      fresh={async () => null}
    />,
  );
const pips = (view: ItemView) => renderToString(<DocTabPips view={view} />);

describe("header line", () => {
  test("desktop: Back, id, type and status open the line; no doc pips in the header", () => {
    const h = header(spec());
    const meta = h.slice(h.indexOf('class="px-ihead__meta"'), h.indexOf('class="px-ihead__h1"'));
    const at = (s: string) => meta.indexOf(s);
    expect(at('aria-label="Back"')).toBeGreaterThan(-1);
    expect(at('aria-label="Back"')).toBeLessThan(at('class="px-ihead__id"'));
    expect(at('class="px-ihead__id"')).toBeLessThan(at('class="px-type '));
    expect(at('class="px-type ')).toBeLessThan(at('class="px-status '));
    expect(h).not.toContain('class="px-pips"');
  });

  test("mobile: the line starts with the type icon, then the status; Back and id stay in MobileHeader", () => {
    const h = header(spec(), true);
    const meta = h.slice(h.indexOf('class="px-ihead__meta'), h.indexOf('class="px-ihead__h1"'));
    const type = meta.indexOf('role="img" aria-label="Spec"');
    expect(type).toBeGreaterThan(-1);
    expect(type).toBeLessThan(meta.indexOf('class="px-status '));
    expect(meta).not.toContain('class="px-ihead__id"');
    expect(meta).not.toContain('aria-label="Back"');
  });
});

describe("Docs tab pips", () => {
  test("a Spec: one link per doc, letter by doc kind, name is doc and gate", () => {
    const h = pips(spec());
    expect(h).toContain(
      '<a href="/items/it_0123456789/docs?doc=requirements" class="px-tabs__pip" aria-label="Requirements, approved"><span class="px-pip px-pip--approved" aria-hidden="true">R</span></a>',
    );
    expect(h).toContain('aria-label="Design, pending review"');
    expect(h).toContain('aria-label="Test cases, missing"');
    expect(h).toContain('aria-label="Tasks, draft"');
  });

  test("a Spec that skips QA: letter T keeps its own gate, not the third slot", () => {
    const h = pips(spec({ skips: ["qa"] }));
    expect(h).not.toContain("doc=test-cases");
    expect(h).toContain('aria-label="Tasks, draft"');
    expect(h).toContain('px-pip--draft" aria-hidden="true">T</span>');
  });

  test("a Task with QA shows only C; a Task without QA shows none", () => {
    const h = pips({
      ...item(ID),
      type: "task",
      needsQa: true,
      docs: [ds("missing"), ds("missing"), ds("approved"), ds("missing")],
    });
    expect(h).toContain('aria-label="Test cases, approved"');
    expect(h).toContain('px-pip--approved" aria-hidden="true">C</span>');
    expect(h).not.toContain("doc=requirements");
    expect(pips({ ...item(ID), type: "task", needsQa: false, docs: null })).toBe("");
  });

  test("the Docs link is never the parent of a pip link", () => {
    const h = renderToString(
      <Tabs
        label="Item"
        tabs={[
          {
            href: `/items/${ID}/docs`,
            label: "Docs",
            active: true,
            pips: <DocTabPips view={spec()} />,
          },
        ]}
      />,
    );
    expect(h.indexOf("</a>")).toBeLessThan(h.indexOf(`href="/items/${ID}/docs?doc=`));
    expect(h).toContain(`<a class="px-tabs__tab" href="/items/${ID}/docs" aria-current="page"`);
  });
});
