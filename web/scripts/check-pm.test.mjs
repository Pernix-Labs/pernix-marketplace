// web/ uses pnpm only: no npm lockfile and no npm/npx invocation in web/ or the workflows.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";

const root = fileURLToPath(new URL("../..", import.meta.url));
const self = "web/scripts/check-pm.test.mjs";
// Tracked plus untracked, minus gitignored (node_modules, dist, .cache).
const files = execFileSync(
  "git",
  ["ls-files", "-co", "--exclude-standard", "--", "web", ".github/workflows"],
  { cwd: root, encoding: "utf8" },
)
  .split("\n")
  .filter((f) => f !== "" && f !== self);
const invocation = /(^|[\s`'"(;&|])np[mx]\s/;

test("no package-lock.json in web/ or the workflows", () => {
  expect(files.filter((f) => f.endsWith("package-lock.json"))).toEqual([]);
});

test("no npm or npx invocation in web/ or the workflows", () => {
  /** @type {string[]} */
  const hits = [];
  for (const f of files) {
    if (f.endsWith("pnpm-lock.yaml")) continue;
    let text;
    try {
      text = readFileSync(join(root, f), "utf8");
    } catch {
      continue; // listed but deleted in the working tree
    }
    text.split("\n").forEach((line, i) => {
      if (invocation.test(line)) hits.push(`${f}:${i + 1}`);
    });
  }
  expect(hits).toEqual([]);
});

test("packageManager pins an exact pnpm release and pnpm-lock.yaml is present", () => {
  const pkg = JSON.parse(readFileSync(join(root, "web/package.json"), "utf8"));
  expect(pkg.packageManager).toMatch(/^pnpm@\d+\.\d+\.\d+$/);
  expect(files).toContain("web/pnpm-lock.yaml");
});
