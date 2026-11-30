import { defineConfig } from "@playwright/test";

const desktop = { viewport: { width: 1440, height: 900 } };
// Perf budgets flake under parallel load, so perf.spec runs alone after every other spec.
const perf = "perf.spec.ts";

export default defineConfig({
  testDir: "e2e",
  forbidOnly: !!process.env.CI,
  retries: 0,
  use: {
    headless: true,
    browserName: "chromium",
    permissions: ["clipboard-read", "clipboard-write"],
  },
  projects: [
    { name: "desktop", use: { ...desktop, trace: "retain-on-failure" }, testIgnore: perf },
    {
      name: "mobile",
      testIgnore: perf,
      use: {
        viewport: { width: 393, height: 852 },
        isMobile: true,
        hasTouch: true,
        deviceScaleFactor: 3,
        trace: "retain-on-failure",
      },
    },
    {
      name: "perf",
      use: { ...desktop, trace: "retain-on-failure" },
      testMatch: perf,
      dependencies: ["desktop", "mobile"],
      workers: 1,
    },
  ],
});
