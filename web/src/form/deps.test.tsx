import { renderToString } from "preact-render-to-string";
import { describe, expect, test } from "vitest";
import { board, entry, item } from "../../e2e/fake/fixtures";
import type { Flag, ItemView } from "../api";
import { segsText } from "../text/labels";
import { blockedOn, candidates, Deps, depHelper, matching, Picker } from "./Deps";
import { untilLabel } from "./text";

const noop = () => {};
const blocked = (target: string): Flag => ({
  kind: "blocked",
  reason: { dependency: { target, until: "implement", abandoned: false } },
  raisedAt: 0,
});
const viewWith = (flags: Flag[]): ItemView => ({ ...item("item-9"), flags });
const base = { onChange: noop, board, view: null, self: null, errors: {}, readOnly: false };

describe("pure helpers", () => {
  test("candidates exclude self and listed targets", () => {
    const ids = candidates(board.entries, "item-1", [{ target: "item-2", until: "start" }]).map(
      (e) => e.id,
    );
    expect(ids).not.toContain("item-1");
    expect(ids).not.toContain("item-2");
    expect(ids).toContain("item-3");
    expect(ids).toHaveLength(board.entries.length - 2);
  });

  test("filter matches id and title, case-insensitive", () => {
    const es = [entry(1), { ...entry(2), title: "Watch command" }];
    expect(matching(es, "ITEM-1").map((e) => e.id)).toEqual(["item-1"]);
    expect(matching(es, " watch ").map((e) => e.id)).toEqual(["item-2"]);
    expect(matching(es, "")).toHaveLength(2);
    expect(matching(es, "zzz")).toEqual([]);
  });

  test("blocked prefix only when a blocked flag names that target", () => {
    const v = viewWith([blocked("item-2")]);
    expect(blockedOn(v, "item-2")).toBe(true);
    expect(blockedOn(v, "item-3")).toBe(false);
    expect(blockedOn(null, "item-2")).toBe(false);
    expect(segsText(depHelper(v, { target: "item-2", until: "implement" }))).toBe(
      "Blocked: In Progress waits until item-2 is Done.",
    );
    expect(segsText(depHelper(v, { target: "item-3", until: "merge" }))).toBe(
      "Merge waits until item-3 is Done.",
    );
  });
});

test("F13: gate labels come from the text table", () => {
  expect(untilLabel("merge")).toBe("until merge");
});

describe("Deps", () => {
  test("empty: caption and Add dependency", () => {
    const s = renderToString(<Deps {...base} deps={[]} />);
    expect(s).toContain("None. This item can start without waiting on another.");
    expect(s).toContain("Add dependency");
  });

  test("row: cite link, board title or id, gate select, more menu", () => {
    const s = renderToString(
      <Deps
        {...base}
        deps={[
          { target: "item-2", until: "implement" },
          { target: "gone-1", until: "start" },
        ]}
      />,
    );
    expect(s).toContain('href="/items/item-2"');
    expect(s).toContain('<span class="px-deps-form__title">Fixture item 2</span>');
    expect(s).toContain('<span class="px-deps-form__title"></span>');
    expect(s).toContain("until implement");
    expect(s.replace(/<[^>]*>/g, "")).toContain("In Progress waits until item-2 is Done.");
    expect(s).toContain('aria-label="More for item-2"');
    expect(s).not.toContain("None. This item");
  });

  test("F1: the dependency id is a link, its copy button sits after the link", () => {
    const s = renderToString(<Deps {...base} deps={[{ target: "item-2", until: "implement" }]} />);
    expect(s).toMatch(
      /<a class="px-deps-form__cite" href="\/items\/item-2">[\s\S]*?<\/a><button type="button" class="px-copy" aria-label="Copy item-2">/,
    );
    expect(s).not.toMatch(/<a [^>]*>(?:(?!<\/a>)[\s\S])*<button/);
  });

  test("blocked prefix renders", () => {
    const s = renderToString(
      <Deps
        {...base}
        view={viewWith([blocked("item-2")])}
        deps={[{ target: "item-2", until: "implement" }]}
      />,
    );
    expect(s.replace(/<[^>]*>/g, "")).toContain("Blocked: In Progress waits until item-2 is Done.");
    expect(s).toContain('aria-label="Copy item-2"');
  });

  test("row error flags the Gate point and replaces the helper", () => {
    const s = renderToString(
      <Deps
        {...base}
        view={viewWith([blocked("item-2")])}
        errors={{
          "item-2": [{ id: "item-2" }, " already waits on this item. That would be a cycle."],
        }}
        deps={[{ target: "item-2", until: "implement" }]}
      />,
    );
    expect(s).toContain(" already waits on this item. That would be a cycle.");
    expect(s).toContain('aria-label="Copy item-2"');
    expect(s).toContain('aria-invalid="true"');
    expect(s).not.toContain("waits until item-2 is Done.");
  });

  test("read-only hides Add dependency and the row menu", () => {
    const s = renderToString(
      <Deps {...base} readOnly deps={[{ target: "item-2", until: "start" }]} />,
    );
    expect(s).not.toContain("Add dependency");
    expect(s).not.toContain("More for item-2");
    expect(s).toContain('aria-readonly="true"');
  });
});

describe("Picker", () => {
  const opener = { current: null };
  test("lists id, title and status chip", () => {
    const s = renderToString(
      <Picker entries={[entry(3)]} opener={opener} onPick={noop} onClose={noop} />,
    );
    expect(s).toContain('role="listbox"');
    expect(s).toContain('<span class="px-deps-pick__id">item-3</span>');
    expect(s).toContain("Fixture item 3");
    expect(s).toContain("px-status--in-progress");
  });

  test("replaced item chip reads Replaced, dropped item chip reads Abandoned", () => {
    const s = renderToString(
      <Picker
        entries={[
          { ...entry(4), status: "abandoned", outcome: { superseded: "it_c41d9e2b07" } },
          { ...entry(5), status: "abandoned", outcome: "dropped" },
        ]}
        opener={opener}
        onPick={noop}
        onClose={noop}
      />,
    );
    expect(s).toContain('<span class="px-status px-status--abandoned">Replaced</span>');
    expect(s).toContain('<span class="px-status px-status--abandoned">Abandoned</span>');
  });

  test("empty board: No items to add", () => {
    const s = renderToString(<Picker entries={[]} opener={opener} onPick={noop} onClose={noop} />);
    expect(s).toContain("No items to add");
    expect(s).not.toContain('role="listbox"');
  });
});
