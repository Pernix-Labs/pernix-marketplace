import { defineConfig } from "@playwright/test";

// Smoke against the real daemon (embed-web R8): `web_host` example, headless Chromium only.
export default defineConfig({
  testDir: "e2e-daemon",
  globalSetup: "./e2e-daemon/setup.ts",
  globalTimeout: 600_000,
  timeout: 60_000,
  forbidOnly: !!process.env.CI,
  retries: 0,
  use: { headless: true, browserName: "chromium" },
  projects: [
    {
      name: "desktop",
      use: { viewport: { width: 1440, height: 900 }, trace: "retain-on-failure" },
    },
    {
      name: "mobile",
      testIgnore: "bytes.spec.ts",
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
