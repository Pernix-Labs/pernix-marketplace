// Fails the build when gzip (level 9) of the entry chunk or of all dist JS + CSS exceeds its budget (B1, DS16).
import { readdirSync, readFileSync } from "node:fs";
import { join, normalize, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

export const ENTRY_BUDGET = 40960;
export const TOTAL_BUDGET = 57344;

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

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const dir = process.argv[2] ?? fileURLToPath(new URL("../dist", import.meta.url));
  let entry;
  try {
    entry = entryFiles(dir);
  } catch (e) {
    console.error(e instanceof Error ? e.message : e);
    process.exit(1);
  }
  const { files, total } = measure(dir);
  let entryTotal = 0;
  for (const f of files) {
    const isEntry = entry.has(f.file);
    if (isEntry) entryTotal += f.gzip;
    console.log(`${String(f.gzip).padStart(8)}  ${isEntry ? "entry" : "lazy "}  ${f.file}`);
  }
  console.log(`${String(entryTotal).padStart(8)}  entry (budget ${ENTRY_BUDGET})`);
  console.log(`${String(total).padStart(8)}  total (budget ${TOTAL_BUDGET})`);
  let fail = false;
  if (entryTotal > ENTRY_BUDGET) {
    console.error(`entry over budget by ${entryTotal - ENTRY_BUDGET} B`);
    fail = true;
  }
  if (total > TOTAL_BUDGET) {
    console.error(`total over budget by ${total - TOTAL_BUDGET} B`);
    fail = true;
  }
  if (fail) process.exit(1);
}
