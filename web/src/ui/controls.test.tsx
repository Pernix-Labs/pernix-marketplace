import { readFileSync } from "node:fs";
import { renderToString } from "preact-render-to-string";
import { describe, expect, test } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import { Overview } from "../item/Overview";
import { Icon } from "./Icon";
import { MarkdownHtml } from "./MarkdownHtml";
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
          { value: "one-off", label: "One-Off" },
          { value: "spec", label: "Spec", disabled: true },
        ]}
        value="one-off"
        onChange={noop}
      />,
    );
    expect(s).toMatch(
      /^<fieldset class="px-radios" aria-describedby="[^"]+-help" role="radiogroup">/,
    );
    expect(s).toContain('<legend class="px-field__label">Type</legend>');
    expect(count(s, 'type="radio"')).toBe(2);
    expect(s).toMatch(/value="one-off" checked/);
    expect(s).toMatch(/value="spec" disabled/);
    expect(count(s, " checked")).toBe(1);
  });

  test("invalid and readOnly: aria-invalid and aria-readonly, never disabled", () => {
    const s = renderToString(
      <Radio
        label="Type"
        options={[{ value: "one-off", label: "One-Off" }]}
        value="one-off"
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
      <Overview view={{ ...item("PX-1"), descriptionHtml: html }} now={0} mobile />,
    );
    expect(s).toContain(`<div class="px-panel px-md">${html}</div>`);
    expect(count(s, html)).toBe(1);
  });
});
