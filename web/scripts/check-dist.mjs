// Fails the build if dist/ HTML or CSS references an external URL (R7.5).
// JS is not scanned: preact carries "http://www.w3.org/2000/svg" as a namespace string, not a fetch.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const EXTERNAL =
  /(?:\b(?:src|href)\s*=\s*["']?|url\(\s*["']?|@import\s+(?:url\(\s*)?["']?)((?:https?:|\/\/)[^"')\s>]*)/gi;

export function findExternalRefs(text) {
  return [...text.matchAll(EXTERNAL)].map((m) => m[1]);
}

function scan(dir) {
  const bad = [];
  for (const entry of readdirSync(dir, { recursive: true, withFileTypes: true })) {
    if (!entry.isFile() || !/\.(html|css)$/.test(entry.name)) continue;
    const file = join(entry.parentPath, entry.name);
    for (const ref of findExternalRefs(readFileSync(file, "utf8"))) bad.push(`${file}: ${ref}`);
  }
  return bad;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const bad = scan(fileURLToPath(new URL("../dist", import.meta.url)));
  for (const line of bad) console.error(`external reference: ${line}`);
  process.exit(bad.length ? 1 : 0);
}
