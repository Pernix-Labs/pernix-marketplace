// Design-only renderer for design/screens/pause (see ../ux-notes.md). Plain object: @playwright/test resolves from web/.
export default {
  testDir: ".",
  testMatch: process.env.PAUSE_SPEC ?? "pause.spec.ts",
  workers: 1,
  retries: 0,
  use: { headless: true, browserName: "chromium" },
  projects: [
    { name: "desktop", use: { viewport: { width: 1440, height: 900 } } },
    { name: "mobile", use: { viewport: { width: 393, height: 852 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 } },
  ],
};
