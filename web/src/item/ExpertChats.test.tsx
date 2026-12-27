import { renderToString } from "preact-render-to-string";
import { expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { ConsultSessionView, ConsultTurnView } from "../api";
import { ExpertChats } from "./ExpertChats";

const NOW = new Date(2026, 11, 25, 14, 10).getTime();
const at = (h: number, m: number) => new Date(2026, 11, 25, h, m).getTime();
// The component's useState calls in order: sessions, open session, the clock of useNow.
const H = vi.hoisted(() => ({ next: [] as unknown[] }));
vi.mock("preact/hooks", async (orig) => {
  const real = await orig<typeof import("preact/hooks")>();
  return {
    ...real,
    useState: (init: unknown) => [H.next.length ? H.next.shift() : init, () => {}],
  };
});

const ARCHITECT = { agent: { handle: "term_a", agent: "claude", model: "opus", foreman: false } };
const turn = (o: Partial<ConsultTurnView> = {}): ConsultTurnView => ({
  turn: 1,
  at: at(14, 2),
  asker: ARCHITECT,
  askerRole: "architect",
  q: "Which index\nmakes it fast?",
  endedAt: at(14, 5),
  answer: "A partial index.",
  cut: false,
  failed: null,
  ...o,
});
const session = (o: Partial<ConsultSessionView>): ConsultSessionView => ({
  id: "cs_3f9a12bc04",
  expertName: "PostgreSQL DBA",
  expertAgent: "claude",
  machine: "this-mac",
  turns: [turn()],
  live: null,
  ...o,
});
const open = turn({ turn: 2, endedAt: null, answer: null });

test("row lines of answered, failed, answering and waiting sessions", () => {
  H.next = [
    [
      session({ turns: [turn(), turn({ turn: 2 })] }),
      session({
        turns: [
          turn({
            at: at(13, 40),
            asker: "human",
            askerRole: undefined,
            answer: null,
            failed: "closed",
          }),
        ],
      }),
      // Review R2-8: another asker's follow-up drops the name.
      session({
        turns: [turn(), turn(), { ...open, asker: "human", askerRole: undefined }],
        live: "answering",
      }),
      session({ turns: [turn(), turn(), open], live: "waiting" }),
    ],
    null,
    NOW,
  ];
  const html = renderToString(
    <ExpertChats view={item("it_c4a7000001")} set={() => {}} fresh={async () => null} />,
  );
  // The open state sits in its own accent span inside the meta line.
  const lines = [
    ...html.matchAll(/class="px-xc__(?:meta|q)">((?:[^<]|<span[^>]*>[^<]*<\/span>)*)</g),
  ].map((m) => m[1].replace(/<[^>]+>/g, ""));
  expect(lines).toEqual([
    "Architect asked 2 questions · Today 14:02",
    "Which index makes it fast?",
    "You asked 1 question · Today 13:40 · No answer",
    "Which index makes it fast?",
    "3 questions · Today 14:02 · Answering…",
    "Which index makes it fast?",
    "Architect asked 3 questions · Today 14:02 · Waiting for you",
    "Which index makes it fast?",
  ]);
});

test("a read-only viewer sees the owner, not you", () => {
  H.next = [[session({ turns: [turn(), open], live: "waiting" })], null, NOW];
  const html = renderToString(
    <ExpertChats
      view={{ ...item("it_c4a7000001"), writable: false }}
      set={() => {}}
      fresh={async () => null}
    />,
  );
  expect(html).toContain("Waiting for the owner");
  expect(html).not.toContain("Waiting for you");
});

test("the chat says Expert from <computer> only when the expert lives elsewhere", () => {
  const dialog = (from?: string) => {
    H.next = [[session({ from })], "cs_3f9a12bc04", NOW, false, null];
    const html = renderToString(
      <ExpertChats view={item("it_c4a7000001")} set={() => {}} fresh={async () => null} />,
    );
    return [...html.matchAll(/<strong>PostgreSQL DBA<\/strong> <span>([^<]*)</g)].map((m) => m[1]);
  };
  expect(dialog("mac-7f3a")).toEqual(["Expert from mac-7f3a · 14:05"]);
  expect(dialog()).toEqual(["Expert · 14:05"]);
});

test("a turn without an answer names its agent", () => {
  const html = (expertAgent: string) => {
    H.next = [
      [
        session({
          expertAgent,
          expertModel: undefined,
          turns: [turn({ endedAt: at(14, 5), answer: null, failed: "no-answer" })],
        }),
      ],
      "cs_3f9a12bc04",
      NOW,
      false,
      null,
    ];
    return renderToString(
      <ExpertChats view={item("it_c4a7000001")} set={() => {}} fresh={async () => null} />,
    );
  };
  expect(html("opencode")).toContain("OpenCode ended without an answer. Look at its terminal.");
  expect(html("codex")).toContain("Codex ended without an answer. Look at its terminal.");
});
