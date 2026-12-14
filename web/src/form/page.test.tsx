import { renderToString } from "preact-render-to-string";
import { afterEach, describe, expect, test, vi } from "vitest";
import { board, item, system } from "../../e2e/fake/fixtures";
import type { ItemView, SystemStatus } from "../api";
import { EMPTY, type Filters } from "../board/filters";
import type { Fail } from "../client/http";
import type { FormValues } from "./state";

const ID = "it_0123456789";
const repo = system.repos[0];
const mixed: SystemStatus = {
  ...system,
  repos: [
    { ...repo, repo: "repo-1", name: "web-repo", project: "pernix" },
    { ...repo, repo: "repo-2", name: "orphan-repo", project: null },
  ],
};
const allNull: SystemStatus = {
  ...system,
  repos: [{ ...repo, repo: "repo-2", name: "orphan-repo", project: null }],
};

let live: { writable: boolean; system: SystemStatus | null } = { writable: true, system: mixed };
let url = "/items/new";
let filters: Filters = EMPTY;
let it: { view: ItemView | null; fail: Fail | null } = { view: null, fail: null };

vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => live,
  useBoard: () => board,
}));
vi.mock("../router", async (orig) => ({
  ...(await orig<typeof import("../router")>()),
  useRoute: () => ({ url }),
}));
vi.mock("../board/query", async (orig) => {
  const m = await orig<typeof import("../board/query")>();
  return { ...m, lastQuery: () => m.encode(filters, null) };
});
// R8: capture the editor's props; fake the daemon's upload and command routes.
const net = vi.hoisted(() => ({
  props: null as
    | null
    | import("preact").ComponentProps<typeof import("../editor/MarkdownEditor").MarkdownEditor>,
  upload: null as unknown,
  command: null as unknown,
}));
vi.mock("../editor/MarkdownEditor", async (orig) => {
  const m = await orig<typeof import("../editor/MarkdownEditor")>();
  return {
    ...m,
    MarkdownEditor: (p: Parameters<typeof m.MarkdownEditor>[0]) => {
      net.props = p;
      return m.MarkdownEditor(p);
    },
  };
});
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: async () => net.command,
}));
vi.mock("../client/attachments", async (orig) => ({
  ...(await orig<typeof import("../client/attachments")>()),
  upload: async () => net.upload,
}));
vi.mock("../item/useItem", () => ({
  useItem: () => ({ ...it, retry() {}, set() {}, fresh: async () => it.view }),
}));

const { FormPage, FormTitle, Failure } = await import("./FormPage");
const { SidePanels, toSelect } = await import("./SidePanels");
const { MainPanel } = await import("./MainPanel");
const { defaults, projectOptions } = await import("./state");

afterEach(() => {
  live = { writable: true, system: mixed };
  url = "/items/new";
  filters = EMPTY;
  it = { view: null, fail: null };
});

const create = () => renderToString(<FormPage params={{}} />);

test("F8: the mobile h1 is plain text with no copy button; the desktop h1 copies the id", () => {
  const mobile = renderToString(<FormTitle id={ID} head={`Edit ${ID}`} mobile />);
  expect(mobile).toBe(`<h1 class="px-sr-only" tabindex="-1">Edit ${ID}</h1>`);
  const desktop = renderToString(<FormTitle id={ID} head={`Edit ${ID}`} mobile={false} />);
  expect(desktop).toContain(
    `Edit <span class="px-copyable">${ID}<button type="button" class="px-copy" aria-label="Copy ${ID}">`,
  );
});
const edit = (v: Partial<ItemView> = {}) => {
  it = { view: { ...item(ID), ...v }, fail: null };
  return renderToString(<FormPage params={{ id: ID }} />);
};
const count = (html: string, s: string) => html.split(s).length - 1;
const side = (
  sys: SystemStatus | null,
  type: "task" | "spec" = "task",
  o: Partial<FormValues> = {},
) =>
  renderToString(
    <SidePanels
      values={{ ...defaults(EMPTY, null, null, sys), type, ...o }}
      set={() => {}}
      field={(_k, helper) => ({ readOnly: false, helper })}
      mobile={false}
      system={sys}
      board={board}
      view={null}
      baseSkips={[]}
      depErrors={{}}
    />,
  );

test("F6: errors mark Type, Stages and Auto Merge invalid; locks are aria-readonly, not disabled", () => {
  const values = {
    ...defaults(EMPTY, null, null, mixed),
    type: "spec" as const,
    skips: ["qa" as const],
  };
  const field = () => ({ readOnly: true, helper: "Locked in In Progress.", error: "Bad." });
  const p = { values, set: () => {}, field, mobile: false };
  const html =
    renderToString(<MainPanel {...p} item={ID} followUp={null} roHelp={null} />) +
    renderToString(
      <SidePanels {...p} system={mixed} board={board} view={null} baseSkips={[]} depErrors={{}} />,
    );
  const tag = (re: RegExp) => html.match(re)?.[0] ?? "";
  const merge = tag(/<div data-field="autoMerge"><fieldset class="px-radios"[^>]*>/);
  for (const t of [
    tag(/<fieldset class="px-radios"[^>]*>/),
    tag(/<fieldset class="px-form__checks"[^>]*>/),
    merge,
  ]) {
    expect(t).toContain('aria-invalid="true"');
    expect(t).not.toContain("disabled");
  }
  expect(tag(/<fieldset class="px-radios"[^>]*>/)).toContain('aria-readonly="true"');
  expect(merge).toContain('aria-readonly="true"');
  expect(count(html, 'type="checkbox"')).toBe(3);
  expect(html).not.toMatch(/type="checkbox"[^>]*disabled/);
  expect(count(html, 'type="checkbox" class="px-sr-only" aria-readonly="true"')).toBe(3);
});

test("N4: description placeholder (06.4)", () =>
  expect(create()).toContain(
    'placeholder="Describe the outcome, constraints and how to verify it."',
  ));

describe("create", () => {
  test("Task: header, main and side panels, Approvals with Auto Merge and Auto Approve (R9.8, R3.6)", () => {
    const html = create();
    expect(html).toContain("New item</h1>");
    expect(html).toContain("Create item");
    expect(html).toContain("Spec items get Requirements, Design, Test cases and Tasks to approve.");
    expect(html).toContain("Up to 120 characters.");
    for (const p of ["Where", "Who works on it", "Dependencies", "Stages"])
      expect(html).toContain(p);
    expect(html).toContain("Skip Code Review");
    expect(html).toContain("Approvals");
    expect(html).toContain('data-field="autoMerge"');
    expect(html).toContain('data-field="autoApprove"');
    expect(html).not.toContain("Assignee");
  });

  test("Spec shows Approvals with its meta and helpers", () => {
    const html = side(mixed, "spec");
    expect(html).toContain("Approvals");
    expect(html).toContain("Only you change these");
    expect(html).toContain("Follows the Auto Approve default on the Settings page.");
    expect(html).toContain("Follows the Auto Merge default on the Settings page.");
    expect(html).toMatch(/value="default" checked\/>Use default</);
    expect(html).toContain(">Choose documents<");
    expect(html).not.toContain(">Documents<");
  });

  test("Spec Auto Approve on Choose documents: the document picker with its helper", () => {
    const html = side(mixed, "spec", { autoApprove: ["design"] });
    expect(html).toMatch(/value="choose" checked\/>Choose documents</);
    expect(html).toContain(">Documents<");
    expect(html).toContain("The foreman approves the chosen documents.");
    expect(side(mixed, "spec", { autoApprove: [] })).toContain("Only you approve these documents.");
  });

  test("edit form on an older daemon (no autoMergeSetting) offers no Use default (F7)", () => {
    const view = { ...item(ID), type: "spec" as const, autoMerge: true };
    const html = renderToString(
      <SidePanels
        values={{ ...defaults(EMPTY, null, null, mixed), type: "spec", autoMerge: true }}
        set={() => {}}
        field={(_k, helper) => ({ readOnly: false, helper })}
        mobile={false}
        system={mixed}
        board={board}
        view={view}
        baseSkips={[]}
        depErrors={{}}
      />,
    );
    expect(html).toMatch(/value="on" checked\/>On</);
    expect(html).not.toContain('value="default"');
    expect(html).not.toContain("Choose documents");
    expect(
      html.match(/<div data-field="autoApprove">.*?<\/div><div data-field="autoMerge">/)?.[0],
    ).toMatch(/Requirements.*Design.*Tasks/);
  });

  test("QA: a declared Task offers no Undeclared option; the panel title is the only QA heading (R4.6)", () => {
    const qa = (view: ItemView | null, needsQa: boolean | null) =>
      renderToString(
        <SidePanels
          values={{ ...defaults(EMPTY, null, null, mixed), type: "task", needsQa }}
          set={() => {}}
          field={(_k, helper) => ({ readOnly: false, helper })}
          mobile={false}
          system={mixed}
          board={board}
          view={view}
          baseSkips={[]}
          depErrors={{}}
        />,
      ).match(/<div data-field="needsQa">.*?<\/fieldset>/)?.[0] ?? "";
    const declared = qa({ ...item(ID), type: "task", needsQa: false }, false);
    expect(declared).toMatch(/value="yes"\/>Needs QA.*value="no" checked\/>No QA/);
    expect(declared).not.toContain("Undeclared");
    expect(declared).toContain('<legend class="px-sr-only">QA</legend>');
    // Not declared yet: create and an undeclared Task keep Undeclared as a real choice.
    expect(qa(null, null)).toMatch(/value checked\/>Undeclared/);
    expect(qa({ ...item(ID), type: "task" }, null)).toMatch(/value checked\/>Undeclared/);
  });

  test("prefill from the board filter", () => {
    live = { ...live, system: { ...mixed, projects: [{ key: "pk", name: "pernix" }] } };
    filters = { ...EMPTY, projects: ["pk"], repos: ["repo-1"] };
    const html = create();
    expect(html).toContain('px-select__value">pernix<');
    expect(html).toContain('px-select__value">web-repo<');
  });

  test("follow-up caption only for a valid id", () => {
    url = `/items/new?from=${ID}`;
    expect(create()).toContain(`Follow-up of ${ID}`);
    url = "/items/new?from=nope";
    expect(create()).not.toContain("Follow-up of");
  });

  test("writable false disables Create with the hint", () => {
    live = { ...live, writable: false };
    const html = create();
    expect(html).toContain("Reconnect to save.");
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Create item/);
  });

  test("system null shows skeleton selects; no repos shows the empty text", () => {
    expect(side(null)).toContain('aria-busy="true"');
    expect(side({ ...system, repos: [] })).toContain(
      "No repos on this board. Add a repo in Orca first.",
    );
  });

  test('"No project" rows are disabled with their text and never prefilled', () => {
    const opts = toSelect(
      projectOptions(mixed),
      (v) => v,
      (r) => `repo:${r}`,
    );
    expect(opts).toContainEqual({
      value: "repo-2",
      label: "repo:repo-2",
      group: "No project",
      disabled: true,
      helper: "This repo has no project yet. Add it to a project in Orca.",
    });
    expect(opts).toContainEqual({ value: "pernix", label: "pernix" });
    filters = { ...EMPTY, repos: ["repo-2"] };
    expect(create()).not.toContain('px-select__value">orphan-repo<');
  });

  test("every repo without a project: disabled list and text, no select, Create enabled", () => {
    live = { ...live, system: allNull };
    const html = create();
    expect(html).toContain("No project");
    expect(html).toContain('<li aria-disabled="true">orphan-repo</li>');
    expect(html).toContain("This repo has no project yet. Add it to a project in Orca.");
    expect(html).not.toContain("Choose a project");
    expect(html).not.toMatch(/<button[^>]*disabled[^>]*>Create item/);
  });
});

describe("edit", () => {
  test("Project, Repo and Assignee read-only", () => {
    const html = edit();
    expect(html).toContain(`Edit <span class="px-copyable">${ID}`);
    expect(html).toContain("Save changes");
    expect(count(html, "Fixed after create.")).toBe(2);
    expect(count(html, 'aria-readonly="true"')).toBeGreaterThanOrEqual(2);
    expect(html).toContain("Assignee");
    expect(html).toContain("Set by the foreman's start.");
    expect(html).toContain("px-status--in-progress");
  });

  test("before the agent list is read, Agent, Model and Effort show the saved values read-only (DS2)", () => {
    const html = edit({ agent: "claude", model: "opus", effort: "high" });
    for (const v of ["claude", "opus", "high"])
      expect(html).toMatch(new RegExp(`<input class="px-select"[^>]*readonly[^>]*value="${v}"`));
    expect(html).not.toContain("<datalist");
    expect(html).toContain("From the Pernix agent matrix.");
  });

  test("Done: Sealed banner, Open link, no Save, editor helper", () => {
    const html = edit({ status: "done" });
    expect(html).toContain("This item is read-only.");
    expect(html).toContain(`Open ${ID}`);
    expect(html).toContain("Done items are read-only.");
    expect(html).not.toContain("Save changes");
    expect(edit({ status: "abandoned" })).toContain("Abandoned items are read-only.");
  });

  test("F1: a replaced item's header chip and read-only note say Replaced; a dropped one keeps Abandoned", () => {
    const replaced = edit({ status: "abandoned", outcome: { superseded: "it_0000000002" } });
    expect(replaced).toContain('<span class="px-status px-status--abandoned">Replaced</span>');
    expect(replaced).toContain("Replaced items are read-only.");
    expect(replaced).not.toContain("Abandoned items are read-only.");
    const dropped = edit({ status: "abandoned", outcome: "dropped" });
    expect(dropped).toContain('<span class="px-status px-status--abandoned">Abandoned</span>');
    expect(dropped).toContain("Abandoned items are read-only.");
  });

  test("other login: Info banner, no Save, fields read-only", () => {
    const html = edit({ writable: false });
    expect(html).toContain("This item is on another login's board. It can't be edited here.");
    expect(html).not.toContain("Save changes");
    expect(html).toMatch(/value="Fixture[^"]*" readonly/);
    expect(html).toContain("This item is read-only.");
  });

  test("F10: description's read-only reason is in the textarea's aria-describedby", () => {
    const html = edit({ writable: false });
    const ids = html.match(/<textarea[^>]*aria-describedby="([^"]+)"/)?.[1].split(" ") ?? [];
    const said = ids.map((x) => html.match(new RegExp(`id="${x}"[^>]*>([^<]*)<`))?.[1]);
    expect(said).toContain("This item is read-only.");
  });

  test("in progress edit shows locks from first paint and the assigned banner", () => {
    const html = edit({
      status: "in-progress",
      assignee: { agent: { handle: "h1", agent: "claude", model: "opus" } },
      locks: ["type", "agent", "model", "effort", "assignee"],
    });
    expect(html).toContain("Assigned to claude");
    expect(html).toContain("Move to Planned");
    expect(count(html, "Locked in In Progress.")).toBeGreaterThanOrEqual(4);
    expect(html).toMatch(/value="Fixture[^"]*"(?! readonly)/);
  });

  test("not found and load error states", () => {
    it = {
      view: null,
      fail: {
        type: "api",
        status: 404,
        error: { kind: "not-found", message: "", detail: { "not-found": { id: ID } } },
      } as Fail,
    };
    expect(renderToString(<FormPage params={{ id: ID }} />)).toContain("Item not found");
    it = { view: null, fail: { type: "network" } as Fail };
    expect(renderToString(<FormPage params={{ id: ID }} />)).toContain("Can't load this item");
  });
});

test("F1: the edit breadcrumb links the project by its Orca key, else no project link", () => {
  live = { writable: true, system: { ...mixed, projects: [{ key: "orca-1", name: "pernix" }] } };
  expect(edit()).toContain('href="/projects/orca-1"');
  live = { writable: true, system: mixed };
  expect(edit()).not.toContain("/projects/");
  const projects = [
    { key: "pernix", name: "other" },
    { key: "orca-1", name: "pernix" },
  ];
  live = { writable: true, system: { ...mixed, projects } };
  expect(edit()).toContain('href="/projects/orca-1">pernix<');
  expect(edit()).not.toContain(">other<");
});

test("F10: the form crumbs start at Projects, no Board crumb, after a labelled Back", () => {
  live = { writable: true, system: { ...mixed, projects: [{ key: "orca-1", name: "pernix" }] } };
  const html = edit();
  const crumbs = html.slice(html.indexOf('aria-label="Breadcrumb"'));
  expect(html.indexOf('aria-label="Back"')).toBeLessThan(html.indexOf('aria-label="Breadcrumb"'));
  expect(crumbs).toMatch(/href="\/projects">Projects<.*href="\/projects\/orca-1"/);
  expect(crumbs).not.toContain('href="/board"');
});

describe("failure banner", () => {
  const errors = {
    fields: { title: "A title is required.", model: "Choose a model." },
    deps: { it_aaaaaaaaaa: "it_aaaaaaaaaa already waits on this item. That would be a cycle." },
    banner: null,
    locked: null,
  };
  const render = (kind: "create" | "save", o: object) =>
    renderToString(
      <Failure
        shown={{ kind, outcome: { saved: [], unsaved: [], errors: null, failure: null, ...o } }}
        tone="desktop"
        onRetry={() => {}}
      />,
    );

  test("create refusal: count, Nothing was created, field buttons", () => {
    const html = render("create", { errors });
    expect(html).toContain('role="alert"');
    expect(html).toContain("3 fields need a fix");
    expect(html).toContain("Nothing was created.");
    expect(count(html, 'class="px-form__fix"')).toBe(3);
  });

  test("network: Retry and fixed text", () => {
    const html = render("create", {
      failure: "network",
      errors: {
        fields: {},
        deps: {},
        banner: ["Couldn't create the item. Nothing was created."],
        locked: null,
      },
    });
    expect(html).toContain("Couldn't create the item. Nothing was created.");
    expect(html).toContain("Retry");
  });

  test("save refusal names what was saved", () => {
    const html = render("save", {
      saved: ["title"],
      unsaved: ["agent", "effort"],
      errors: { ...errors, deps: {}, fields: { agent: "Choose an agent." } },
    });
    expect(html).toContain("1 field needs a fix");
    expect(html).toContain("Saved: Title. Not saved: Agent and model, Effort.");
  });
});

describe("description images (R8)", () => {
  const staged = { hash: "h1", size: 4, lines: null, media: "png" };
  const added = { detail: { op: { "attachment-added": "at_9" } } };
  const shot = () => new File([new Uint8Array(4)], "shot.png", { type: "image/png" });
  const panel = (item: string | null, set = vi.fn()) => {
    const p = { values: defaults(EMPTY, null, null, mixed), set, mobile: false };
    const html = renderToString(
      <MainPanel
        {...p}
        field={() => ({ readOnly: false })}
        item={item}
        followUp={null}
        roHelp={null}
      />,
    );
    return { html, set, ed: net.props as NonNullable<typeof net.props> };
  };
  const files = async (ok: boolean) => {
    net.upload = ok
      ? { ok: true, status: 200, value: staged }
      : { ok: false, fail: { type: "network" } };
    net.command = { ok: true, status: 200, value: { events: [added], itemView: item(ID) } };
    const { set, ed } = panel(ID);
    const insertAt = vi.fn();
    ed.onReady?.({ insertAt });
    const spot = { at: 3 };
    await ed.onFiles?.([shot()], spot);
    return { insertAt, set, spot };
  };

  test("create: disabled image button with the create helper, no onFiles", () => {
    const { html, ed } = panel(null);
    expect(html).toMatch(/<button[^>]*aria-label="Attach image"[^>]*disabled/);
    expect(html).toContain("Add images after the item is created.");
    expect(html).toContain(">Markdown.<");
    expect(ed.onFiles).toBeUndefined();
  });

  test("edit: upload, add, insert markdown at the gesture's spot; form values untouched", async () => {
    const { html } = panel(ID);
    expect(html).toContain("Markdown. Paste or drop images.");
    expect(html).not.toContain("Add images after the item is created.");
    const { insertAt, set, spot } = await files(true);
    await vi.waitFor(() => expect(insertAt).toHaveBeenCalledWith("![shot.png](at_9)", spot));
    expect(set).not.toHaveBeenCalled();
  });

  test("failed upload inserts nothing and keeps the text", async () => {
    const { insertAt, set } = await files(false);
    await new Promise((r) => setTimeout(r, 0));
    expect(insertAt).not.toHaveBeenCalled();
    expect(set).not.toHaveBeenCalled();
  });

  test("upload chunk fails on the gesture: error toast, text kept", async () => {
    const { toastStore } = await import("../ui/toasts");
    vi.doMock("../attach/upload", () => {
      throw new Error("chunk");
    });
    try {
      const { insertAt, set } = await files(true);
      expect(toastStore.get()).toEqual({
        tone: "error",
        text: "Couldn't start the upload. Try again.",
      });
      expect(insertAt).not.toHaveBeenCalled();
      expect(set).not.toHaveBeenCalled();
    } finally {
      vi.doUnmock("../attach/upload");
    }
  });
});
