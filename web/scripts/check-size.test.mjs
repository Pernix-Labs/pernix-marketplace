import { spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";
import { expect, test } from "vitest";
import { BUDGET, measure } from "./check-size.mjs";

const script = fileURLToPath(new URL("./check-size.mjs", import.meta.url));
const gz = (/** @type {string | Uint8Array} */ s) => gzipSync(s, { level: 9 }).length;

/** @param {Record<string, string | Uint8Array>} files */
function dist(files) {
  const dir = mkdtempSync(join(tmpdir(), "check-size-"));
  for (const [name, body] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, name)), { recursive: true });
    writeFileSync(join(dir, name), body);
  }
  return dir;
}

test("sums gzip level 9 of every js and css, skips other files", () => {
  const js = "console.log('a');".repeat(50);
  const css = "a{color:red}".repeat(50);
  const dir = dist({ "theme-boot.js": js, "assets/i.css": css, "index.html": "<p>x</p>" });
  const { files, total } = measure(dir);
  expect(files.map((f) => f.file)).toEqual([join("assets", "i.css"), "theme-boot.js"]);
  expect(total).toBe(gz(js) + gz(css));
});

test("exits 0 under budget, 1 over budget", () => {
  const under = spawnSync(process.execPath, [script, dist({ "a.js": "x" })], { encoding: "utf8" });
  expect(under.status).toBe(0);
  expect(under.stdout).toMatch(/total \(budget 40960\)/);
  const over = dist({ "a.js": randomBytes(BUDGET + 1024) });
  const res = spawnSync(process.execPath, [script, over], { encoding: "utf8" });
  expect(res.status).toBe(1);
  expect(res.stderr).toMatch(/over budget/);
});
