import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import { settingsExperts } from "../../e2e/fake/fixtures";
import { addedText, ExpertRow, markText } from "./Experts";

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
