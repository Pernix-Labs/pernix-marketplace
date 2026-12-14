import { spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliDecompressSync, gunzipSync, gzipSync } from "node:zlib";
import { afterEach, beforeEach, expect, test } from "vitest";
import { check, measure } from "./check-size.mjs";
import { compress } from "./compress.mjs";

const pad = (/** @type {string} */ s) => s.repeat(Math.ceil(2048 / s.length));
const MANIFEST = JSON.stringify({
  "index.html": {
    file: "assets/index-a.js",
    src: "index.html",
    isEntry: true,
    css: ["assets/index-c.css"],
    pad: pad("x"),
  },
});
/** @type {Record<string, string | Uint8Array>} */
const FILES = {
  "index.html": `<script type="module" src="/assets/index-a.js"></script><script src="/assets/small.js"></script><script src="/assets/noise.js"></script><link rel="stylesheet" href="/assets/index-c.css"><img src="https://example.invalid/a.png"><!--${pad("h")}-->`,
  "assets/index-a.js": pad("export const a = 1;\n"),
  "assets/index-c.css": pad("body { color: red }\n"),
  "assets/small.js": "export const s = 1;\n",
  "assets/noise.js": randomBytes(4096),
  ".vite/manifest.json": MANIFEST,
  ".vite/entry-modules.json": "[]",
  ".vite/lazy-imports.json": "[]",
};

/** @type {string} */
let root;
/** @type {string} */
let dist;
beforeEach(() => {
  // realpath: check-dist runs only as main, which compares argv[1] with its resolved URL (macOS /var -> /private/var).
  root = realpathSync(mkdtempSync(join(tmpdir(), "compress-")));
  dist = join(root, "dist");
  for (const [name, body] of Object.entries(FILES)) {
    mkdirSync(dirname(join(dist, name)), { recursive: true });
    writeFileSync(join(dist, name), body);
  }
});
afterEach(() => rmSync(root, { recursive: true, force: true }));

const listing = () =>
  readdirSync(dist, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => join(e.parentPath, e.name).slice(dist.length + 1))
    .sort();

test("br and gz siblings decode to the identity bytes", () => {
  compress(dist);
  for (const f of ["index.html", "assets/index-a.js", "assets/index-c.css"]) {
    const body = readFileSync(join(dist, f));
    expect(brotliDecompressSync(readFileSync(join(dist, `${f}.br`)))).toEqual(body);
    expect(gunzipSync(readFileSync(join(dist, `${f}.gz`)))).toEqual(body);
  }
});

test("every .gz equals gzip level 9 of the identity bytes (R4.5)", () => {
  compress(dist);
  const gz = listing().filter((f) => f.endsWith(".gz"));
  expect(gz.length).toBeGreaterThan(0);
  for (const f of gz)
    expect(readFileSync(join(dist, f))).toEqual(
      gzipSync(readFileSync(join(dist, f.slice(0, -3))), { level: 9 }),
    );
});

test("skips files of 1 KiB or less, files that do not shrink, and .vite", () => {
  const rows = compress(dist);
  expect(existsSync(join(dist, "assets/small.js.br"))).toBe(false);
  expect(existsSync(join(dist, "assets/small.js.gz"))).toBe(false);
  expect(existsSync(join(dist, "assets/noise.js.br"))).toBe(false);
  expect(existsSync(join(dist, "assets/noise.js.gz"))).toBe(false);
  expect(rows.find((r) => r.file === join("assets", "noise.js"))).toMatchObject({
    br: null,
    gz: null,
  });
  expect(readdirSync(join(dist, ".vite")).sort()).toEqual([
    "entry-modules.json",
    "lazy-imports.json",
    "manifest.json",
  ]);
  expect(readFileSync(join(dist, ".vite/manifest.json"), "utf8")).toBe(MANIFEST);
});

test("re-running gives the same files and bytes, and drops stale siblings", () => {
  compress(dist);
  const first = listing().map((f) => [f, readFileSync(join(dist, f))]);
  writeFileSync(join(dist, "assets/small.js.gz"), "stale");
  const mtime = statSync(join(dist, "assets/index-a.js")).mtimeMs;
  compress(dist);
  expect(listing().map((f) => [f, readFileSync(join(dist, f))])).toEqual(first);
  expect(statSync(join(dist, "assets/index-a.js")).mtimeMs).toBe(mtime);
});

test("check-size and check-dist see the same results before and after (R4.7)", () => {
  const script = fileURLToPath(new URL("./check-dist.mjs", import.meta.url));
  mkdirSync(join(root, "scripts"));
  copyFileSync(script, join(root, "scripts/check-dist.mjs"));
  const dist_ = () => {
    const r = spawnSync(process.execPath, [join(root, "scripts/check-dist.mjs")], {
      encoding: "utf8",
      timeout: 30_000,
    });
    return { status: r.status, stderr: r.stderr };
  };
  const before = { check: check(dist), measure: measure(dist), dist: dist_() };
  // An error here means check() returned early and compared nothing.
  expect(before.check.errors).toEqual([]);
  expect(before.dist.status).toBe(1);
  compress(dist);
  mkdirSync(join(dist, ".vite"));
  // check() deletes .vite, as in the build; put its files back for the second run.
  writeFileSync(join(dist, ".vite/manifest.json"), MANIFEST);
  writeFileSync(join(dist, ".vite/entry-modules.json"), "[]");
  writeFileSync(join(dist, ".vite/lazy-imports.json"), "[]");
  expect(existsSync(join(dist, "index.html.gz"))).toBe(true);
  expect({ check: check(dist), measure: measure(dist), dist: dist_() }).toEqual(before);
});
