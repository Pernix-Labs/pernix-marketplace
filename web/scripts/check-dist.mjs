// Fails the build if dist/ HTML, CSS or SVG references an external URL (R7.5).
// JS is not scanned: preact carries "http://www.w3.org/2000/svg" as a namespace string, not a fetch.
// SVG xmlns="http://www.w3.org/..." passes because xmlns is not a reference context.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

// One URL per context: src/href/poster attrs, CSS url(), @import "..", meta refresh content="..url=..".
const SINGLE =
  /(?:\b(?:src|href|poster)\s*=\s*["']?|url\(\s*["']?|@import\s+["']|\bcontent\s*=\s*["']?[^"'>]*?\burl\s*=\s*["']?)((?:https?:|\/\/)[^"')\s>]*)/gi;
// Comma lists: srcset="..", image-set(..). url() entries inside image-set are caught by SINGLE.
const LIST = /(?:\bsrcset\s*=\s*["']([^"']*)|image-set\(((?:[^()]|\([^()]*\))*)\))/gi;
const LIST_ITEM = /(?:^|,)\s*["']?((?:https?:|\/\/)[^"'\s,)]*)/g;

/** @param {string} text */
export function findExternalRefs(text) {
  const single = [...text.matchAll(SINGLE)].map((m) => m[1]);
  const listed = [...text.matchAll(LIST)].flatMap((m) =>
    [...(m[1] ?? m[2]).matchAll(LIST_ITEM)].map((i) => i[1]),
  );
  return [...single, ...listed];
}

/** @param {string} dir */
function scan(dir) {
  const bad = [];
  for (const entry of readdirSync(dir, { recursive: true, withFileTypes: true })) {
    if (!entry.isFile() || !/\.(html|css|svg)$/.test(entry.name)) continue;
    const file = join(entry.parentPath, entry.name);
    for (const ref of findExternalRefs(readFileSync(file, "utf8"))) bad.push(`${file}: ${ref}`);
  }
  return bad;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const bad = scan(fileURLToPath(new URL("../dist", import.meta.url)));
  for (const line of bad) console.error(`external reference: ${line}`);
  process.exitCode = bad.length ? 1 : 0;
}
