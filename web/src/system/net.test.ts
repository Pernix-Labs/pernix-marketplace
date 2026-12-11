import { expect, test } from "vitest";
import { listenView } from "../../e2e/fake/fixtures";
import { tailscaleCandidate } from "./net";

// RL15: only an exact match of a daemon-marked Tailscale candidate skips the warning.
test("tailscaleCandidate is true only for a tailscale: true candidate", () => {
  const { candidates } = listenView();
  const rows: [string, boolean][] = [
    ["100.101.102.103", true],
    [" 100.101.102.103 ", true],
    ["100.100.1.2", false],
    ["100.101.102.104", false],
    ["192.168.1.20", false],
    ["fd7a:115c:a1e0::1", false],
    ["", false],
    ["my-laptop", false],
  ];
  for (const [s, want] of rows) expect(tailscaleCandidate(s, candidates), s).toBe(want);
});
