// Fails the build when the entry or a lazy group grows more than SLACK over its recorded size (gzip level 9),
// when the entry gets a new static module or preload path, or when a module gets a new import(). The numbers and lists stand in size-limits.mjs.
import { existsSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { basename, extname, join, normalize, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";
import * as LIMITS from "./size-limits.mjs";

/**
 * A route is the entry plus these groups. It has no limit of its own: it cannot outgrow the sum of its parts.
 * @type {Record<string, string[]>}
 */
export const ROUTES = {
  "/board": ["src/board/search.ts"],
  "/items/:id": [
    "src/item/ItemPage.tsx",
    "src/attach/AttachmentsCard.tsx",
    "src/item/RoleAgents.tsx",
  ],
  "/items/:id/threads": ["src/item/ItemPage.tsx", "src/threads/ThreadsTab.tsx"],
  "/items/:id/threads+compose": [
    "src/item/ItemPage.tsx",
    "src/threads/ThreadsTab.tsx",
    "src/threads/Composer.tsx",
  ],
  "/items/:id+stage": [
    "src/item/ItemPage.tsx",
    "src/attach/AttachmentsCard.tsx",
    "src/item/stages.tsx",
  ],
  "/items/:id/docs": ["src/item/ItemPage.tsx", "src/docs/DocsTab.tsx"],
  "/items/:id/reports": ["src/item/ItemPage.tsx", "src/reports/ReportsTab.tsx"],
  "/items/:id/attachments/:at": ["src/item/ItemPage.tsx", "src/annotate/AnnotateView.tsx"],
  "/items/:id/attachments/:at+note": [
    "src/item/ItemPage.tsx",
    "src/annotate/AnnotateView.tsx",
    "src/annotate/NoteEditor.tsx",
  ],
  "/items/:id+description-notes": [
    "src/item/ItemPage.tsx",
    "src/attach/AttachmentsCard.tsx",
    "src/annotate/DescriptionNotes.tsx",
    "src/annotate/NoteEditor.tsx",
  ],
  "/items/new": ["src/form/FormPage.tsx"],
  "/items/:id/edit": ["src/form/FormPage.tsx"],
  "/needs-you": ["src/needs/NeedsPage.tsx"],
  "/projects": ["src/project/ProjectPage.tsx"],
  "/projects/:key": ["src/project/ProjectPage.tsx"],
  "/system": ["src/system/SystemPage.tsx"],
  "/settings": ["src/system/SystemPage.tsx", "src/system/RoleDefaults.tsx"],
  "/items/:id/assignments": ["src/item/ItemPage.tsx", "src/assign/AssignTab.tsx"],
};

/** @param {string} dir */
export function measure(dir) {
  const files = [];
  for (const entry of readdirSync(dir, { recursive: true, withFileTypes: true })) {
    if (!entry.isFile() || !/\.(js|css)$/.test(entry.name)) continue;
    const file = join(entry.parentPath, entry.name);
    files.push({
      file: relative(dir, file),
      gzip: gzipSync(readFileSync(file), { level: 9 }).length,
    });
  }
  files.sort((a, b) => a.file.localeCompare(b.file));
  return { files, total: files.reduce((sum, f) => sum + f.gzip, 0) };
}

/**
 * Files `index.html` loads up front: script src, stylesheet and modulepreload hrefs, dist-relative.
 * shortcut: regex over Vite's own index.html output, breaks on hand-written HTML with odd quoting or comments; switch to an HTML parser if index.html stops being Vite-generated.
 * @param {string} dir
 */
export function entryFiles(dir) {
  const html = readFileSync(join(dir, "index.html"), "utf8");
  const attr = (/** @type {string} */ tag, /** @type {string} */ name) =>
    tag.match(new RegExp(`\\s${name}=["']([^"']*)["']`))?.[1];
  const refs = new Set();
  let module = false;
  for (const [tag] of html.matchAll(/<(script|link)\b[^>]*>/g)) {
    let ref;
    if (tag.startsWith("<script")) {
      ref = attr(tag, "src");
      if (ref && attr(tag, "type") === "module") module = true;
    } else if (["stylesheet", "modulepreload"].includes(attr(tag, "rel") ?? "")) {
      ref = attr(tag, "href");
    }
    if (ref) refs.add(normalize(ref.replace(/^\//, "")));
  }
  if (!module) throw new Error('index.html has no <script type="module" src>');
  return refs;
}

/**
 * @typedef {{ file: string, src?: string, name?: string, isEntry?: boolean, isDynamicEntry?: boolean,
 *   imports?: string[], dynamicImports?: string[], css?: string[], assets?: string[] }} Chunk
 */

/**
 * Lazy groups from a Vite manifest: one per dynamic entry, its file + css + transitive non-entry imports.
 * A chunk counts as a dynamic entry when flagged or dynamically imported: Vite drops the flag and `src`
 * on a dynamic target that is also imported statically, so such a chunk is keyed by the recorded part whose file name matches its `name`.
 * A static import of another dynamic entry with its own recorded size is not walked when the importing group is on a route:
 * it is listed in `skips`, and `check` fails any route that has the importing group without the imported one
 * (foreman msg_663362afa283). A group on no route walks it, so its size counts the imported bytes (foreman msg_e01fca2417da).
 * A `?worker&url` bundle (mermaid's frame) has no chunks in the manifest, only an asset: all of `loose` counts in the group with that asset.
 * @param {Record<string, Chunk>} manifest
 * @param {Set<string>} entry dist-relative files index.html loads
 * @param {string[]} loose .js files in dist that are no chunk of the manifest
 * @param {Record<string, number>} sizes recorded size per group
 */
export function groups(manifest, entry, loose, sizes) {
  const dynamic = new Set(Object.values(manifest).flatMap((c) => c.dynamicImports ?? []));
  for (const [key, c] of Object.entries(manifest)) if (c.isDynamicEntry) dynamic.add(key);
  const isEntry = (/** @type {string} */ key) => entry.has(normalize(manifest[key].file));
  const srcOf = (/** @type {string} */ key) => {
    const c = manifest[key];
    return c.src ?? Object.keys(sizes).find((k) => basename(k, extname(k)) === c.name) ?? key;
  };
  const recorded = (/** @type {string} */ key) => dynamic.has(key) && srcOf(key) in sizes;
  /** @type {Map<string, Set<string>>} */
  const out = new Map();
  /** @type {Map<string, Set<string>>} */
  const skips = new Map();
  const grouped = new Set();
  for (const key of dynamic) {
    const src = srcOf(key);
    const onRoute = Object.values(ROUTES).some((srcs) => srcs.includes(src));
    const files = new Set();
    const skipped = new Set();
    const seen = new Set();
    const walk = (/** @type {string} */ k) => {
      if (seen.has(k)) return;
      seen.add(k);
      const chunk = manifest[k];
      for (const f of [chunk.file, ...(chunk.css ?? [])]) files.add(normalize(f));
      for (const i of chunk.imports ?? []) {
        if (isEntry(i)) continue;
        if (onRoute && i !== key && recorded(i)) skipped.add(srcOf(i));
        else walk(i);
      }
      if (chunk.assets?.some((f) => f.endsWith(".js"))) for (const f of loose) files.add(f);
    };
    walk(key);
    for (const f of files) grouped.add(f);
    // A static import can pull a dynamic target into the entry. It is no lazy part then, but its worker files are no orphans.
    if (isEntry(key)) continue;
    out.set(src, files);
    if (skipped.size) skips.set(src, skipped);
  }
  const orphans = [...Object.values(manifest).map((c) => normalize(c.file)), ...loose].filter(
    (f) => f.endsWith(".js") && !entry.has(f) && !grouped.has(f),
  );
  return { groups: out, orphans, skips };
}

/**
 * Hashless names of the files the entry lists for preloading before its `import()` calls: each one costs entry bytes.
 * @param {Record<string, Chunk>} manifest
 * @param {Set<string>} entry
 */
function preloads(manifest, entry) {
  const seen = new Set();
  const files = new Set();
  const walk = (/** @type {string} */ key) => {
    const c = manifest[key];
    if (seen.has(key) || entry.has(normalize(c.file))) return;
    seen.add(key);
    for (const f of [c.file, ...(c.css ?? [])]) files.add(f);
    for (const i of c.imports ?? []) walk(i);
  };
  for (const c of Object.values(manifest))
    if (entry.has(normalize(c.file))) for (const d of c.dynamicImports ?? []) walk(d);
  return [...files].map((f) => basename(f).replace(/-[\w-]{8}(\.\w+)$/, "$1"));
}

/**
 * Vite plugin: writes what the manifest does not hold: the modules bundled into the entry to `.vite/entry-modules.json`,
 * and each bundled module with the modules it loads with `import()` to `.vite/lazy-imports.json`.
 * @returns {import("vite").Plugin}
 */
export function entryModules() {
  let root = "";
  return {
    name: "entry-modules",
    configResolved(config) {
      root = `${config.root}/`;
    },
    generateBundle(_, bundle) {
      const name = (/** @type {string} */ id) =>
        id
          .replace(/^\0/, "")
          .replace(/^.*\/node_modules\//, "npm:")
          .replace(root, "");
      const emit = (/** @type {string} */ file, /** @type {Set<string>} */ names) =>
        this.emitFile({
          type: "asset",
          fileName: `.vite/${file}`,
          source: JSON.stringify([...names].sort()),
        });
      const ids = new Set();
      const lazy = new Set();
      const seen = new Set();
      const walk = (/** @type {string} */ file) => {
        const c = bundle[file];
        if (seen.has(file) || c?.type !== "chunk") return;
        seen.add(file);
        for (const id of c.moduleIds) ids.add(name(id));
        for (const i of c.imports) walk(i);
      };
      for (const c of Object.values(bundle)) {
        if (c.type !== "chunk") continue;
        if (c.isEntry) walk(c.fileName);
        for (const id of c.moduleIds)
          for (const to of this.getModuleInfo(id)?.dynamicallyImportedIds ?? [])
            lazy.add(`${name(id)} > ${name(to)}`);
      }
      emit("entry-modules.json", ids);
      emit("lazy-imports.json", lazy);
    },
  };
}

/**
 * Items of `a` that `b` lacks. Repeats count: several chunks share a name such as model.js.
 * @param {string[]} a
 * @param {string[]} b
 */
function minus(a, b) {
  const left = [...b];
  return a.filter((x) => {
    const i = left.indexOf(x);
    if (i >= 0) left.splice(i, 1);
    return i < 0;
  });
}

/**
 * @param {string} dir
 * @param {{ SLACK: number, SIZES: Record<string, number>, ENTRY_MODULES: string[], ENTRY_PRELOADS: string[], LAZY_IMPORTS: string[] }} limits
 */
export function check(dir, limits = LIMITS) {
  const { SLACK } = limits;
  const { entry: entrySize, ...sizes } = limits.SIZES;
  /** @type {string[]} */
  const lines = [];
  /** @type {string[]} */
  const errors = [];
  const vite = join(dir, ".vite");
  const read = (/** @type {string} */ file, /** @type {string} */ what) => {
    const path = join(vite, file);
    if (existsSync(path)) return JSON.parse(readFileSync(path, "utf8"));
    errors.push(`${what} missing: ${path}`);
  };
  const manifest = read("manifest.json", "manifest");
  /** @type {string[] | undefined} */
  const modules = read("entry-modules.json", "entry module list");
  /** @type {string[] | undefined} */
  const imports = read("lazy-imports.json", "lazy import list");
  rmSync(vite, { recursive: true, force: true });
  let entry;
  try {
    entry = entryFiles(dir);
  } catch (e) {
    errors.push(e instanceof Error ? e.message : String(e));
  }
  if (!manifest || !modules || !imports || !entry) return { lines, errors };

  const { files, total } = measure(dir);
  const size = new Map(files.map((f) => [f.file, f.gzip]));
  const sum = (/** @type {Iterable<string>} */ fs) => {
    let n = 0;
    for (const f of fs) n += size.get(f) ?? 0;
    return n;
  };
  for (const f of files) {
    lines.push(
      `${String(f.gzip).padStart(8)}  ${entry.has(f.file) ? "entry" : "lazy "}  ${f.file}`,
    );
  }
  const chunks = new Set(Object.values(manifest).map((c) => normalize(c.file)));
  const loose = files
    .map((f) => f.file)
    .filter((f) => f.endsWith(".js") && !entry.has(f) && !chunks.has(f));
  const { groups: built, orphans, skips } = groups(manifest, entry, loose, sizes);
  const pad = (/** @type {number} */ n) => String(n).padStart(8);
  const signed = (/** @type {number} */ n) => (n < 0 ? `${n}` : `+${n}`);
  const compare = (
    /** @type {string} */ name,
    /** @type {number} */ bytes,
    /** @type {number} */ size,
    note = "",
  ) => {
    const grown = bytes - size;
    lines.push(`${pad(bytes)}  ${name} (recorded ${size}, ${signed(grown)})${note}`);
    if (grown > SLACK)
      errors.push(
        `${name} grew ${grown} B, ${SLACK} B allowed: ${size} B recorded, ${bytes} B now. To accept, set "${name}": ${bytes} in SIZES`,
      );
  };
  for (const src of new Set([...Object.keys(sizes), ...built.keys()])) {
    const g = built.get(src);
    const bytes = g ? sum(g) : 0;
    if (src in sizes) compare(src, bytes, sizes[src], g ? "" : " (not built)");
    else
      errors.push(`new lazy part ${src}: ${bytes} B. To accept, add "${src}": ${bytes} to SIZES`);
  }
  for (const f of orphans) errors.push(`chunk ${f} is in no group`);
  for (const [path, srcs] of Object.entries(ROUTES)) {
    const bytes = sum(new Set([...entry, ...srcs.flatMap((s) => [...(built.get(s) ?? [])])]));
    lines.push(`${pad(bytes)}  route ${path}`);
    for (const s of srcs)
      for (const i of skips.get(s) ?? [])
        if (!srcs.includes(i)) errors.push(`route ${path} has ${s} without ${i}, which it imports`);
  }
  const entryTotal = sum(entry);
  compare("entry", entryTotal, entrySize);
  const delta = `(entry is ${signed(entryTotal - entrySize)} B from its recorded size)`;
  for (const [list, what, now, note] of /** @type {const} */ ([
    ["ENTRY_MODULES", "entry has a new module", modules, ` ${delta}`],
    ["ENTRY_PRELOADS", "entry has a new preload path", preloads(manifest, entry), ` ${delta}`],
    ["LAZY_IMPORTS", "new import()", imports, ""],
  ])) {
    for (const x of minus(now, limits[list]))
      errors.push(`${what} ${x}${note}. To accept, add "${x}" to ${list}`);
    for (const x of minus(limits[list], now))
      lines.push(`    note  ${x} is gone: drop it from ${list}`);
  }
  lines.push(`${pad(total)}  total (no limit)`);
  return { lines, errors };
}

const HELP = `
What to do (the numbers and lists are in web/scripts/size-limits.mjs):
1. Build main too and compare the sizes above. The growth can be the sum of several merged PRs.
2. Look for an import that brings in more than the change needs. Load it lazily if the page works the same.
3. Never drop a function to save size. If the growth is needed, ask the coordinator with these numbers,
   then change only the lines named above and give the reason in the PR body.`;

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { lines, errors } = check(
    process.argv[2] ?? fileURLToPath(new URL("../dist", import.meta.url)),
  );
  for (const l of lines) console.log(l);
  for (const e of errors) console.error(e);
  if (errors.length) {
    console.error(HELP);
    process.exitCode = 1;
  }
}
