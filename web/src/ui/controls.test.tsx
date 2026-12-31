import { readFileSync } from "node:fs";
import { renderToString } from "preact-render-to-string";
import { describe, expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import { Overview } from "../item/Overview";
import { Icon } from "./Icon";
import { IconButton } from "./IconButton";
import { MarkdownHtml, upgradeHandles, wrapTables } from "./MarkdownHtml";
import { Menu } from "./Menu";
import { Radio } from "./Radio";
import { Select, type SelectOption } from "./Select";
import { Toggle } from "./Toggle";

const noop = () => {};
const opts: SelectOption[] = [
  { value: "low", label: "Low" },
  { value: "high", label: "High" },
];
const count = (s: string, sub: string) => s.split(sub).length - 1;

describe("IconButton busy (R9.7)", () => {
  const name = "Resume agents, 2 agents are still stopping";

  test("busy stays focusable and named, with aria-disabled and aria-busy and no native disabled", () => {
    const s = renderToString(<IconButton icon="play" label={name} busy />);
    expect(s).toContain(`aria-label="${name}"`);
    expect(s).toContain('aria-disabled="true"');
    expect(s).toContain('aria-busy="true"');
    expect(s).not.toMatch(/ disabled[ >=]/);
    expect(s).toContain('<span class="px-edit__spin" aria-hidden="true"></span>');
    expect(s).not.toContain('class="px-icon"');
  });

  test("idle has no busy attributes and keeps its icon", () => {
    const s = renderToString(<IconButton icon="play" label="Resume agents" />);
    expect(s).not.toContain("aria-busy");
    expect(s).not.toContain("aria-disabled");
    expect(s).not.toContain("px-edit__spin");
    expect(s).toContain('class="px-icon"');
  });

  test("click does nothing while busy and reaches the handler when idle", () => {
    const onClick = vi.fn();
    type Probe = { props: { onClick: (e: { preventDefault: () => void }) => void } };
    const busy = IconButton({ icon: "play", label: name, busy: true, onClick }) as unknown as Probe;
    const preventDefault = vi.fn();
    busy.props.onClick({ preventDefault });
    expect(onClick).not.toHaveBeenCalled();
    expect(preventDefault).toHaveBeenCalled();

    const idle = IconButton({ icon: "play", label: name, onClick }) as unknown as Probe;
    idle.props.onClick({ preventDefault: vi.fn() });
    expect(onClick).toHaveBeenCalledTimes(1);
  });
});

describe("Select", () => {
  test("single: a menu button showing the value, label and helper wired", () => {
    const s = renderToString(
      <Select label="Effort" helper="How hard." options={opts} value="high" onChange={noop} />,
    );
    expect(s).toMatch(/<label class="px-field__label" for="([^"]+)">Effort<\/label>/);
    const id = s.match(/for="([^"]+)"/)?.[1];
    expect(s).toContain(`id="${id}"`);
    expect(s).toContain(`aria-describedby="${id}-help"`);
    expect(s).toContain('aria-haspopup="menu"');
    expect(s).toContain('aria-expanded="false"');
    expect(s).toContain('<span class="px-select__value">High</span>');
    expect(s).not.toContain("aria-readonly");
  });

  test("single: placeholder when empty, error marks invalid", () => {
    const s = renderToString(
      <Select
        label="Agent"
        placeholder="Choose an agent"
        error="Choose an agent."
        options={opts}
        value={null}
        onChange={noop}
      />,
    );
    expect(s).toContain("px-field--error");
    expect(s).toContain('aria-invalid="true"');
    expect(s).toContain(
      '<span class="px-select__value px-select__value--empty">Choose an agent</span>',
    );
  });

  test("mark is in the field's description, its full text read at the field", () => {
    const s = renderToString(
      <Select
        label="Effort"
        mark={{ short: "AI", full: "AI changed this" }}
        options={opts}
        value="high"
        onChange={noop}
      />,
    );
    const id = s.match(/for="([^"]+)"/)?.[1];
    expect(s).toContain(`aria-describedby="${id}-mark"`);
    expect(s).toContain(`<span id="${id}-mark" class="px-sr-only">AI changed this</span>`);
    expect(s).toContain('<span class="px-field__mark" aria-hidden="true">AI</span>');
  });

  test("leading avatar is decorative", () => {
    const s = renderToString(
      <Select label="Agent" avatar="claude" options={[]} value="claude" onChange={noop} />,
    );
    expect(s).toContain('<span class="px-select__avatar" aria-hidden="true">');
  });

  test("multiple: removable tokens per chosen value", () => {
    const s = renderToString(
      <Select
        label="Auto Approve"
        multiple
        options={opts}
        value={["low", "high"]}
        onChange={noop}
      />,
    );
    expect(count(s, 'class="px-token"')).toBe(2);
    expect(s).toContain('aria-label="Remove Low"');
    expect(s).toContain('aria-label="Remove High"');
    expect(s).toContain('aria-haspopup="menu"');
  });

  test("readOnly: lock, aria-readonly, no menu, no remove buttons", () => {
    const s = renderToString(
      <Select
        label="Auto Approve"
        multiple
        readOnly
        options={opts}
        value={["low"]}
        onChange={noop}
      />,
    );
    expect(s).toContain("px-field--readonly");
    expect(s).toContain('aria-readonly="true"');
    expect(s).not.toContain("aria-haspopup");
    expect(s).not.toContain("aria-expanded");
    expect(s).not.toContain("px-token__remove");
    expect(s).not.toContain("chevron");
    expect(s).toContain(renderToString(<Icon name="lock" />));
  });

  test("a disabled option is aria-disabled", () => {
    const s = renderToString(
      <Menu
        label="Project"
        groups={[{ items: [{ label: "orphan", disabled: true, onSelect: noop }] }]}
        onClose={noop}
        opener={{ current: null }}
      />,
    );
    expect(s).toContain('aria-disabled="true"');
  });

  test("an enabled option's helper is part of its accessible name (R14.1)", () => {
    const s = renderToString(
      <Menu
        label="Model"
        groups={[
          { items: [{ label: "Opus", helper: "Recommended for orchestration", onSelect: noop }] },
        ]}
        onClose={noop}
        opener={{ current: null }}
      />,
    );
    expect(s).toMatch(
      /<button[^>]*role="menuitem"(?![^>]*aria-disabled)[^>]*><span class="px-menu__text">Opus<span class="px-menu__helper">Recommended for orchestration<\/span>/,
    );
  });

  test("an item with an avatar shows its logo before the label", () => {
    const s = renderToString(
      <Menu
        label="Agent"
        groups={[{ items: [{ label: "Claude", avatar: "claude", onSelect: noop }] }]}
        onClose={noop}
        opener={{ current: null }}
      />,
    );
    expect(s).toMatch(
      /<button[^>]*role="menuitem"[^>]*><span class="px-menu__avatar" aria-hidden="true"><img [^>]*><\/span><span class="px-menu__text">Claude</,
    );
  });

  test("the chevron points up while open (02.3 Open)", () => {
    const css = readFileSync(new URL("./controls.css", import.meta.url), "utf8");
    expect(css).toMatch(
      /\.px-select\[aria-expanded="true"\] \.px-icon \{\s*transform: rotate\(180deg\);/,
    );
  });
});

describe("Radio", () => {
  test("fieldset with legend, the checked one and a disabled one", () => {
    const s = renderToString(
      <Radio
        label="Type"
        helper="Spec items get documents."
        options={[
          { value: "task", label: "Task" },
          { value: "spec", label: "Spec", disabled: true },
        ]}
        value="task"
        onChange={noop}
      />,
    );
    expect(s).toMatch(
      /^<fieldset class="px-radios" aria-describedby="[^"]+-help" role="radiogroup">/,
    );
    expect(s).toContain('<legend class="px-field__label">Type</legend>');
    expect(count(s, 'type="radio"')).toBe(2);
    expect(s).toMatch(/value="task" checked/);
    expect(s).toMatch(/value="spec" disabled/);
    expect(count(s, " checked")).toBe(1);
  });

  test("invalid and readOnly: aria-invalid and aria-readonly, never disabled", () => {
    const s = renderToString(
      <Radio
        label="Type"
        options={[{ value: "task", label: "Task" }]}
        value="task"
        invalid
        readOnly
        onChange={noop}
      />,
    );
    expect(s).toContain('role="radiogroup"');
    expect(s).toContain('aria-invalid="true"');
    expect(s).toContain('aria-readonly="true"');
    expect(s).not.toContain("disabled");
  });
});

describe("Toggle", () => {
  test.each([true, false])("switch aria-checked=%s, labelled and described", (on) => {
    const s = renderToString(
      <Toggle label="Auto Merge" description="Merges when green." checked={on} onChange={noop} />,
    );
    expect(s).toContain('role="switch"');
    expect(s).toContain(`aria-checked="${on}"`);
    const id = s.match(/aria-labelledby="([^"]+)"/)?.[1];
    expect(s).toContain(`<span id="${id}" class="px-toggle-row__label">Auto Merge</span>`);
    expect(s).toContain(`aria-describedby="${id}-d"`);
  });

  test("invalid and readOnly: aria-invalid and aria-readonly, never disabled", () => {
    const s = renderToString(
      <Toggle label="Auto Merge" checked invalid readOnly onChange={noop} />,
    );
    expect(s).toContain('aria-invalid="true"');
    expect(s).toContain('aria-readonly="true"');
    expect(s).not.toContain("disabled");
  });
});

describe("MarkdownHtml", () => {
  test("inserts the given HTML once", () => {
    const html = "<p>Hi <em>there</em></p>";
    const s = renderToString(<MarkdownHtml class="px-panel" html={html} />);
    expect(s).toBe(`<div class="px-panel px-md">${html}</div>`);
  });

  test("item description renders through it", () => {
    const html = "<p>Body <code>x</code></p>";
    const s = renderToString(
      <Overview
        view={{ ...item("PX-1"), descriptionHtml: html }}
        now={0}
        mobile
        set={() => {}}
        fresh={async () => null}
      />,
    );
    expect(s).toContain(`<div class="px-md">${html}</div>`);
    expect(count(s, html)).toBe(1);
  });
});

class Node {
  parent: Node | null = null;
  kids: (Node | string)[] = [];
  type = "";
  className = "";
  dataset: Record<string, string> = {};
  attrs: Record<string, string> = {};
  constructor(
    public tag: string,
    ...kids: (Node | string)[]
  ) {
    this.append(...kids);
  }
  append(...kids: (Node | string)[]) {
    for (const k of kids) {
      if (k instanceof Node) {
        k.parent?.kids.splice(k.parent.kids.indexOf(k), 1);
        k.parent = this;
      }
      this.kids.push(k);
    }
  }
  get textContent(): string {
    return this.kids.map((k) => (typeof k === "string" ? k : k.textContent)).join("");
  }
  all(tag: string): Node[] {
    return this.kids.flatMap((k) =>
      typeof k === "string" ? [] : [...(k.tag === tag ? [k] : []), ...k.all(tag)],
    );
  }
  querySelectorAll(sel: string) {
    return this.all(sel);
  }
  closest(sel: string): Node | null {
    const tags = sel.split(",").map((t) => t.trim());
    let n: Node | null = this;
    while (n && !tags.includes(n.tag)) n = n.parent;
    return n;
  }
  replaceWith(n: Node) {
    const p = this.parent as Node;
    p.kids[p.kids.indexOf(this)] = n;
    n.parent = p;
    this.parent = null;
  }
  setAttribute(k: string, v: string) {
    this.attrs[k] = v;
  }
  tabIndex = -1;
  ownerDocument = { createElement: (t: string) => new Node(t) };
  get parentElement() {
    return this.parent;
  }
  get classList() {
    return { contains: (c: string) => this.className.split(" ").includes(c) };
  }
}

describe("MarkdownHtml handle upgrade (C9, D3)", () => {
  const H = "term_0b1c2d3e-4f50-6172-8394-a5b6c7d8e9f0";
  test("only an inline code span that is exactly a handle becomes the TermLink button, once", () => {
    vi.stubGlobal("document", {
      createElement: (t: string) => new Node(t),
      createElementNS: (_: string, t: string) => new Node(t),
    });
    const inline = new Node("code", H);
    const fenced = new Node("code", H);
    const partial = new Node("code", `${H} x`);
    const prose = new Node("p", `ran in ${H} `, inline, " and ", partial);
    const root = new Node("div", prose, new Node("pre", fenced));
    upgradeHandles(root as never);
    upgradeHandles(root as never);
    vi.unstubAllGlobals();

    const buttons = root.all("button").filter((x) => x.dataset.term);
    expect(buttons).toHaveLength(1);
    const b = buttons[0];
    expect(b.kids).toEqual([inline]);
    expect(b.parent?.parent).toBe(prose);
    expect(b.parent?.kids[1]).toMatchObject({ tag: "button", className: "px-copy" });
    expect([b.type, b.className, b.dataset.term]).toEqual(["button", "px-link px-link--mono", H]);
    expect(b.attrs["aria-label"]).toBe(`Focus terminal ${H}`);
    expect(fenced.parent?.tag).toBe("pre");
    expect(partial.parent).toBe(prose);
    expect(prose.kids[0]).toBe(`ran in ${H} `);
  });

  test("a wide table holding a handle gets its scroll region and the handle button, once each", () => {
    vi.stubGlobal("document", {
      createElement: (t: string) => new Node(t),
      createElementNS: (_: string, t: string) => new Node(t),
    });
    const code = new Node("code", H);
    const table = new Node("table", new Node("tr", new Node("td", code)));
    const root = new Node("div", table);
    for (let i = 0; i < 2; i++) {
      wrapTables(root as never);
      upgradeHandles(root as never);
    }
    vi.unstubAllGlobals();

    const region = root.kids[0] as Node;
    expect([region.tag, region.className, region.attrs.role]).toEqual([
      "div",
      "px-md__table",
      "region",
    ]);
    expect(region.kids).toEqual([table]);
    const buttons = root.all("button").filter((x) => x.dataset.term);
    expect(buttons).toHaveLength(1);
    expect(buttons[0].kids).toEqual([code]);
    expect(buttons[0].parent?.parent?.tag).toBe("td");
  });
});
