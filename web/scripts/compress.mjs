// Writes .br and .gz siblings next to dist files the daemon serves precompressed (embed-web C11, R4.1, R4.5).
import { existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliCompressSync, constants, gzipSync } from "node:zlib";

/** @param {string} dir */
function files(dir) {
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => join(e.parentPath, e.name))
    .filter((f) => !relative(dir, f).split(/[\\/]/).includes(".vite"));
}

/** @param {string} dir */
export function compress(dir) {
  for (const f of files(dir)) if (/\.(br|gz)$/.test(f) && existsSync(f.slice(0, -3))) rmSync(f);
  const rows = [];
  for (const f of files(dir)) {
    if (!/\.(js|css|html|svg|json)$/.test(f)) continue;
    const body = readFileSync(f);
    if (body.length <= 1024) continue;
    const br = brotliCompressSync(body, {
      params: {
        [constants.BROTLI_PARAM_QUALITY]: 11,
        [constants.BROTLI_PARAM_SIZE_HINT]: body.length,
      },
    });
    const gz = gzipSync(body, { level: 9 });
    const write = (/** @type {string} */ ext, /** @type {Buffer} */ out) => {
      if (out.length >= body.length) return null;
      writeFileSync(f + ext, out);
      return out.length;
    };
    rows.push({
      file: relative(dir, f),
      identity: body.length,
      br: write(".br", br),
      gz: write(".gz", gz),
    });
  }
  return rows.sort((a, b) => a.file.localeCompare(b.file));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  for (const r of compress(fileURLToPath(new URL("../dist", import.meta.url))))
    console.log(`${r.identity}\t${r.br ?? "-"}\t${r.gz ?? "-"}\t${r.file}`);
}
