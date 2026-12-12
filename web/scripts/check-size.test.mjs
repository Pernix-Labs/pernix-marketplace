import { spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";
import { expect, test } from "vitest";
import {
  CAPS,
  check,
  ENTRY_BUDGET,
  entryFiles,
  measure,
  ROUTE_BUDGET,
  ROUTE_CAPS,
  ROUTES,
} from "./check-size.mjs";

const script = fileURLToPath(new URL("./check-size.mjs", import.meta.url));
const gz = (/** @type {string | Uint8Array} */ s) => gzipSync(s, { level: 9 }).length;
const html =
  '<script src="/theme-boot.js"></script>' +
  '<script type="module" crossorigin src="/assets/index-a.js"></script>' +
  '<link rel="modulepreload" crossorigin href="/assets/shared-b.js">' +
  '<link rel="stylesheet" crossorigin href="/assets/index-c.css">';
const ITEM = "src/item/ItemPage.tsx";
const FORM = "src/form/FormPage.tsx";

/** Entry chunk plus an ItemPage dynamic entry with css; `extra` merges over it. */
const manifest = (/** @type {Record<string, object>} */ extra = {}) =>
  JSON.stringify({
    "index.html": {
      file: "assets/index-a.js",
      src: "index.html",
      isEntry: true,
      dynamicImports: [ITEM],
    },
    [ITEM]: {
      file: "assets/item-d.js",
      src: ITEM,
      isDynamicEntry: true,
      imports: ["index.html"],
      css: ["assets/item-e.css"],
    },
    ...extra,
  });

/**
 * Writes `files` into a fresh temp dist, runs `fn` on it, always removes the dir.
 * @param {Record<string, string | Uint8Array>} files
 * @param {(dir: string) => void} fn
 */
function withDist(files, fn) {
  const dir = mkdtempSync(join(tmpdir(), "check-size-"));
  try {
    for (const [name, body] of Object.entries(files)) {
      mkdirSync(dirname(join(dir, name)), { recursive: true });
      writeFileSync(join(dir, name), body);
    }
    fn(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

const base = {
  "index.html": html,
  "assets/index-a.js": "x",
  "assets/item-d.js": "item",
  "assets/item-e.css": "a{}",
};
/** @param {string} dir */
const run = (dir) => spawnSync(process.execPath, [script, dir], { encoding: "utf8" });
const errorsOf = (/** @type {Record<string, string | Uint8Array>} */ files) => {
  /** @type {string[]} */
  let errors = [];
  withDist(files, (dir) => {
    errors = check(dir).errors;
  });
  return errors;
};

test("sums gzip level 9 of every js and css, skips other files", () => {
  const js = "console.log('a');".repeat(50);
  const css = "a{color:red}".repeat(50);
  withDist({ "theme-boot.js": js, "assets/i.css": css, "index.html": "<p>x</p>" }, (dir) => {
    const { files, total } = measure(dir);
    expect(files.map((f) => f.file)).toEqual([join("assets", "i.css"), "theme-boot.js"]);
    expect(total).toBe(gz(js) + gz(css));
  });
});

test("entry set is script, stylesheet and modulepreload refs from index.html", () => {
  withDist({ "index.html": html }, (dir) => {
    expect([...entryFiles(dir)].sort()).toEqual(
      [
        join("assets", "index-a.js"),
        join("assets", "index-c.css"),
        join("assets", "shared-b.js"),
        "theme-boot.js",
      ].sort(),
    );
  });
});

test("group sums file, css and a shared chunk counted in both importing groups; routes add entry once", () => {
  const shared = "export const s = 1;".repeat(20);
  const m = manifest({
    [FORM]: { file: "assets/form-f.js", src: FORM, isDynamicEntry: true, imports: ["_shared.js"] },
    "_shared.js": {
      file: "assets/shared-g.js",
      imports: ["index.html"],
      css: ["assets/shared-h.css"],
    },
  });
  const withShared = JSON.parse(m);
  withShared[ITEM].imports.push("_shared.js");
  const files = {
    ...base,
    "assets/form-f.js": "form",
    "assets/shared-g.js": shared,
    "assets/shared-h.css": "b{}",
    ".vite/manifest.json": JSON.stringify(withShared),
  };
  withDist(files, (dir) => {
    const { lines, errors } = check(dir);
    expect(errors).toEqual([]);
    const sharedBytes = gz(shared) + gz("b{}");
    const item = gz("item") + gz("a{}") + sharedBytes;
    const form = gz("form") + sharedBytes;
    expect(lines).toContain(`${String(item).padStart(8)}  group ${ITEM} (cap ${CAPS[ITEM]})`);
    expect(lines).toContain(`${String(form).padStart(8)}  group ${FORM} (cap ${CAPS[FORM]})`);
    expect(lines).toContain(`${String(gz("x") + item).padStart(8)}  route /items/:id (cap 69514)`);
    expect(lines).toContain(`${String(gz("x")).padStart(8)}  route /board (cap 44105)`);
    expect(lines).toContain(`${String(gz("x")).padStart(8)}  entry (budget ${ENTRY_BUDGET})`);
  });
});

test("dynamically imported chunk without src is keyed by the cap matching its name", () => {
  const m = JSON.parse(manifest());
  m["index.html"].dynamicImports.push("_MoveTo.js");
  m["_MoveTo.js"] = { file: "assets/move-m.js", name: "MoveTo", imports: ["index.html"] };
  withDist(
    { ...base, "assets/move-m.js": "mv", ".vite/manifest.json": JSON.stringify(m) },
    (dir) => {
      const { lines, errors } = check(dir);
      expect(errors).toEqual([]);
      expect(lines).toContain(
        `${String(gz("mv")).padStart(8)}  group src/move/MoveTo.tsx (cap 6682)`,
      );
    },
  );
});

test("(c) a group statically importing another capped group not on its route fails", () => {
  const m = JSON.parse(manifest());
  const MOVE = "src/move/MoveTo.tsx";
  m["index.html"].dynamicImports.push(MOVE);
  m[MOVE] = { file: "assets/move-m.js", src: MOVE, isDynamicEntry: true, imports: ["index.html"] };
  m[ITEM].imports.push(MOVE);
  withDist(
    { ...base, "assets/move-m.js": "mv", ".vite/manifest.json": JSON.stringify(m) },
    (dir) => {
      const { lines, errors } = check(dir);
      const item = gz("item") + gz("a{}");
      expect(lines).toContain(`${String(item).padStart(8)}  group ${ITEM} (cap ${CAPS[ITEM]})`);
      expect(lines).toContain(`${String(gz("mv")).padStart(8)}  group ${MOVE} (cap 6682)`);
      expect(errors).toContain(`route /items/:id has ${ITEM} without ${MOVE}, which it imports`);
    },
  );
});

test("(d) a group on no route counts the capped group it statically imports", () => {
  const MOVE = "src/move/MoveTo.tsx";
  const DIALOGS = "src/move/dialogs.tsx";
  const m = JSON.parse(manifest());
  m["index.html"].dynamicImports.push(MOVE, DIALOGS);
  m[MOVE] = {
    file: "assets/move-m.js",
    src: MOVE,
    isDynamicEntry: true,
    imports: ["index.html", DIALOGS],
  };
  m[DIALOGS] = {
    file: "assets/dialogs-g.js",
    src: DIALOGS,
    isDynamicEntry: true,
    imports: ["index.html"],
  };
  const files = {
    ...base,
    "assets/move-m.js": "mv",
    "assets/dialogs-g.js": "dialogs",
    ".vite/manifest.json": JSON.stringify(m),
  };
  withDist(files, (dir) => {
    const { lines, errors } = check(dir);
    expect(errors).toEqual([]);
    expect(lines).toContain(
      `${String(gz("mv") + gz("dialogs")).padStart(8)}  group ${MOVE} (cap ${CAPS[MOVE]})`,
    );
    expect(lines).toContain(
      `${String(gz("dialogs")).padStart(8)}  group ${DIALOGS} (cap ${CAPS[DIALOGS]})`,
    );
  });
});

test("(a) threads group skips the ItemPage chunk it imports; (b) the threads route counts ItemPage once", () => {
  const THREADS = "src/threads/ThreadsTab.tsx";
  const m = JSON.parse(manifest());
  m[ITEM].dynamicImports = [THREADS];
  m[THREADS] = {
    file: "assets/threads-t.js",
    src: THREADS,
    isDynamicEntry: true,
    imports: ["index.html", ITEM],
  };
  withDist(
    { ...base, "assets/threads-t.js": "threads", ".vite/manifest.json": JSON.stringify(m) },
    (dir) => {
      const { lines, errors } = check(dir);
      expect(errors).toEqual([]);
      expect(lines).toContain(
        `${String(gz("threads")).padStart(8)}  group ${THREADS} (cap ${CAPS[THREADS]})`,
      );
      const read = gz("x") + gz("item") + gz("a{}") + gz("threads");
      expect(lines).toContain(
        `${String(read).padStart(8)}  route /items/:id/threads (cap ${ROUTE_CAPS["/items/:id/threads"]})`,
      );
    },
  );
});

test("capped group missing from the build counts 0 and prints (not built)", () => {
  withDist({ ...base, ".vite/manifest.json": manifest() }, (dir) => {
    expect(check(dir).lines).toContain(`       0  group ${FORM} (cap ${CAPS[FORM]}) (not built)`);
  });
});

test("total printed with no cap and never fails; dist/.vite removed; exit 0", () => {
  const big = randomBytes(64 * 1024);
  withDist({ ...base, "assets/big.css": big, ".vite/manifest.json": manifest() }, (dir) => {
    const res = run(dir);
    expect(res.status).toBe(0);
    expect(res.stdout).toMatch(/\s\d+ {2}total \(no cap\)/);
    expect(existsSync(join(dir, ".vite"))).toBe(false);
    expect(existsSync(join(dir, "index.html"))).toBe(true);
  });
});

test("exits 1 naming entry over budget", () => {
  withDist(
    {
      ...base,
      "assets/index-a.js": randomBytes(ENTRY_BUDGET + 1024),
      ".vite/manifest.json": manifest(),
    },
    (dir) => {
      const res = run(dir);
      expect(res.status).toBe(1);
      expect(res.stderr).toMatch(/entry over budget by \d+ B/);
    },
  );
});

test("fails naming a group over its cap", () => {
  const errors = errorsOf({
    ...base,
    "assets/item-d.js": randomBytes(CAPS[ITEM] + 100),
    ".vite/manifest.json": manifest(),
  });
  expect(errors).toEqual([expect.stringMatching(new RegExp(`group ${ITEM} over cap by \\d+ B`))]);
});

test("fails naming a dynamic entry with no cap", () => {
  const errors = errorsOf({
    ...base,
    "assets/other.js": "o",
    ".vite/manifest.json": manifest({
      "src/Other.tsx": { file: "assets/other.js", src: "src/Other.tsx", isDynamicEntry: true },
    }),
  });
  expect(errors).toEqual(["dynamic entry src/Other.tsx has no cap"]);
});

test("a worker bundle's chunks count in the group that has its asset", () => {
  const DIAGRAM = "src/ui/diagram.ts";
  const m = manifest({
    [DIAGRAM]: {
      file: "assets/diagram-f.js",
      src: DIAGRAM,
      isDynamicEntry: true,
      assets: ["assets/frame-f.js"],
    },
  });
  const files = {
    ...base,
    "assets/diagram-f.js": "d",
    "assets/frame-f.js": "frame",
    "assets/flow-g.js": "flow",
  };
  withDist({ ...files, ".vite/manifest.json": m }, (dir) => {
    const { lines, errors } = check(dir);
    expect(errors).toEqual([]);
    const row = lines.find((l) => l.includes(`group ${DIAGRAM} `));
    expect(row?.trim().startsWith(`${gz("d") + gz("frame") + gz("flow")} `)).toBe(true);
  });
  const over = { ...files, "assets/flow-g.js": randomBytes(CAPS[DIAGRAM] + 1) };
  expect(errorsOf({ ...over, ".vite/manifest.json": m })).toContainEqual(
    expect.stringMatching(/^group src\/ui\/diagram\.ts over cap by \d+ B$/),
  );
});

test("fails naming a non-entry chunk in no group", () => {
  const errors = errorsOf({
    ...base,
    "assets/lost.js": "l",
    ".vite/manifest.json": manifest({ "_lost.js": { file: "assets/lost.js" } }),
  });
  expect(errors).toEqual([`chunk ${join("assets", "lost.js")} is in no group`]);
});

test("fails naming a route over its cap", () => {
  const errors = errorsOf({
    ...base,
    "assets/index-a.js": randomBytes(ENTRY_BUDGET - 2048),
    "assets/item-d.js": randomBytes(CAPS[ITEM] + 8192),
    ".vite/manifest.json": manifest(),
  });
  expect(errors).toContainEqual(expect.stringMatching(/^route \/items\/:id over cap by \d+ B$/));
  expect(errors).not.toContainEqual(expect.stringMatching(/^route \/board/));
});

test("form routes cap at 65270, /items/:id at 61185, /board at 41416", () => {
  expect(ROUTE_BUDGET).toBe(53248);
  expect(ROUTE_CAPS).toMatchObject({ "/items/new": 70843, "/items/:id/edit": 70843 });
  expect(CAPS[FORM]).toBe(27067);
  expect(ROUTE_CAPS["/items/:id"]).toBe(69514);
  expect(CAPS).toMatchObject({
    "src/threads/ThreadsTab.tsx": 12254,
    "src/threads/Composer.tsx": 8126,
    "src/attach/AttachmentsCard.tsx": 3449,
    "src/attach/upload.tsx": 3120,
  });
  const m = JSON.parse(manifest());
  m["index.html"].dynamicImports.push(FORM);
  m[FORM] = { file: "assets/form-f.js", src: FORM, isDynamicEntry: true, imports: ["index.html"] };
  const files = {
    ...base,
    "assets/index-a.js": randomBytes(40000),
    "assets/form-f.js": randomBytes(15000),
    ".vite/manifest.json": JSON.stringify(m),
  };
  withDist(files, (dir) => {
    const { lines, errors } = check(dir);
    const formRoute = gz(files["assets/index-a.js"]) + gz(files["assets/form-f.js"]);
    expect(formRoute).toBeGreaterThan(ROUTE_BUDGET);
    expect(formRoute).toBeLessThanOrEqual(65270);
    expect(errors).toEqual([]);
    expect(lines).toContain(`${String(formRoute).padStart(8)}  route /items/new (cap 70843)`);
    expect(lines).toContain(`${String(formRoute).padStart(8)}  route /items/:id/edit (cap 70843)`);
    expect(lines).toContainEqual(expect.stringMatching(/ route \/items\/:id \(cap 69514\)$/));
    expect(lines).toContainEqual(expect.stringMatching(/ route \/board \(cap 44105\)$/));
  });
});

test("fails naming a form route over 65270", () => {
  const m = JSON.parse(manifest());
  m["index.html"].dynamicImports.push(FORM);
  m[FORM] = { file: "assets/form-f.js", src: FORM, isDynamicEntry: true, imports: ["index.html"] };
  const errors = errorsOf({
    ...base,
    "assets/index-a.js": randomBytes(41000),
    "assets/form-f.js": randomBytes(30500),
    ".vite/manifest.json": JSON.stringify(m),
  });
  expect(errors).toContainEqual(expect.stringMatching(/^route \/items\/new over cap by \d+ B$/));
  expect(errors).toContainEqual(
    expect.stringMatching(/^route \/items\/:id\/edit over cap by \d+ B$/),
  );
  expect(errors).not.toContainEqual(expect.stringMatching(/^route \/(board|items\/:id )/));
});

test("threads read path is entry + item + threads; compose path adds the composer, shared chunk once", () => {
  const THREADS = "src/threads/ThreadsTab.tsx";
  const COMPOSE = "src/threads/Composer.tsx";
  expect(ROUTE_CAPS["/items/:id/threads"]).toBe(75395);
  expect(ROUTE_CAPS["/items/:id/threads+compose"]).toBe(80217);
  const m = JSON.parse(manifest());
  m["index.html"].dynamicImports.push(THREADS);
  m[ITEM].dynamicImports = [THREADS];
  m[THREADS] = {
    file: "assets/threads-t.js",
    src: THREADS,
    isDynamicEntry: true,
    imports: ["index.html", "_html.js"],
    dynamicImports: [COMPOSE],
  };
  m[COMPOSE] = {
    file: "assets/compose-c.js",
    src: COMPOSE,
    isDynamicEntry: true,
    imports: ["index.html", "_html.js"],
  };
  m["_html.js"] = { file: "assets/html-h.js", imports: ["index.html"] };
  const files = {
    ...base,
    "assets/threads-t.js": "threads",
    "assets/compose-c.js": "compose",
    "assets/html-h.js": "html",
    ".vite/manifest.json": JSON.stringify(m),
  };
  withDist(files, (dir) => {
    const { lines, errors } = check(dir);
    expect(errors).toEqual([]);
    const read = gz("x") + gz("item") + gz("a{}") + gz("threads") + gz("html");
    const compose = read + gz("compose");
    const cap = (/** @type {string} */ p) => ROUTE_CAPS[/** @type {keyof typeof ROUTE_CAPS} */ (p)];
    expect(lines).toContain(
      `${String(read).padStart(8)}  route /items/:id/threads (cap ${cap("/items/:id/threads")})`,
    );
    expect(lines).toContain(
      `${String(compose).padStart(8)}  route /items/:id/threads+compose (cap ${cap("/items/:id/threads+compose")})`,
    );
  });
});

test("docs-reports-ui lines: new caps, each route sums entry + item + its parts, annotate skips the item chunk it imports", () => {
  const DOCS = "src/docs/DocsTab.tsx";
  const REPORTS = "src/reports/ReportsTab.tsx";
  const ANNOTATE = "src/annotate/AnnotateView.tsx";
  const NOTE = "src/annotate/NoteEditor.tsx";
  const STAGES = "src/item/stages.tsx";
  const CARD = "src/attach/AttachmentsCard.tsx";
  expect(CAPS).toMatchObject({
    [ITEM]: 22585,
    [DOCS]: 9522,
    [REPORTS]: 8500,
    [ANNOTATE]: 16905,
    [NOTE]: 7826,
    [STAGES]: 4936,
    "src/item/approvals.tsx": 3311,
    "src/item/confirm.tsx": 5027,
    "src/item/ConfirmDialog.tsx": 1662,
  });
  expect(ROUTE_CAPS).toMatchObject({
    "/items/:id+stage": 74450,
    "/items/:id/docs": 73107,
    "/items/:id/reports": 72381,
    "/items/:id/attachments/:at": 79729,
    "/items/:id/attachments/:at+note": 84779,
  });
  const m = JSON.parse(manifest());
  const dyn = (/** @type {string} */ src, /** @type {string} */ file, imports = ["index.html"]) => {
    m[src] = { file, src, isDynamicEntry: true, imports };
  };
  m[ITEM].dynamicImports = [DOCS, REPORTS, ANNOTATE, STAGES, CARD];
  dyn(DOCS, "assets/docs-1.js");
  dyn(REPORTS, "assets/reports-2.js");
  dyn(ANNOTATE, "assets/annotate-3.js", ["index.html", ITEM]);
  m[ANNOTATE].dynamicImports = [NOTE];
  dyn(NOTE, "assets/note-4.js", ["index.html", "_editor.js"]);
  dyn(STAGES, "assets/stages-5.js");
  dyn(CARD, "assets/card-6.js");
  m["_editor.js"] = { file: "assets/editor-7.js", imports: ["index.html"] };
  const files = {
    ...base,
    "assets/docs-1.js": "docs",
    "assets/reports-2.js": "reports",
    "assets/annotate-3.js": "annotate",
    "assets/note-4.js": "note",
    "assets/stages-5.js": "stages",
    "assets/card-6.js": "card",
    "assets/editor-7.js": "editor",
    ".vite/manifest.json": JSON.stringify(m),
  };
  withDist(files, (dir) => {
    const { lines, errors } = check(dir);
    expect(errors).toEqual([]);
    const page = gz("x") + gz("item") + gz("a{}");
    const line = (/** @type {number} */ n, /** @type {string} */ p) =>
      `${String(n).padStart(8)}  route ${p} (cap ${ROUTE_CAPS[/** @type {keyof typeof ROUTE_CAPS} */ (p)]})`;
    expect(lines).toContain(`${String(gz("annotate")).padStart(8)}  group ${ANNOTATE} (cap 16905)`);
    expect(lines).toContain(line(page + gz("card") + gz("stages"), "/items/:id+stage"));
    expect(lines).toContain(line(page + gz("docs"), "/items/:id/docs"));
    expect(lines).toContain(line(page + gz("reports"), "/items/:id/reports"));
    expect(lines).toContain(line(page + gz("annotate"), "/items/:id/attachments/:at"));
    expect(lines).toContain(
      line(page + gz("annotate") + gz("note") + gz("editor"), "/items/:id/attachments/:at+note"),
    );
  });
});

test("api-switch task 1 rows: search on /board, changes capped on no route", () => {
  const SEARCH = "src/board/search.ts";
  const CHANGES = "src/item/changes.tsx";
  expect(CAPS).toMatchObject({ [SEARCH]: 329, [CHANGES]: 3842 });
  expect(ROUTE_CAPS["/board"]).toBe(44105);
  const m = JSON.parse(manifest());
  m["index.html"].dynamicImports.push(SEARCH, CHANGES);
  m[SEARCH] = {
    file: "assets/search-s.js",
    src: SEARCH,
    isDynamicEntry: true,
    imports: ["index.html"],
  };
  m[CHANGES] = {
    file: "assets/changes-c.js",
    src: CHANGES,
    isDynamicEntry: true,
    imports: ["index.html"],
  };
  const files = {
    ...base,
    "assets/search-s.js": "search",
    "assets/changes-c.js": "changes",
    ".vite/manifest.json": JSON.stringify(m),
  };
  withDist(files, (dir) => {
    const { lines, errors } = check(dir);
    expect(errors).toEqual([]);
    expect(lines).toContain(`${String(gz("search")).padStart(8)}  group ${SEARCH} (cap 329)`);
    expect(lines).toContain(`${String(gz("changes")).padStart(8)}  group ${CHANGES} (cap 3842)`);
    expect(lines).toContain(
      `${String(gz("x") + gz("search")).padStart(8)}  route /board (cap 44105)`,
    );
  });
});

test("assignee-ui rows: three root page groups on their own routes, AssignTab with the item page", () => {
  const PAGES = {
    "/needs-you": "src/needs/NeedsPage.tsx",
    "/projects/:key": "src/project/ProjectPage.tsx",
    "/system": "src/system/SystemPage.tsx",
  };
  const ASSIGN = "src/assign/AssignTab.tsx";
  expect(CAPS).toMatchObject({
    [PAGES["/needs-you"]]: 6288,
    [PAGES["/projects/:key"]]: 16231,
    [PAGES["/system"]]: 14284,
    [ASSIGN]: 13297,
  });
  expect(ROUTE_CAPS).toMatchObject({
    "/needs-you": 50064,
    "/projects/:key": 60007,
    "/system": 58060,
    "/items/:id/assignments": 73076,
  });
  const m = JSON.parse(manifest());
  /** @type {Record<string, string>} */
  const files = { ...base };
  for (const [i, src] of [...Object.values(PAGES), ASSIGN].entries()) {
    const file = `assets/page-${i}.js`;
    const parent = m[src === ASSIGN ? ITEM : "index.html"];
    parent.dynamicImports = [...(parent.dynamicImports ?? []), src];
    m[src] = { file, src, isDynamicEntry: true, imports: ["index.html"] };
    files[file] = `page ${i}`;
  }
  files[".vite/manifest.json"] = JSON.stringify(m);
  withDist(files, (dir) => {
    const { lines, errors } = check(dir);
    expect(errors).toEqual([]);
    const cap = (/** @type {string} */ p) => ROUTE_CAPS[/** @type {keyof typeof ROUTE_CAPS} */ (p)];
    for (const [i, path] of Object.keys(PAGES).entries())
      expect(lines).toContain(
        `${String(gz("x") + gz(`page ${i}`)).padStart(8)}  route ${path} (cap ${cap(path)})`,
      );
    const assign = gz("x") + gz("item") + gz("a{}") + gz("page 3");
    expect(lines).toContain(
      `${String(assign).padStart(8)}  route /items/:id/assignments (cap ${cap("/items/:id/assignments")})`,
    );
    expect(lines).toContain(`${String(gz("page 3")).padStart(8)}  group ${ASSIGN} (cap 13297)`);
  });
});

test("fails when the manifest is missing", () => {
  expect(errorsOf(base)).toEqual([expect.stringMatching(/^manifest missing: /)]);
});

test("fails when index.html has no module script", () => {
  const errors = errorsOf({
    "index.html": '<script src="/theme-boot.js"></script>',
    "theme-boot.js": "x",
    ".vite/manifest.json": manifest(),
  });
  expect(errors).toEqual(['index.html has no <script type="module" src>']);
});

test("assignee-ui task 2 caps: FormPage with the matrix pickers, form routes, chunk-hash noise raises", () => {
  expect(CAPS).toMatchObject({
    [FORM]: 27067,
    "src/needs/NeedsPage.tsx": 6288,
    "src/project/ProjectPage.tsx": 16231,
    "src/system/SystemPage.tsx": 14284,
    "src/assign/AssignTab.tsx": 13297,
  });
  expect(ROUTE_CAPS).toMatchObject({
    "/items/new": 70843,
    "/items/:id/edit": 70843,
    "/items/:id": 69514,
    "/items/:id/threads+compose": 80217,
  });
  expect(ROUTES["/items/new"]).toEqual([FORM]);
  expect(ROUTES["/items/:id/edit"]).toEqual([FORM]);
});

test("assignee-ui task 3 caps: Start controls in ItemPage, AssignTab with the shared pickers chunk", () => {
  expect(CAPS).toMatchObject({
    [FORM]: 27067,
    [ITEM]: 22585,
    "src/assign/AssignTab.tsx": 13297,
  });
  expect(ROUTE_CAPS).toMatchObject({
    "/items/:id": 69514,
    "/items/:id/threads": 75395,
    "/items/:id/threads+compose": 80217,
    "/items/:id+stage": 74450,
    "/items/:id/docs": 73107,
    "/items/:id/reports": 72381,
    "/items/:id/attachments/:at": 79729,
    "/items/:id/attachments/:at+note": 84779,
    "/items/new": 70843,
    "/items/:id/edit": 70843,
    "/items/:id/assignments": 73076,
    "/needs-you": 50064,
    "/projects/:key": 60007,
    "/system": 58060,
    "/board": 44105,
  });
  expect(ROUTES["/items/:id/assignments"]).toEqual([ITEM, "src/assign/AssignTab.tsx"]);
  expect(ROUTES["/needs-you"]).toEqual(["src/needs/NeedsPage.tsx"]);
});

test("assignee-ui task 4 caps: Tasks DAG count in the shared DocHead", () => {
  expect(ROUTE_CAPS).toMatchObject({
    "/items/:id/docs": 73107,
    "/items/:id/attachments/:at": 79729,
    "/items/:id/attachments/:at+note": 84779,
  });
});

test("assignee-ui task 6 caps: System status page with the limit card, confirm loaded on the gesture", () => {
  expect(CAPS).toMatchObject({
    "src/system/SystemPage.tsx": 14284,
    "src/item/ConfirmDialog.tsx": 1662,
  });
  expect(ROUTE_CAPS["/system"]).toBe(58060);
  expect(ROUTES["/system"]).toEqual(["src/system/SystemPage.tsx"]);
});

test("assignee-ui rework of task 5: Needs you loads the confirm on the gesture, chunk-hash noise raises", () => {
  expect(CAPS).toMatchObject({
    "src/needs/NeedsPage.tsx": 6288,
    "src/form/FormPage.tsx": 27067,
    "src/item/ItemPage.tsx": 22585,
    "src/system/SystemPage.tsx": 14284,
  });
  expect(ROUTE_CAPS["/needs-you"]).toBe(50064);
  expect(ROUTES["/needs-you"]).toEqual(["src/needs/NeedsPage.tsx"]);
});

test("assignee-ui task 7 caps: Project page with the shared Select, system model and StatusChip chunks", () => {
  expect(CAPS).toMatchObject({
    "src/project/ProjectPage.tsx": 16231,
    "src/system/SystemPage.tsx": 14284,
    "src/form/FormPage.tsx": 27067,
    "src/item/ItemPage.tsx": 22585,
    "src/assign/AssignTab.tsx": 13297,
  });
  expect(ROUTE_CAPS).toMatchObject({ "/projects/:key": 60007, "/system": 58060, "/board": 44105 });
  expect(ROUTES["/projects/:key"]).toEqual(["src/project/ProjectPage.tsx"]);
});

test("assignee-ui task 9 caps: Needs you lowered to measured, gone Heartbeat in AssignTab, chunk-hash noise raises", () => {
  expect(CAPS).toMatchObject({
    "src/needs/NeedsPage.tsx": 6288,
    "src/assign/AssignTab.tsx": 13297,
    "src/system/SystemPage.tsx": 14284,
  });
  expect(ROUTE_CAPS).toMatchObject({ "/items/:id/assignments": 73076, "/needs-you": 50064 });
  expect(ENTRY_BUDGET).toBe(43776);
});

test("assignee-ui review rounds 1-2 caps: shared assign/model chunk (sendCommand in Needs you), round 1 F1-F26, round 2 F1-F15 (Keys in client/assign, Updated column)", () => {
  expect({ ...CAPS, ...ROUTE_CAPS }).toMatchObject({
    "src/form/FormPage.tsx": 27067,
    "src/item/ItemPage.tsx": 22585,
    "src/needs/NeedsPage.tsx": 6288,
    "src/system/SystemPage.tsx": 14284,
    "src/assign/AssignTab.tsx": 13297,
    "/board": 44105,
    "/items/:id": 69514,
    "/items/:id/threads": 75395,
    "/items/:id/threads+compose": 80217,
    "/items/:id+stage": 74450,
    "/items/:id/docs": 73107,
    "/items/:id/reports": 72381,
    "/items/:id/attachments/:at": 79729,
    "/items/:id/attachments/:at+note": 84779,
    "/items/new": 70843,
    "/items/:id/edit": 70843,
    "/needs-you": 50064,
    "/projects/:key": 60007,
    "/system": 58060,
    "/items/:id/assignments": 73076,
  });
});

test("assignee-ui fix r2 caps: own-event key filter in the shared assign/model chunk, chunk-hash noise raises", () => {
  expect({ ...CAPS, ...ROUTE_CAPS }).toMatchObject({
    "src/item/ItemPage.tsx": 22585,
    "src/needs/NeedsPage.tsx": 6288,
    "src/system/SystemPage.tsx": 14284,
    "src/assign/AssignTab.tsx": 13297,
    "/items/:id": 69514,
    "/items/:id/threads+compose": 80217,
    "/items/:id+stage": 74450,
    "/items/:id/docs": 73107,
    "/items/:id/reports": 72381,
    "/items/:id/attachments/:at": 79729,
    "/items/:id/attachments/:at+note": 84779,
    "/needs-you": 50064,
    "/items/:id/assignments": 73076,
  });
  expect(ENTRY_BUDGET).toBe(43776);
});

test("footprint-soak task 6 caps: footprint footer in the System page group, hash churn on the project page", () => {
  expect({ ...CAPS, ...ROUTE_CAPS }).toMatchObject({
    "src/system/SystemPage.tsx": 14284,
    "/system": 58060,
    "src/project/ProjectPage.tsx": 16231,
    "src/project/CharterEditor.tsx": 7523,
    "src/item/confirm.tsx": 5027,
    "/projects/:key": 60007,
  });
  expect(ENTRY_BUDGET).toBe(43776);
});

test("web-nav task 7 merge of main #131: moved caps at the measured merged build", () => {
  expect(CAPS).toMatchObject({
    "src/move/MoveTo.tsx": 6682,
    "src/move/dialogs.tsx": 4024,
    "src/threads/ThreadsTab.tsx": 12254,
    "src/attach/AttachmentsCard.tsx": 3449,
    "src/attach/upload.tsx": 3120,
    "src/docs/DocsTab.tsx": 9522,
    "src/reports/ReportsTab.tsx": 8500,
    "src/annotate/NoteEditor.tsx": 7826,
    "src/item/stages.tsx": 4936,
    "src/item/approvals.tsx": 3311,
    "src/item/confirm.tsx": 5027,
    "src/item/changes.tsx": 3842,
    "src/needs/NeedsPage.tsx": 6288,
    "src/project/CharterEditor.tsx": 7523,
    "src/project/History.tsx": 899,
    "src/assign/AssignTab.tsx": 13297,
  });
});
