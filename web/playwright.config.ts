import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "@playwright/test";

const desktop = { viewport: { width: 1440, height: 900 } };
// Perf budgets (B2-B16) are measurements: they run only with PERNIX_PERF=1 (perf workflow, cargo xtask perf),
// alone and on one worker. `PERNIX_PERF=1 pnpm run e2e` runs them locally.
const perf = "perf.spec.ts";
const perfOnly = process.env.PERNIX_PERF === "1";
// A1: phone runs specs that branch on the phone, plus smoke set and layout set (project-history, foreman).
const e2e = fileURLToPath(new URL("e2e", import.meta.url));
const named = ["board", "item", "nav", "form-create", "project-history", "foreman"].map(
  (s) => `${s}.spec.ts`,
);
const mobileSpecs = readdirSync(e2e).filter(
  (f) =>
    f.endsWith(".spec.ts") &&
    f !== perf &&
    (named.includes(f) ||
      /\bisMobile\b|viewportSize\(\)|\bproject\.name\b/.test(readFileSync(join(e2e, f), "utf8"))),
);

export default defineConfig({
  testDir: "e2e",
  forbidOnly: !!process.env.CI,
  retries: 0,
  use: {
    headless: true,
    browserName: "chromium",
    permissions: ["clipboard-read", "clipboard-write"],
  },
  projects: perfOnly
    ? [
        {
          name: "perf",
          use: { ...desktop, trace: "retain-on-failure" },
          testMatch: perf,
          workers: 1,
        },
      ]
    : [
        { name: "desktop", use: { ...desktop, trace: "retain-on-failure" }, testIgnore: perf },
        {
          name: "mobile",
          testMatch: mobileSpecs,
          use: {
            viewport: { width: 393, height: 852 },
            isMobile: true,
            hasTouch: true,
            deviceScaleFactor: 3,
            trace: "retain-on-failure",
          },
        },
      ],
});
