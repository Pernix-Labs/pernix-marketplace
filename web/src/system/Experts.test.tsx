import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import { settingsExperts } from "../../e2e/fake/fixtures";
import { toastStore } from "../ui/toasts";
import { addedText, ExpertRow, markText, resultToast } from "./Experts";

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
