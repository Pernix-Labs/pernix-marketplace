import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import { settingsExperts } from "../../e2e/fake/fixtures";
import type { Error as ApiError, ReasonView } from "../api";
import type { Fail } from "../client/http";
import { addedText, ExpertRow, markText } from "./Experts";
import { removeRefused } from "./Place";

const [dba] = settingsExperts();

const row = (state: "signed-out" | "unknown" | undefined) =>
  renderToString(
    <ExpertRow
      e={{ ...dba, global: false, copies: [], left: [] }}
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

const api = (detail: ApiError["detail"]): Fail => ({
  type: "api",
  status: 503,
  error: { kind: Object.keys(detail)[0] as ApiError["kind"], detail, message: "daemon words" },
});

test("a refused removal names each project and its reason by code, never the server's text", () => {
  const reason = (code: string): ReasonView => ({
    code: code as ReasonView["code"],
    repo: "rb",
    text: "server words",
  });
  const refused = (projects: { project: string; reason: ReasonView | null }[]) =>
    removeRefused(api({ "expert-save": { code: "not-writable", projects } }));
  expect(
    refused([
      { project: "alpha", reason: reason("repo-closed") },
      { project: "beta", reason: reason("a-new-code") },
    ]),
  ).toBe(
    "alpha can't be changed: Pernix can't open its repo, the System page says why. beta can't be changed: Pernix can't change it now. You can untick single projects in Edit.",
  );
  expect(refused([])).toBeNull();
  expect(removeRefused(api({ "not-found": { id: "expert" } }))).toBeNull();
});
