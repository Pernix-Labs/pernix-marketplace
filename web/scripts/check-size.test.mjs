import { spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";
import { build } from "vite";
import { expect, test } from "vitest";
import { check, entryFiles, entryModules, measure, ROUTES } from "./check-size.mjs";
import * as LIMITS from "./size-limits.mjs";

const script = fileURLToPath(new URL("./check-size.mjs", import.meta.url));
const gz = (/** @type {string | Uint8Array} */ s) => gzipSync(s, { level: 9 }).length;
const html =
  '<script src="/theme-boot.js"></script>' +
  '<script type="module" crossorigin src="/assets/index-a.js"></script>' +
  '<link rel="modulepreload" crossorigin href="/assets/shared-b.js">' +
  '<link rel="stylesheet" crossorigin href="/assets/index-c.css">';
const ITEM = "src/item/ItemPage.tsx";
const FORM = "src/form/FormPage.tsx";
const MOVE = "src/move/MoveTo.tsx";
const THREADS = "src/threads/ThreadsTab.tsx";
const COMPOSE = "src/threads/Composer.tsx";

/** The tests' own limits, so a change of the real sizes never reaches them. Every part has size 0. */
const limits = (/** @type {Partial<typeof LIMITS>} */ over = {}) => ({
  SLACK: 1000,
  ENTRY_MODULES: ["src/test-main.ts"],
  ENTRY_PRELOADS: ["item-d.js", "item-e.css"],
  LAZY_IMPORTS: ["src/test-main.ts > src/item/ItemPage.tsx"],
  ...over,
  SIZES: Object.fromEntries([
    ...["entry", ...Object.keys(LIMITS.SIZES)].map((k) => [k, 0]),
    ...Object.entries(over.SIZES ?? {}),
  ]),
});
/** Accepts every module and preload path of a test that is about something else. */
const names = (/** @type {string[]} */ ...more) =>
  limits({ ENTRY_PRELOADS: ["item-d.js", "item-e.css", ...more] });
const row = (/** @type {number} */ bytes, /** @type {string} */ name) =>
  `${String(bytes).padStart(8)}  ${name} (recorded 0, +${bytes})`;
const route = (/** @type {number} */ bytes, /** @type {string} */ path) =>
  `${String(bytes).padStart(8)}  route ${path}`;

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
  ".vite/entry-modules.json": '["src/test-main.ts"]',
  ".vite/lazy-imports.json": '["src/test-main.ts > src/item/ItemPage.tsx"]',
};
/** @param {string} dir */
const run = (dir) => spawnSync(process.execPath, [script, dir], { encoding: "utf8" });
const errorsOf = (
  /** @type {Record<string, string | Uint8Array>} */ files,
  /** @type {typeof LIMITS} */ lim = limits(),
) => {
  /** @type {string[]} */
  let errors = [];
  withDist(files, (dir) => {
    errors = check(dir, lim).errors;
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
    const { lines, errors } = check(dir, names("shared-g.js", "shared-h.css"));
    expect(errors).toEqual([]);
    const sharedBytes = gz(shared) + gz("b{}");
    const item = gz("item") + gz("a{}") + sharedBytes;
    const form = gz("form") + sharedBytes;
    expect(lines).toContain(row(item, ITEM));
    expect(lines).toContain(row(form, FORM));
    expect(lines).toContain(route(gz("x") + item, "/items/:id"));
    expect(lines).toContain(route(gz("x") + form, "/items/new"));
    expect(lines).toContain(route(gz("x"), "/board"));
    expect(lines).toContain(row(gz("x"), "entry"));
  });
});

test("dynamically imported chunk without src is keyed by the recorded part matching its name", () => {
  const m = JSON.parse(manifest());
  m["index.html"].dynamicImports.push("_MoveTo.js");
  m["_MoveTo.js"] = { file: "assets/move-m.js", name: "MoveTo", imports: ["index.html"] };
  withDist(
    { ...base, "assets/move-m.js": "mv", ".vite/manifest.json": JSON.stringify(m) },
    (dir) => {
      const { lines, errors } = check(dir, names("move-m.js"));
      expect(errors).toEqual([]);
      expect(lines).toContain(row(gz("mv"), MOVE));
    },
  );
});

test("(c) a group statically importing another recorded group not on its route fails", () => {
  const m = JSON.parse(manifest());
  m["index.html"].dynamicImports.push(MOVE);
  m[MOVE] = { file: "assets/move-m.js", src: MOVE, isDynamicEntry: true, imports: ["index.html"] };
  m[ITEM].imports.push(MOVE);
  withDist(
    { ...base, "assets/move-m.js": "mv", ".vite/manifest.json": JSON.stringify(m) },
    (dir) => {
      const { lines, errors } = check(dir, names("move-m.js"));
      expect(lines).toContain(row(gz("item") + gz("a{}"), ITEM));
      expect(lines).toContain(row(gz("mv"), MOVE));
      expect(errors).toContain(`route /items/:id has ${ITEM} without ${MOVE}, which it imports`);
    },
  );
});

test("(d) a group on no route counts the recorded group it statically imports", () => {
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
    const { lines, errors } = check(dir, names("move-m.js", "dialogs-g.js"));
    expect(errors).toEqual([]);
    expect(lines).toContain(row(gz("mv") + gz("dialogs"), MOVE));
    expect(lines).toContain(row(gz("dialogs"), DIALOGS));
  });
});

test("(a) threads group skips the ItemPage chunk it imports; (b) the threads route counts ItemPage once", () => {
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
      const { lines, errors } = check(dir, limits());
      expect(errors).toEqual([]);
      expect(lines).toContain(row(gz("threads"), THREADS));
      expect(lines).toContain(
        route(gz("x") + gz("item") + gz("a{}") + gz("threads"), "/items/:id/threads"),
      );
    },
  );
});

test("a recorded part missing from the build counts 0 and prints (not built)", () => {
  withDist({ ...base, ".vite/manifest.json": manifest() }, (dir) => {
    const lim = limits({ SIZES: { [FORM]: 5 } });
    expect(check(dir, lim).lines).toContain(`       0  ${FORM} (recorded 5, -5) (not built)`);
  });
});

test("every part of a route has a recorded size", () => {
  expect(Object.keys(LIMITS.SIZES)).toEqual(
    expect.arrayContaining(["entry", ...Object.values(ROUTES).flat()]),
  );
});

test("growth up to SLACK passes, one byte more fails naming part, growth and the line to change", () => {
  const item = randomBytes(5000);
  const entry = randomBytes(5000);
  const files = {
    ...base,
    "assets/index-a.js": entry,
    "assets/item-d.js": item,
    ".vite/manifest.json": manifest(),
  };
  /** @type {Record<string, number>} */
  const bytes = { entry: gz(entry), [ITEM]: gz(item) + gz("a{}") };
  const at = (/** @type {number} */ grown) =>
    limits({
      SIZES: Object.fromEntries(Object.entries(bytes).map(([k, v]) => [k, v - grown])),
    });
  expect(errorsOf(files, at(1000))).toEqual([]);
  expect(errorsOf(files, at(1001))).toEqual(
    [ITEM, "entry"].map(
      (k) =>
        `${k} grew 1001 B, 1000 B allowed: ${bytes[k] - 1001} B recorded, ${bytes[k]} B now. To accept, set "${k}": ${bytes[k]} in SIZES`,
    ),
  );
});

test("a small new module on the entry fails by name, one that left only prints a note", () => {
  const files = {
    ...base,
    ".vite/entry-modules.json": '["src/test-main.ts","src/ui/tiny.ts"]',
    ".vite/manifest.json": manifest(),
  };
  const lim = limits({ SIZES: { entry: gz("x") - 7 } });
  expect(errorsOf(files, lim)).toEqual([
    'entry has a new module src/ui/tiny.ts (entry is +7 B from its recorded size). To accept, add "src/ui/tiny.ts" to ENTRY_MODULES',
  ]);
  withDist({ ...base, ".vite/manifest.json": manifest() }, (dir) => {
    const { lines, errors } = check(
      dir,
      limits({ ENTRY_MODULES: ["src/test-main.ts", "src/old.ts"] }),
    );
    expect(errors).toEqual([]);
    expect(lines).toContain("    note  src/old.ts is gone: drop it from ENTRY_MODULES");
  });
});

test("a new chunk behind an entry import() fails by name, also when its name is already taken", () => {
  const m = JSON.parse(manifest());
  m[ITEM].imports.push("_one.js", "_two.js");
  m["_one.js"] = { file: "assets/model-C2LAe9sH.js" };
  m["_two.js"] = { file: "assets/model--79usTZR.js" };
  const files = {
    ...base,
    "assets/model-C2LAe9sH.js": "1",
    "assets/model--79usTZR.js": "2",
    ".vite/manifest.json": JSON.stringify(m),
  };
  expect(errorsOf(files, names("model.js", "model.js"))).toEqual([]);
  expect(errorsOf(files, names("model.js"))).toEqual([
    expect.stringMatching(/^entry has a new preload path model\.js .* to ENTRY_PRELOADS$/),
  ]);
});

test("a new import() of a known part fails naming both modules, on the entry and on a lazy page", () => {
  const known = "src/test-main.ts > src/item/ItemPage.tsx";
  const added = [
    "src/board/BoardPage.tsx > src/project/ProjectPage.tsx",
    "src/needs/NeedsPage.tsx > src/ui/diagram.ts",
  ];
  const files = {
    ...base,
    ".vite/lazy-imports.json": JSON.stringify([known, ...added]),
    ".vite/manifest.json": manifest(),
  };
  expect(errorsOf(files)).toEqual(
    added.map((x) => `new import() ${x}. To accept, add "${x}" to LAZY_IMPORTS`),
  );
  expect(errorsOf(files, limits({ LAZY_IMPORTS: [known, ...added] }))).toEqual([]);
});

test("a module of the entry that is also loaded with import() is no lazy part, its worker files no orphans", () => {
  const m = JSON.parse(manifest());
  m["index.html"].dynamicImports.push("index.html");
  m["index.html"].isDynamicEntry = true;
  m["index.html"].assets = ["assets/frame-f.js"];
  const files = { ...base, "assets/frame-f.js": "frame", "assets/flow-g.js": "flow" };
  expect(errorsOf({ ...files, ".vite/manifest.json": JSON.stringify(m) })).toEqual([]);
});

test("entryModules writes the static modules of the entry and every import() pair", {
  timeout: 60_000,
}, async () => {
  const root = realpathSync.native(mkdtempSync(join(tmpdir(), "entry-modules-")));
  try {
    mkdirSync(join(root, "src"));
    writeFileSync(join(root, "index.html"), '<script type="module" src="/src/main.ts"></script>');
    writeFileSync(
      join(root, "src/main.ts"),
      'import { a } from "./a";\nimport("./lazy").then((m) => console.log(a, m.b));\nimport("./other");',
    );
    writeFileSync(join(root, "src/a.ts"), "export const a = Math.random();");
    writeFileSync(
      join(root, "src/lazy.ts"),
      'export const b = Math.random();\nimport("./other").then((m) => console.log(m.c));',
    );
    writeFileSync(join(root, "src/other.ts"), "export const c = Math.random();");
    await build({ root, configFile: false, logLevel: "silent", plugins: [entryModules()] });
    const ids = JSON.parse(readFileSync(join(root, "dist/.vite/entry-modules.json"), "utf8"));
    expect(ids).toEqual(expect.arrayContaining(["index.html", "src/a.ts", "src/main.ts"]));
    expect(ids).not.toContain("src/lazy.ts");
    expect(JSON.parse(readFileSync(join(root, "dist/.vite/lazy-imports.json"), "utf8"))).toEqual([
      "src/lazy.ts > src/other.ts",
      "src/main.ts > src/lazy.ts",
      "src/main.ts > src/other.ts",
    ]);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("total never fails; exit 1 prints the errors and what to do; dist/.vite removed", () => {
  const big = randomBytes(64 * 1024);
  const files = { ...base, "assets/big.css": big, ".vite/manifest.json": manifest() };
  expect(errorsOf(files)).toEqual([]);
  withDist(files, (dir) => {
    // The script reads the real limits, which do not know this test's entry module.
    const res = run(dir);
    expect(res.status).toBe(1);
    expect(res.stdout).toMatch(/\s\d+ {2}total \(no limit\)/);
    expect(res.stderr).toContain("entry has a new module src/test-main.ts");
    expect(res.stderr).toContain("web/scripts/size-limits.mjs");
    expect(res.stderr).toContain("Never drop a function to save size");
    expect(existsSync(join(dir, ".vite"))).toBe(false);
    expect(existsSync(join(dir, "index.html"))).toBe(true);
  });
  const empty = { ".vite/entry-modules.json": "[]", ".vite/lazy-imports.json": "[]" };
  withDist({ ...files, ...empty }, (dir) => {
    const m = JSON.parse(manifest());
    m["index.html"].dynamicImports = [];
    delete m[ITEM];
    writeFileSync(join(dir, ".vite/manifest.json"), JSON.stringify(m));
    rmSync(join(dir, "assets/item-d.js"));
    expect(run(dir).status).toBe(0);
  });
});

test("fails naming a lazy part with no recorded size", () => {
  const errors = errorsOf({
    ...base,
    "assets/other.js": "o",
    ".vite/manifest.json": manifest({
      "src/Other.tsx": { file: "assets/other.js", src: "src/Other.tsx", isDynamicEntry: true },
    }),
  });
  expect(errors).toEqual([
    `new lazy part src/Other.tsx: ${gz("o")} B. To accept, add "src/Other.tsx": ${gz("o")} to SIZES`,
  ]);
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
    ".vite/manifest.json": m,
  };
  withDist(files, (dir) => {
    const { lines, errors } = check(dir, limits());
    expect(errors).toEqual([]);
    expect(lines).toContain(row(gz("d") + gz("frame") + gz("flow"), DIAGRAM));
  });
});

test("fails naming a non-entry chunk in no group", () => {
  const errors = errorsOf({
    ...base,
    "assets/lost.js": "l",
    ".vite/manifest.json": manifest({ "_lost.js": { file: "assets/lost.js" } }),
  });
  expect(errors).toEqual([`chunk ${join("assets", "lost.js")} is in no group`]);
});

test("threads read path is entry + item + threads; compose path adds the composer, shared chunk once", () => {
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
    const { lines, errors } = check(dir, names("threads-t.js", "html-h.js"));
    expect(errors).toEqual([]);
    const read = gz("x") + gz("item") + gz("a{}") + gz("threads") + gz("html");
    expect(lines).toContain(route(read, "/items/:id/threads"));
    expect(lines).toContain(route(read + gz("compose"), "/items/:id/threads+compose"));
  });
});

test("fails when the manifest or a module list is missing", () => {
  expect(errorsOf(base)).toEqual([expect.stringMatching(/^manifest missing: /)]);
  const { ".vite/entry-modules.json": _, ...noModules } = base;
  expect(errorsOf({ ...noModules, ".vite/manifest.json": manifest() })).toEqual([
    expect.stringMatching(/^entry module list missing: /),
  ]);
  const { ".vite/lazy-imports.json": __, ...noImports } = base;
  expect(errorsOf({ ...noImports, ".vite/manifest.json": manifest() })).toEqual([
    expect.stringMatching(/^lazy import list missing: /),
  ]);
});

test("fails when index.html has no module script", () => {
  const errors = errorsOf({
    "index.html": '<script src="/theme-boot.js"></script>',
    "theme-boot.js": "x",
    ".vite/manifest.json": manifest(),
    ".vite/entry-modules.json": "[]",
    ".vite/lazy-imports.json": "[]",
  });
  expect(errors).toEqual(['index.html has no <script type="module" src>']);
});
