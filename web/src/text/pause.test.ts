import { expect, test } from "vitest";
import type { AgentSeen, PauseView } from "../api";
import { type Banner, boardPauseBanner, itemPauseBanner, restartSentence } from "./pause";

const NOW = 1_000_000_000_000;
const MIN = 60_000;

const pause = (over: Partial<PauseView>): PauseView => ({
  project: "p1",
  name: "Orca",
  reason: "Orca Restart",
  by: "human",
  at: NOW - 5 * MIN,
  ...over,
});

test.each<[string, () => Banner, Banner]>([
  [
    "board, reason and human (R6.2)",
    () => boardPauseBanner([pause({})], NOW),
    { title: "Agents paused in Orca", lines: ["Reason: Orca Restart · paused by you 5m ago"] },
  ],
  [
    "board, no reason and foreman (R6.7)",
    () => boardPauseBanner([pause({ reason: undefined, by: "foreman", at: NOW - 120 * MIN })], NOW),
    { title: "Agents paused in Orca", lines: ["Paused by the foreman 2h ago"] },
  ],
  [
    "board, age under a minute",
    () => boardPauseBanner([pause({ at: NOW })], NOW),
    { title: "Agents paused in Orca", lines: ["Reason: Orca Restart · paused by you just now"] },
  ],
  [
    "board, several projects, same reason and actor: one line with the oldest age (R6.8)",
    () =>
      boardPauseBanner(
        [
          pause({ reason: "Machine Restart" }),
          pause({ project: "p2", name: "Web", reason: "Machine Restart", at: NOW - MIN }),
        ],
        NOW,
      ),
    {
      title: "Agents paused in Orca and Web",
      lines: ["Reason: Machine Restart · paused by you 5m ago"],
    },
  ],
  [
    "board, several projects, reasons differ: one line per project (R6.8)",
    () =>
      boardPauseBanner(
        [
          pause({}),
          pause({ project: "p2", name: "Web", reason: undefined, by: "foreman", at: NOW - MIN }),
          pause({ project: "p3", name: "Docs", reason: "Machine Restart" }),
        ],
        NOW,
      ),
    {
      title: "Agents paused in Orca, Web and Docs",
      lines: [
        "Orca: Reason: Orca Restart · paused by you 5m ago",
        "Web: Paused by the foreman 1m ago",
        "Docs: Reason: Machine Restart · paused by you 5m ago",
      ],
    },
  ],
  [
    "item page, with reason (R6.4)",
    () => itemPauseBanner(pause({}), NOW),
    {
      title: "Agents paused in Orca",
      lines: [
        "Reason: Orca Restart · paused by you 5m ago. The agent on this item waits until you resume.",
      ],
    },
  ],
  [
    "item page, no reason (R6.7)",
    () => itemPauseBanner(pause({ reason: undefined, by: "foreman", at: NOW - 2 * MIN }), NOW),
    {
      title: "Agents paused in Orca",
      lines: ["Paused by the foreman 2m ago. The agent on this item waits until you resume."],
    },
  ],
])("banner texts: %s", (_, got, want) => {
  expect(got()).toEqual(want);
});

const seen = (over: Partial<AgentSeen>): AgentSeen => ({ who: "agent", state: "working", ...over });
const scope = [pause({})];

test.each<[string, AgentSeen[], string]>([
  [
    "one agent stopping (R9.6, n = 1)",
    [seen({ project: "p1", title: "Fix login" })],
    "1 agent is still finishing its step.",
  ],
  [
    "stopping counts before a waiting agent (R9.6 order)",
    [seen({ project: "p1", title: "Fix login" }), seen({ who: "foreman", state: "waiting" })],
    "1 agent is still finishing its step.",
  ],
  [
    "foreman waits for an answer (R9.4)",
    [seen({ who: "foreman", state: "waiting" })],
    "The foreman waits for an answer. A restart loses it.",
  ],
  [
    "worker waits for an answer, before a not visible agent (R9.4)",
    [
      seen({ who: "other", state: "unseen" }),
      seen({ who: "worker", state: "waiting", title: "Fix login" }),
    ],
    "A worker on Fix login waits for an answer. A restart loses it.",
  ],
  [
    "not visible (R9.3)",
    [seen({ who: "other", state: "unseen" })],
    "Pernix can't see what an agent in Orca is doing.",
  ],
  [
    "agent of another project still works (R9.5, n = 1)",
    [seen({ title: "Ship docs" })],
    "All agents in Orca are waiting. 1 agent still works in other projects.",
  ],
  [
    "agents of other projects still work (R9.5)",
    [seen({ title: "Ship docs" }), seen({ who: "worker", title: "Ship docs" })],
    "All agents in Orca are waiting. 2 agents still work in other projects.",
  ],
  ["safe (R9.6)", [], "All agents are waiting. You can restart now."],
])("restart sentence: %s", (_, restart, want) => {
  expect(restartSentence(restart, scope)).toBe(want);
});
