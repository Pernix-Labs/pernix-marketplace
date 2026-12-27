import { renderToString } from "preact-render-to-string";
import { expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { ItemExperts } from "../api";
import { Experts } from "./Experts";

const H = vi.hoisted(() => ({ list: null as ItemExperts | null }));
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useItemExperts: () => ({ v: H.list, failed: false, reload: () => {} }),
  useLive: () => ({ writable: true, system: null }),
}));

const list = (o: Partial<ItemExperts> = {}): ItemExperts => ({
  assigned: [],
  suggested: [],
  choices: [],
  parts: ["whole", "design"],
  ...o,
});
const dba = {
  expert: "pe_x000000001",
  name: "PostgreSQL DBA",
  description: "Ask it about indexes and query plans",
  agent: "claude",
  model: "opus",
  part: "design" as const,
  by: "human" as const,
  at: 0,
  state: "here" as const,
  asked: {
    count: 2,
    lastBy: { agent: { handle: "w-1", agent: "claude", model: null, foreman: false } },
    lastRole: "coordinator" as const,
    lastAt: 0,
  },
  required: false,
  answered: false,
};
const render = () =>
  renderToString(<Experts view={item("it_e7e0000001")} set={() => {}} fresh={async () => null} />);

test("assigned row shows name, agent, part, asked text, Change and Unassign", () => {
  H.list = list({ assigned: [dba] });
  const html = render();
  expect(html).toContain("PostgreSQL DBA");
  expect(html).toContain(">Opus</span>");
  expect(html).toContain(">Design · Architect</span>");
  expect(html).toContain("Asked 2 times · last by Coordinator at ");
  expect(html).toContain(">Change</button>");
  expect(html).toContain(">Unassign</button>");
});

test("an asker with no role is named, with the time (F1)", () => {
  const foreman = { agent: { handle: "fm-1", agent: "claude", model: null, foreman: true } };
  H.list = list({
    assigned: [{ ...dba, asked: { count: 1, lastBy: foreman, lastRole: null, lastAt: 0 } }],
  });
  expect(render()).toContain("Asked 1 time · last by the foreman at ");
});

test("nothing assigned: the empty text, no count beside Assigned", () => {
  H.list = list({
    choices: [{ expert: "pe_x000000002", name: "Mongo DBA", agent: "claude", model: null }],
  });
  const html = render();
  expect(html).toContain("No experts assigned.");
  expect(html).not.toContain(">0<");
  expect(html).not.toContain("Suggested");
});

test("removed row: state text and Unassign only", () => {
  H.list = list({
    assigned: [{ ...dba, state: "removed-project", asked: { ...dba.asked, count: 0 } }],
    choices: [{ expert: "pe_x000000002", name: "Mongo DBA", agent: "claude", model: null }],
  });
  const html = render();
  expect(html).toContain("Removed from the project");
  expect(html).toContain(">Unassign</button>");
  expect(html).not.toContain(">Change</button>");
});
