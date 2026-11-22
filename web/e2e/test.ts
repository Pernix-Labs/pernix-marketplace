import { fileURLToPath } from "node:url";
import { test as base, expect } from "@playwright/test";
import { type Fake, startFake } from "./fake/server";

const dist = fileURLToPath(new URL("../dist", import.meta.url));

export const test = base.extend<{ fake: Fake }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  fake: async ({}, use) => {
    const fake = await startFake({ dist });
    await use(fake);
    await fake.close();
  },
  baseURL: async ({ fake }, use) => use(fake.url),
  page: async ({ page }, use) => {
    const errors: string[] = [];
    page.on("console", (m) => {
      // Failed loads (401, refused while `down`) are expected outcomes, not app errors.
      if (m.type() === "error" && !m.text().startsWith("Failed to load resource")) {
        errors.push(m.text());
      }
    });
    page.on("pageerror", (e) => errors.push(`pageerror: ${e.message}`));
    await page.addInitScript(() => {
      document.addEventListener("securitypolicyviolation", (e) =>
        console.error(`CSP violation: ${e.violatedDirective} ${e.blockedURI}`),
      );
    });
    await use(page);
    expect(errors, "console errors, page errors or CSP violations").toEqual([]);
  },
});

export { expect };
