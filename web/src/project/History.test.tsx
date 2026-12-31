import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import type { ExpertView, ProjectEventView } from "../api";
import { Row } from "./History";
import { dayTime, eventText } from "./text";

const FOREMAN = {
  agent: { handle: "fm-1", agent: "claude", model: "opus", foreman: true },
} as const;
const PERSONA = "You are a PostgreSQL DBA.\nAnswer with the query plan.";
const expert = (o: Partial<ExpertView> = {}): ExpertView => ({
  id: "pe_e000000001",
  rev: "pe_e000000001",
  name: "PostgreSQL DBA",
  description: "Ask it about indexes",
  instructions: PERSONA,
  instructionsHidden: false,
  agent: "claude",
  model: "opus",
  effort: null,
  by: FOREMAN,
  at: 1_795_000_000_000,
  reason: "design needs a DBA",
  added: { by: FOREMAN, at: 1_795_000_000_000, reason: "design needs a DBA" },
  ...o,
});
const text = {
  event: eventText,
  Who: () => <span>who</span>,
  when: dayTime,
  Html: ({ html }: { html: string }) => <div>{html}</div>,
};
const line = (e: ProjectEventView) => renderToString(<Row e={e} text={text} />);

test("expert lines show the name, the reason and the instructions to the human only", () => {
  const added = line({
    id: "pe_e1",
    kind: "expert-added",
    by: FOREMAN,
    at: 1,
    expert: expert(),
  });
  expect(added).toContain("Added expert PostgreSQL DBA");
  expect(added).toContain('<p class="px-proj__why">design needs a DBA</p>');
  expect(added).toContain("<summary>Instructions</summary>");
  expect(added).toContain(PERSONA);

  const edited = line({
    id: "pe_e2",
    kind: "expert-edited",
    by: "human",
    at: 2,
    expert: expert({ by: "human", reason: undefined }),
  });
  expect(edited).toContain("Changed expert PostgreSQL DBA");
  expect(edited).toContain("<summary>Instructions</summary>");
  expect(edited).not.toContain("px-proj__why");

  const removed = line({
    id: "pe_e3",
    kind: "expert-removed",
    by: "human",
    at: 3,
    expert: expert({ reason: undefined }),
  });
  expect(removed).toContain("Removed expert PostgreSQL DBA");
  expect(removed).not.toContain("<details");

  const on = line({
    id: "pe_e4",
    kind: "expert-git-on",
    by: "human",
    at: 4,
    expert: expert({ by: "human", reason: undefined }),
  });
  expect(on).toContain("Added expert PostgreSQL DBA to git");

  const off = line({
    id: "pe_e5",
    kind: "expert-git-off",
    by: "human",
    at: 5,
    expert: expert({ by: "human", reason: undefined }),
  });
  expect(off).toContain("Stopped saving expert PostgreSQL DBA in git");
});
