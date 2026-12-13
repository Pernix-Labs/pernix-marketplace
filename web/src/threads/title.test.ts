import { describe, expect, test } from "vitest";
import type { SystemStatus } from "../api";
import { READ_ONLY, readOnlyText } from "./title";

const system = (ownLogins: string[]) => ({ sync: { ownLogins } }) as unknown as SystemStatus;
const item = (status: "planned" | "done" | "abandoned", login: string, writable: boolean) => ({
  status,
  login,
  writable,
});

describe("readOnlyText", () => {
  test("writable item: no text", () => {
    expect(readOnlyText(item("planned", "octo", true), system(["octo"]))).toBeNull();
  });
  test("open item this login cannot change, or another login's item: the present text", () => {
    expect(readOnlyText(item("planned", "octo", false), system(["octo"]))).toBe(READ_ONLY);
    expect(readOnlyText(item("planned", "other", false), system(["octo"]))).toBe(READ_ONLY);
  });
  test("closed item of this login: no text, Done and Abandoned", () => {
    for (const status of ["done", "abandoned"] as const)
      expect(readOnlyText(item(status, "octo", false), system(["octo"]))).toBeNull();
  });
  test("closed item of another login: the present text", () => {
    expect(readOnlyText(item("done", "other", false), system(["octo"]))).toBe(READ_ONLY);
  });
  test("closed item before the system status is read: no text", () => {
    expect(readOnlyText(item("done", "octo", false), null)).toBeNull();
  });
});
