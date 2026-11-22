import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { beforeEach, expect, test, vi } from "vitest";

const boot = readFileSync(new URL("../public/theme-boot.js", import.meta.url), "utf8");
let dataset: Record<string, string>;

const memory = (init: Record<string, string> = {}) => ({
  getItem: (k: string) => init[k] ?? null,
  setItem: (k: string, v: string) => {
    init[k] = v;
  },
});
const throwing = {
  getItem: () => {
    throw new Error("denied");
  },
  setItem: () => {
    throw new Error("denied");
  },
};

async function load(storage: object) {
  dataset = {};
  vi.stubGlobal("localStorage", storage);
  vi.stubGlobal("document", { documentElement: { dataset } });
  vi.resetModules();
  return import("./theme");
}

beforeEach(() => vi.unstubAllGlobals());

test("getTheme reads pernix.theme, default system", async () => {
  expect((await load(memory({ "pernix.theme": "dark" }))).getTheme()).toBe("dark");
  expect((await load(memory({ "pernix.theme": "light" }))).getTheme()).toBe("light");
  expect((await load(memory({ "pernix.theme": "bogus" }))).getTheme()).toBe("system");
  expect((await load(memory())).getTheme()).toBe("system");
});

test("setTheme persists and sets dataset.theme, removed for system", async () => {
  const t = await load(memory());
  t.setTheme("dark");
  expect([t.getTheme(), dataset.theme]).toEqual(["dark", "dark"]);
  t.setTheme("light");
  expect(dataset.theme).toBe("light");
  t.setTheme("system");
  expect(t.getTheme()).toBe("system");
  expect("theme" in dataset).toBe(false);
});

test("storage that throws falls back to system and setTheme still applies", async () => {
  const t = await load(throwing);
  expect(t.getTheme()).toBe("system");
  t.setTheme("dark");
  expect(dataset.theme).toBe("dark");
});

test("theme-boot.js: same read path, under 300 B", () => {
  expect(Buffer.byteLength(boot)).toBeLessThan(300);
  const run = (localStorage: object) => {
    const ds: Record<string, string> = {};
    runInNewContext(boot, { localStorage, document: { documentElement: { dataset: ds } } });
    return ds.theme;
  };
  expect(run(memory({ "pernix.theme": "dark" }))).toBe("dark");
  expect(run(memory({ "pernix.theme": "light" }))).toBe("light");
  expect(run(memory({ "pernix.theme": "system" }))).toBeUndefined();
  expect(run(memory({ "pernix.theme": "x" }))).toBeUndefined();
  expect(run(throwing)).toBeUndefined();
});
