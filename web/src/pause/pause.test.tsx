import { renderToString } from "preact-render-to-string";
import { expect, test, vi } from "vitest";
import type { Board } from "../api";
import { type LiveState, live } from "../live";
import { restartSentence } from "../text/pause";
import type { SelectProps } from "../ui/Select";
import { resumeState } from "./lazy";
import { ResumeDialog } from "./ResumeDialog";

const S = vi.hoisted(() => ({ props: null as SelectProps | null }));
vi.mock("../ui/Select", () => ({
  Select: (p: SelectProps) => {
    S.props = p;
    return null;
  },
}));

test("Resume dialog: a stopping project is disabled and not chosen (R9.8)", () => {
  const board = {
    entries: [],
    pauses: [
      { project: "alpha", name: "alpha", reason: "Orca Restart", by: "human", at: 1 },
      { project: "beta", name: "beta", by: "foreman", at: 2 },
    ],
    restart: [
      { project: "alpha", who: "agent", title: "A1", state: "working" },
      { project: "alpha", who: "worker", title: "A1", state: "working" },
    ],
  } as unknown as Board;
  live.state.set({ ...live.state.get(), conn: "ready", writable: true, board } as LiveState);
  const html = renderToString(<ResumeDialog onClose={() => {}} />);
  expect(S.props?.value).toEqual(["beta"]);
  expect(S.props?.options).toEqual([
    {
      value: "alpha",
      label: "alpha",
      disabled: true,
      helper: "Paused · Orca Restart · 2 agents are still stopping",
    },
    { value: "beta", label: "beta", disabled: false, helper: "Paused" },
  ]);
  expect(html).toContain("Resume 1 project<");
});

test("two paused projects, one foreman and one coordinator working: 2 agents (R9.6, R9.7)", () => {
  const pauses = [
    { project: "alpha", name: "alpha", by: "human", at: 1 },
    { project: "beta", name: "beta", by: "human", at: 1 },
  ];
  const board = {
    entries: [],
    pauses,
    restart: [
      { project: "alpha", who: "agent", title: "A1", state: "working" },
      { project: "alpha", who: "foreman", state: "working" },
      { project: "beta", who: "foreman", state: "working" },
    ],
  } as unknown as Board;
  expect(restartSentence(board.restart ?? [], board.pauses ?? [])).toBe(
    "2 agents are still finishing their step.",
  );
  expect(resumeState(board)).toEqual({
    busy: true,
    label: "Resume agents, 2 agents are still stopping",
  });
});
