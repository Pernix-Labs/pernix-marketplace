import { afterEach, expect, test, vi } from "vitest";
import { newKey } from "./key";

afterEach(() => vi.unstubAllGlobals());

test("newKey is a v4 UUID without crypto.randomUUID (insecure context)", () => {
  vi.stubGlobal("crypto", { getRandomValues: crypto.getRandomValues.bind(crypto) });
  const keys = Array.from({ length: 50 }, newKey);
  for (const k of keys)
    expect(k).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  expect(new Set(keys).size).toBe(keys.length);
});
