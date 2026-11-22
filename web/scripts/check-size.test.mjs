import { spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";
import { afterEach, expect, test } from "vitest";
import { ENTRY_BUDGET, entryFiles, measure, TOTAL_BUDGET } from "./check-size.mjs";

const script = fileURLToPath(new URL("./check-size.mjs", import.meta.url));
const gz = (/** @type {string | Uint8Array} */ s) => gzipSync(s, { level: 9 }).length;
const html =
  '<script src="/theme-boot.js"></script>' +
  '<script type="module" crossorigin src="/assets/index-a.js"></script>' +
  '<link rel="modulepreload" crossorigin href="/assets/shared-b.js">' +
  '<link rel="stylesheet" crossorigin href="/assets/index-c.css">';

/** @type {string[]} */
const dirs = [];
afterEach(() => {
  for (const d of dirs.splice(0)) rmSync(d, { recursive: true, force: true });
});

/** @param {Record<string, string | Uint8Array>} files */
function dist(files) {
  const dir = mkdtempSync(join(tmpdir(), "check-size-"));
  dirs.push(dir);
  for (const [name, body] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, name)), { recursive: true });
    writeFileSync(join(dir, name), body);
  }
  return dir;
}

/** @param {string} dir */
const run = (dir) => spawnSync(process.execPath, [script, dir], { encoding: "utf8" });

test("sums gzip level 9 of every js and css, skips other files", () => {
  const js = "console.log('a');".repeat(50);
  const css = "a{color:red}".repeat(50);
  const dir = dist({ "theme-boot.js": js, "assets/i.css": css, "index.html": "<p>x</p>" });
  const { files, total } = measure(dir);
  expect(files.map((f) => f.file)).toEqual([join("assets", "i.css"), "theme-boot.js"]);
  expect(total).toBe(gz(js) + gz(css));
});

test("entry set is script, stylesheet and modulepreload refs from index.html", () => {
  expect([...entryFiles(dist({ "index.html": html }))].sort()).toEqual(
    [
      join("assets", "index-a.js"),
      join("assets", "index-c.css"),
      join("assets", "shared-b.js"),
      "theme-boot.js",
    ].sort(),
  );
});

test("lazy chunk counts in total only, stdout has both budgets", () => {
  const lazy = "export const x = 1;".repeat(20);
  const dir = dist({ "index.html": html, "assets/index-a.js": "x", "assets/item-d.js": lazy });
  const res = run(dir);
  expect(res.status).toBe(0);
  expect(res.stdout).toMatch(/lazy\s+assets[/\\]item-d\.js/);
  expect(res.stdout).toMatch(new RegExp(`\\s${gz("x")}  entry \\(budget ${ENTRY_BUDGET}\\)`));
  expect(res.stdout).toMatch(
    new RegExp(`\\s${gz("x") + gz(lazy)}  total \\(budget ${TOTAL_BUDGET}\\)`),
  );
});

test("exits 1 naming entry when only entry is over budget", () => {
  const res = run(
    dist({ "index.html": html, "assets/index-a.js": randomBytes(ENTRY_BUDGET + 1024) }),
  );
  expect(res.status).toBe(1);
  expect(res.stderr).toMatch(/entry over budget by \d+ B/);
  expect(res.stderr).not.toMatch(/total over budget/);
});

test("exits 1 naming total when only total is over budget", () => {
  const res = run(
    dist({
      "index.html": html,
      "assets/index-a.js": "x",
      "assets/item-d.js": randomBytes(TOTAL_BUDGET + 1024),
    }),
  );
  expect(res.status).toBe(1);
  expect(res.stderr).toMatch(/total over budget by \d+ B/);
  expect(res.stderr).not.toMatch(/entry over budget/);
});

test("exits 1 naming both when both are over budget", () => {
  const res = run(
    dist({ "index.html": html, "assets/index-a.js": randomBytes(TOTAL_BUDGET + 1024) }),
  );
  expect(res.status).toBe(1);
  expect(res.stderr).toMatch(/entry over budget[\s\S]*total over budget/);
});

test("exits 1 when index.html has no module script", () => {
  const res = run(
    dist({ "index.html": '<script src="/theme-boot.js"></script>', "theme-boot.js": "x" }),
  );
  expect(res.status).toBe(1);
  expect(res.stderr).toMatch(/no <script type="module" src>/);
});
