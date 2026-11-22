// Fails the build when gzip (level 9) of dist JS + CSS exceeds the bundle budget (R12.1).
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

export const BUDGET = 40960;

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

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { files, total } = measure(
    process.argv[2] ?? fileURLToPath(new URL("../dist", import.meta.url)),
  );
  for (const f of files) console.log(`${String(f.gzip).padStart(8)}  ${f.file}`);
  console.log(`${String(total).padStart(8)}  total (budget ${BUDGET})`);
  if (total > BUDGET) {
    console.error(`bundle over budget by ${total - BUDGET} B`);
    process.exit(1);
  }
}
