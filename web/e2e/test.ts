import { fileURLToPath } from "node:url";
import {
  test as base,
  type ConsoleMessage,
  expect,
  type Locator,
  type Page,
} from "@playwright/test";
import { type Fake, startFake } from "./fake/server";
import { nestedControls, watchNested } from "./nested";

const dist = fileURLToPath(new URL("../dist", import.meta.url));

// Only API 401 (session-ended) and net::ERR_* (down mode) are expected; static failures always count.
function expectedApiFailure(m: ConsoleMessage): boolean {
  if (!m.text().startsWith("Failed to load resource")) return false;
  const path = new URL(m.location().url || "/", "http://x").pathname;
  const api = path === "/healthz" || path.startsWith("/api/");
  return api && (/\b401\b/.test(m.text()) || m.text().includes("net::ERR_"));
}

/** Console errors, page errors, CSP violations and nested controls seen on `page`. */
export async function collectErrors(page: Page): Promise<string[]> {
  const errors: string[] = [];
  page.on("console", (m) => {
    if (m.type() !== "error" || expectedApiFailure(m)) return;
    errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(`pageerror: ${e.message}`));
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (e) =>
      console.error(`CSP violation: ${e.violatedDirective} ${e.blockedURI}`),
    );
  });
  // Every spec's page is watched, so each page, tab and dialog the suite opens is checked. Not while measuring.
  if (process.env.PERNIX_PERF !== "1")
    await page.addInitScript(`(${watchNested})(${nestedControls})`);
  // Counts stream chunks the page has read, so advance() never moves the clock past an unread keepalive.
  await page.addInitScript(() => {
    const w = window as unknown as { pxReads: number };
    const read = ReadableStreamDefaultReader.prototype.read;
    w.pxReads = 0;
    ReadableStreamDefaultReader.prototype.read = function (this: ReadableStreamDefaultReader) {
      const p = read.call(this);
      p.then(
        (r) => {
          if (!r.done) w.pxReads++;
        },
        () => {},
      );
      return p;
    } as typeof read;
  });
  // Counts the page's unanswered /api/system reads, so land() never steps the clock during one.
  await page.addInitScript(() => {
    const w = window as unknown as { pxSystemOpen: number };
    const fetch = window.fetch;
    w.pxSystemOpen = 0;
    window.fetch = (input, init) => {
      const p = fetch(input, init);
      if (input === "/api/system") {
        w.pxSystemOpen++;
        const end = () => {
          w.pxSystemOpen--;
        };
        p.then(end, end);
      }
      return p;
    };
  });
  return errors;
}

export const test = base.extend<{ fake: Fake; noise: RegExp | null }>({
  noise: [null, { option: true }],
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  fake: async ({}, use) => {
    const fake = await startFake({ dist });
    await use(fake);
    await fake.close();
  },
  baseURL: async ({ fake }, use) => use(fake.url),
  page: async ({ page, noise }, use) => {
    const errors = await collectErrors(page);
    await use(page);
    const left = errors.filter((e) => !noise?.test(e));
    expect(left, "console errors, page errors or CSP violations").toEqual([]);
  },
});

/** The boxes of `ls` read in one step, so nothing can move between two reads. */
export async function boxes(...ls: Locator[]) {
  const els = await Promise.all(ls.map((l) => l.elementHandle()));
  try {
    return await ls[0].page().evaluate(
      (es) =>
        es.map((e) => {
          const r = e.getBoundingClientRect();
          return { x: r.x, y: r.y, width: r.width, height: r.height };
        }),
      els,
    );
  } finally {
    await Promise.all(els.map((e) => e.dispose()));
  }
}

export { expect };
