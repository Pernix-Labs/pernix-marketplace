import { readFileSync } from "node:fs";
import { renderToString } from "preact-render-to-string";
import { describe, expect, test } from "vitest";
import type { AssigneeView, DocGate, FlagKind, Status } from "../api";
import { Assignee } from "./Assignee";
import { Avatar } from "./Avatar";
import { Breadcrumb } from "./Breadcrumb";
import { Checkbox } from "./Checkbox";
import { DocPips } from "./DocPips";
import { FlagChip } from "./FlagChip";
import { StatusChip } from "./StatusChip";
import { Tabs } from "./Tabs";
import { Textarea } from "./Textarea";
import { TextField } from "./TextField";
import { TypeChip } from "./TypeChip";

const noop = () => {};
const agent = (name: string): AssigneeView => ({
  agent: { handle: "term_8ca9cf", agent: name, model: "opus-5.5" },
});

test.each<Status>([
  "draft",
  "planned",
  "specifying",
  "in-progress",
  "code-review",
  "qa",
  "pr",
  "done",
  "abandoned",
])("StatusChip %s is a word-only chip", (s) => {
  expect(renderToString(<StatusChip status={s} label="Word" />)).toBe(
    `<span class="px-status px-status--${s}">Word</span>`,
  );
});

test.each<FlagKind>([
  "tampered",
  "attention",
  "waiting-human",
  "waiting-foreman",
  "blocked",
  "paused",
])("FlagChip %s carries a dot, its label and age", (k) => {
  const html = renderToString(<FlagChip kind={k} label="Blocked" age="3h" />);
  expect(html).toContain(`class="px-flag px-flag--${k}"`);
  expect(html).toContain('<span class="px-flag__dot" aria-hidden="true"></span>Blocked');
  expect(html).toContain('<span class="px-flag__age">3h</span>');
});

test("DocPips draws R D C T from data-i with each gate", () => {
  const gates: DocGate[] = ["approved", "pending-review", "missing", "draft"];
  const html = renderToString(<DocPips gates={gates} label="Design waits on you" />);
  expect(html).toContain('aria-label="Design waits on you"');
  expect(html).toContain(
    '<span class="px-pip px-pip--approved" data-i="R" aria-hidden="true"></span>',
  );
  expect(html).toContain(
    '<span class="px-pip px-pip--pending-review" data-i="D" aria-hidden="true"></span>',
  );
  expect(html).toContain(
    '<span class="px-pip px-pip--missing" data-i="C" aria-hidden="true"></span>',
  );
  expect(html).toContain(
    '<span class="px-pip px-pip--draft" data-i="T" aria-hidden="true"></span>',
  );
});

test.each(["task", "spec"] as const)("TypeChip %s", (t) => {
  expect(renderToString(<TypeChip type={t} label="Spec" />)).toBe(
    `<span class="px-type px-type--${t}">Spec</span>`,
  );
});

describe("Avatar", () => {
  test("human keeps the letter circle", () => {
    expect(renderToString(<Avatar name="octo" />)).toBe(
      '<span class="px-avatar px-avatar--md" role="img" aria-label="octo" data-i="O"></span>',
    );
  });
  test.each(["claude", "antigravity"])("%s shows its logo", (a) => {
    expect(renderToString(<Avatar name={a} agent={a} size="sm" />)).toContain(
      `src="/agents/${a}.png"`,
    );
  });
  test("opencode is the masked mark", () => {
    expect(renderToString(<Avatar name="opencode" agent="opencode" />)).toContain(
      "px-avatar--opencode",
    );
  });
  test("codex gets its colour tile, others a neutral tile", () => {
    expect(renderToString(<Avatar name="codex" agent="codex" />)).toMatch(
      /px-avatar--codex[^>]*data-i="C"/,
    );
    expect(renderToString(<Avatar name="gemini" agent="gemini" />)).toMatch(
      /px-avatar--other[^>]*data-i="G"/,
    );
    expect(renderToString(<Avatar name="x" agent="constructor" />)).toContain("px-avatar--other");
  });
});

describe("Assignee", () => {
  test("logo agent shows the model only", () => {
    const html = renderToString(<Assignee assignee={agent("claude")} />);
    expect(html).toContain("/agents/claude.png");
    expect(html).toContain('<span class="px-assignee__name">opus-5.5</span>');
  });
  test("letter agent shows agent · model", () => {
    const html = renderToString(<Assignee assignee={agent("codex")} />);
    expect(html).toContain("px-avatar--codex");
    expect(html).toContain(">codex · opus-5.5</span>");
  });
  test("human is You", () => {
    const html = renderToString(<Assignee assignee="human" />);
    expect(html).toContain(
      '<span class="px-avatar px-avatar--sm" role="img" aria-label="You" data-i="Y"></span>',
    );
    expect(html).toContain(">You</span>");
  });
  test("none is a dashed avatar and Unassigned", () => {
    const html = renderToString(<Assignee assignee="none" />);
    expect(html).toContain("px-avatar--empty");
    expect(html).toContain("px-assignee--none");
    expect(html).toContain(">Unassigned</span>");
  });
  test("full density adds the handle", () => {
    const html = renderToString(<Assignee assignee={agent("claude")} full />);
    expect(html).toContain("px-assignee--full");
    expect(html).toContain("px-avatar--md");
    expect(html).toContain('<span class="px-assignee__detail">');
    expect(html).toContain('class="px-link px-link--mono"');
  });
  test("full density with a term renderer: the handle is a terminal link with a copy button", () => {
    const html = renderToString(
      <Assignee
        assignee={agent("claude")}
        full
        term={(h) => (
          <button type="button" class="px-link">
            {h}
          </button>
        )}
      />,
    );
    expect(html).toContain(
      '<span class="px-assignee__detail"><button type="button" class="px-link">term_8ca9cf</button></span>',
    );
  });
  test.each(["working", "idle", "blocked", "gone"] as const)(
    "live %s: dot on the avatar and the state word for screen readers",
    (live) => {
      const html = renderToString(<Assignee assignee={agent("claude")} live={live} />);
      expect(html).toContain(
        `<span class="px-assignee__dot px-assignee__dot--${live}"></span></span>`,
      );
      expect(html).toContain(`<span class="px-sr-only">${live}</span>`);
    },
  );
  test("live unknown or absent: no dot, no state word (DV11)", () => {
    for (const live of ["unknown", undefined] as const) {
      const html = renderToString(<Assignee assignee={agent("claude")} live={live} />);
      expect(html).not.toContain("px-assignee__dot");
      expect(html).not.toContain("px-sr-only");
    }
  });
  test("dot colours come from the design tokens", () => {
    const css = readFileSync(new URL("./atoms.css", import.meta.url), "utf8");
    expect(css).toMatch(/\.px-assignee__dot \{[^}]*background: var\(--positive-600\)/);
    expect(css).toMatch(/\.px-assignee__dot--idle \{\s*background: var\(--ink-3\)/);
    expect(css).toMatch(/\.px-assignee__dot--blocked \{\s*background: var\(--caution-600\)/);
    expect(css).toMatch(/\.px-assignee__dot--gone \{\s*background: var\(--negative-600\)/);
  });
});

test("Tabs mark the active tab and show counts", () => {
  const html = renderToString(
    <Tabs
      label="Item"
      tabs={[
        { href: "/items/a", label: "Overview", active: true },
        { href: "/items/a/history", label: "History", count: 4 },
      ]}
    />,
  );
  expect(html).toContain('aria-label="Item"');
  expect(html).toMatch(/href="\/items\/a" aria-current="page"/);
  expect(html).toContain('<span class="px-tabs__count">4</span>');
  // Shell tab bar owns .px-tab*; the atom must not reuse it.
  expect(html).not.toMatch(/px-tab[_"]/);
  expect(html.match(/aria-current/g)).toHaveLength(1);
});

test("Breadcrumb links each step and ends on the current id", () => {
  const html = renderToString(
    <Breadcrumb
      items={[
        { label: "Board", href: "/board" },
        { label: "pernix", href: "/projects/pernix" },
        { label: "it_3f9a01c2d4" },
      ]}
    />,
  );
  expect(html).toContain('<a href="/board">Board</a>');
  expect(html).toContain('<a href="/projects/pernix">pernix</a>');
  expect(html).toContain(
    '<span class="px-crumbs__current" aria-current="page">it_3f9a01c2d4</span>',
  );
  expect(html.match(/<svg/g)).toHaveLength(2);
});

test("Breadcrumb step without href is plain text, not a link", () => {
  const html = renderToString(
    <Breadcrumb
      items={[{ label: "Board", href: "/board" }, { label: "twin" }, { label: "it_1" }]}
    />,
  );
  expect(html).toContain('<span class="px-crumbs__step">twin<svg');
  expect(html.match(/<a /g)).toHaveLength(1);
});

test("Breadcrumb keys stay unique when labels repeat", () => {
  const nav = Breadcrumb({
    items: [{ label: "Projects", href: "/projects" }, { label: "Projects" }],
  }) as { props: { children: { key: unknown }[] } };
  const keys = nav.props.children.map((c) => c.key);
  expect(new Set(keys).size).toBe(keys.length);
});

test("Checkbox wraps a native input with its label", () => {
  const html = renderToString(<Checkbox label="Code Review" checked onChange={noop} />);
  expect(html).toMatch(/<label class="px-check"><input type="checkbox" class="px-sr-only" checked/);
  expect(html).toContain("</span>Code Review</label>");
});

describe("TextField and Textarea", () => {
  test("label is tied to the input and the helper describes it", () => {
    const html = renderToString(<TextField label="Title" helper="Up to 120 characters." />);
    const id = html.match(/<input[^>]* id="([^"]+)"/)?.[1];
    expect(id).toBeTruthy();
    expect(html).toContain(`for="${id}"`);
    expect(html).toContain(`aria-describedby="${id}-help"`);
    expect(html).toContain("px-field--md");
    expect(html).toContain(">Up to 120 characters.</div>");
  });
  test("error replaces the helper and marks the field", () => {
    const html = renderToString(<TextField label="Title" helper="h" error="Title is required." />);
    expect(html).toContain("px-field--error");
    expect(html).toContain('aria-invalid="true"');
    expect(html).toContain(">Title is required.</div>");
  });
  test("read-only shows the lock", () => {
    const html = renderToString(<TextField label="Title" readOnly size="touch" />);
    expect(html).toContain("px-field--readonly");
    expect(html).toContain("px-field--touch");
    expect(html).toContain("<svg");
  });
  test("Textarea takes the area sizes", () => {
    const html = renderToString(<Textarea label="Description" size="tall" disabled />);
    expect(html).toContain("px-field--tall px-field--area px-field--disabled");
    expect(html).toContain("<textarea");
  });
});
