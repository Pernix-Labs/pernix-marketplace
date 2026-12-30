import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import { settingsExperts } from "../../e2e/fake/fixtures";
import type { Error as ApiError, ReasonView } from "../api";
import type { Fail } from "../client/http";
import { segsText } from "../text/labels";
import { toastStore } from "../ui/toasts";
import { addedText, ExpertRow, markText, refusedText, resultToast } from "./Experts";

const [dba] = settingsExperts();

const row = (state: "signed-out" | "unknown" | undefined) =>
  renderToString(
    <ExpertRow
      e={dba}
      state={state}
      writable
      mobile={false}
      onEdit={() => {}}
      onRemove={() => {}}
    />,
  );

test("mark texts for signed-out and not-installed agents", () => {
  expect(markText("signed-out", "claude")).toBe("Can't run: Claude is signed out on this computer");
  expect(markText("not-installed", "opencode")).toBe(
    "Can't run: OpenCode is not installed on this computer",
  );
  expect(row("signed-out")).toContain("Can't run: Claude is signed out on this computer");
});

test("no mark while the state is unknown or not read", () => {
  expect(markText("unknown", "claude")).toBeNull();
  expect(markText(undefined, "claude")).toBeNull();
  expect(row("unknown")).not.toContain("px-exp__mark");
  expect(row(undefined)).not.toContain("px-exp__mark");
});

test("the creator and reason stay after an edit by the human", () => {
  const edited = { ...dba, by: "human" as const, at: dba.at + 1000, reason: undefined };
  expect(addedText(edited)).toBe("Added by the foreman: design needs a DBA");
});

test("a save, copy or removal that is not complete is info, a complete one success", () => {
  const complete = {
    id: "pe_1",
    held: 2,
    repos: 2,
    summary: "Saved in both repos of the project.",
  };
  const partial = {
    ...complete,
    summary: "Saved in alpha. Not yet in beta: repo rb is still opening.",
  };
  resultToast({ ...partial, partial: true });
  expect(toastStore.get()).toMatchObject({ tone: "info", text: partial.summary });
  resultToast(complete);
  expect(toastStore.get()).toMatchObject({ tone: "success", text: complete.summary });
  toastStore.set(null);
});

const api = (detail: ApiError["detail"]): Fail => ({
  type: "api",
  status: 503,
  error: { kind: Object.keys(detail)[0] as ApiError["kind"], detail, message: "daemon words" },
});

test("a refused save or removal names the reason and the step of each project", () => {
  const closed: ReasonView = { code: "repo-closed", repo: "rb", text: "repo rb: is not open" };
  const opening: ReasonView = {
    code: "repo-opening",
    repo: "rc",
    text: "repo rc is still opening. Try again in a moment",
  };
  const refusal = (projects: { project: string; reason: ReasonView | null }[]) =>
    api({ "expert-save": { code: "not-writable", projects } });
  const text = (f: Fail) => {
    const segs = refusedText(f);
    return segs === null ? null : segsText(segs);
  };
  const rows: [string, string | null, string | null][] = [
    [
      "one repo closed",
      text(refusal([{ project: "beta", reason: closed }])),
      "beta can't be changed now: repo rb: is not open. Nothing was saved.",
    ],
    [
      "two projects, one with a reason",
      text(
        refusal([
          { project: "alpha", reason: null },
          { project: "beta", reason: opening },
        ]),
      ),
      "beta can't be changed now: repo rc is still opening. Try again in a moment. Nothing was saved.",
    ],
    [
      "two projects with reasons",
      text(
        refusal([
          { project: "alpha", reason: closed },
          { project: "beta", reason: opening },
        ]),
      ),
      "alpha can't be changed now: repo rb: is not open. beta can't be changed now: repo rc is still opening. Try again in a moment. Nothing was saved.",
    ],
    [
      "no reason on any project keeps its text",
      text(refusal([{ project: "beta", reason: null }])),
      null,
    ],
    [
      "no repo to take changes, not opening",
      text(api({ unavailable: { reason: "repo rb: is not open" } })),
      "No repo of this project can take changes right now. repo rb: is not open",
    ],
    ["a bare identifier keeps its text", text(api({ unavailable: { reason: "stopping" } })), null],
    [
      "no repo to take changes, first fetch pending",
      text(api({ unavailable: { reason: "repo rb: first fetch pending" } })),
      null,
    ],
    ["any other refusal keeps its text", text(api({ "not-found": { id: "expert" } })), null],
  ];
  for (const [name, got, want] of rows) expect(got, name).toBe(want);
});
