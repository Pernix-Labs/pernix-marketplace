import { readFileSync } from "node:fs";
import { renderToString } from "preact-render-to-string";
import { describe, expect, test } from "vitest";
import type { AssigneeView, FlagKind, Status } from "../api";
import { AgentTag, Assignee, type Who, whoTip, whoVisible } from "./Assignee";
import { Avatar } from "./Avatar";
import { Breadcrumb } from "./Breadcrumb";
import { Checkbox } from "./Checkbox";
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
  test.each(["claude", "codex", "antigravity"])("%s shows its logo", (a) => {
    expect(renderToString(<Avatar name={a} agent={a} size="sm" />)).toContain(
      `src="/agents/${a}.png"`,
    );
  });
  test("opencode is the masked mark", () => {
    expect(renderToString(<Avatar name="opencode" agent="opencode" />)).toContain(
      "px-avatar--opencode",
    );
  });
  test("others get a neutral letter tile", () => {
    expect(renderToString(<Avatar name="gemini" agent="gemini" />)).toMatch(
      /px-avatar--other[^>]*data-i="G"/,
    );
    expect(renderToString(<Avatar name="x" agent="constructor" />)).toContain("px-avatar--other");
  });
});

describe("whoVisible and whoTip", () => {
  test.each<[string, Who, string, string]>([
    [
      "logo agent with model",
      { agent: "claude", model: "claude-opus-5-5" },
      "Opus 5.5",
      "Claude, Opus 5.5",
    ],
    ["logo agent without model", { agent: "codex" }, "Codex", "Codex"],
    [
      "unknown agent",
      { agent: "aider", model: "deepseek-r1" },
      "aider · deepseek-r1",
      "aider, deepseek-r1",
    ],
    [
      "foreman",
      { agent: "claude", model: "claude-opus-5-5", foreman: true },
      "Foreman",
      "Foreman, Claude, Opus 5.5",
    ],
    ["human", "human", "You", "You"],
    ["no agent", null, "No agent", "No agent"],
    ["agy", { agent: "agy" }, "Antigravity", "Antigravity"],
  ])("%s", (_, who, visible, tip) => {
    expect(whoVisible(who)).toBe(visible);
    expect(whoTip(who)).toBe(tip);
  });
});

describe("AgentTag", () => {
  test("effort renders bars with their tooltip", () => {
    const html = renderToString(<AgentTag who={{ agent: "claude" }} effort="high" />);
    expect(html).toContain('title="Effort high"');
    expect(html).toContain("<svg");
  });
  test("md keeps the agent name on line 2 when line 1 is only the model", () => {
    const html = renderToString(
      <AgentTag who={{ agent: "codex", model: "gpt-5-codex" }} size="md" />,
    );
    expect(html).toContain('<span class="px-agent__name">GPT-5 Codex</span>');
    expect(html).toContain('<span class="px-agent__agent">Codex</span>');
  });
  test("an effort outside the levels renders its word", () => {
    const html = renderToString(<AgentTag who={{ agent: "codex" }} effort="minimal" />);
    expect(html).toContain('<span class="px-agent__word">minimal</span>');
  });
});

describe("Assignee", () => {
  test("logo agent shows the model only", () => {
    const html = renderToString(<Assignee assignee={agent("claude")} />);
    expect(html).toContain("/agents/claude.png");
    expect(html).toContain('<span class="px-agent__name">Opus 5.5</span>');
  });
  test("human is You", () => {
    const html = renderToString(<Assignee assignee="human" />);
    expect(html).toContain(
      '<span class="px-avatar px-avatar--sm" role="img" aria-label="You" data-i="Y"></span>',
    );
    expect(html).toContain(">You</span>");
  });
  test("none is a dashed avatar and No agent", () => {
    const html = renderToString(<Assignee assignee="none" />);
    expect(html).toContain("px-avatar--empty");
    expect(html).toContain(">No agent</span>");
  });
  test("full density with a term renderer: the handle is a terminal link", () => {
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
      '<span class="px-agent__handle"><button type="button" class="px-link">term_8ca9cf</button>' +
        "</span>",
    );
  });
  test.each(["working", "idle", "blocked", "gone"] as const)(
    "live %s: dot on the tile and the state in the screen reader name",
    (live) => {
      const html = renderToString(<Assignee assignee={agent("claude")} live={live} />);
      expect(html).toContain(`<span class="px-agent__dot px-agent__dot--${live}"></span>`);
      expect(html).toContain(`Claude, Opus 5.5, ${live}</span>`);
    },
  );
  test("live unknown or absent: no dot (DV11)", () => {
    for (const live of ["unknown", undefined] as const) {
      const html = renderToString(<Assignee assignee={agent("claude")} live={live} />);
      expect(html).not.toContain("px-agent__dot");
    }
  });
  test("dot colours come from the design tokens", () => {
    const css = readFileSync(new URL("./atoms.css", import.meta.url), "utf8");
    expect(css).toMatch(/\.px-agent__dot \{[^}]*background: var\(--positive-600\)/);
    expect(css).toMatch(
      /\.px-agent__dot--idle \{[^}]*box-shadow: inset 0 0 0 1\.5px var\(--ink-2\)/,
    );
    expect(css).toMatch(/\.px-agent__dot--blocked \{\s*background: var\(--caution-600\)/);
    expect(css).toMatch(/\.px-agent__dot--gone \{\s*background: var\(--negative-600\)/);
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
