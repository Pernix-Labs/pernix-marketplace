import { expect, test } from "vitest";
import { isTailscale } from "./net";

// Same rows as engine listen.rs `tailscale_edges`.
test("isTailscale matches the engine ranges", () => {
  const rows: [string, boolean][] = [
    ["100.63.255.255", false],
    ["100.64.0.0", true],
    ["100.101.102.103", true],
    ["100.127.255.255", true],
    ["100.128.0.0", false],
    ["fd7a:115c:a1e0::", true],
    ["fd7a:115c:a1e0:ffff:ffff:ffff:ffff:ffff", true],
    ["fd7a:115c:a1e1::", false],
    ["fd7a:115c:a1df:ffff::", false],
    ["fd7a:115c:a1e0:0:0:0:0:1", true],
    ["192.168.1.20", false],
    ["::1", false],
    ["::ffff:100.101.102.103", false],
  ];
  for (const [s, want] of rows) expect(isTailscale(s), s).toBe(want);
});

test("isTailscale is null for text that is not an IP literal", () => {
  for (const s of [
    "",
    "localhost",
    "100.64.0",
    "100.64.0.256",
    "[fd7a:115c:a1e0::1]",
    "fe80::1%en0",
    "100.64.0.1:4417",
    "fd7a::115c::1",
  ])
    expect(isTailscale(s), s).toBeNull();
});
