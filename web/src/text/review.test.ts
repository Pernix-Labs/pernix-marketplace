import { expect, test } from "vitest";
import {
  approverText,
  failText,
  gateText,
  kindText,
  noteStateText,
  outcomeText,
  phaseText,
  verdictText,
  viaText,
} from "./review";

test("gateText covers every DocGate", () => {
  expect(
    (["missing", "draft", "pending-review", "approved", "changes-requested"] as const).map(
      gateText,
    ),
  ).toEqual(["Missing", "Draft", "Pending review", "Approved", "Changes requested"]);
});

test("viaText and approverText give 04 record parts", () => {
  expect((["ui", "cli", "verbal", "auto-approve"] as const).map(viaText)).toEqual([
    "in the UI",
    "in the CLI",
    "verbally",
    "auto approve",
  ]);
  expect((["human", "foreman"] as const).map(approverText)).toEqual(["you", "the foreman"]);
});

test("verdictText and phaseText give 06 chips and rows", () => {
  expect((["pass", "changes-requested"] as const).map(verdictText)).toEqual([
    "Approved",
    "Changes requested",
  ]);
  expect((["cases", "execution", "skipped"] as const).map(phaseText)).toEqual([
    "Phase 1 · cases",
    "Phase 2 · execution",
    "Skipped",
  ]);
});

test("outcomeText and failText give 06 run table values", () => {
  expect(outcomeText("pass")).toBe("PASS");
  expect(outcomeText({ fail: "code" })).toBe("FAIL");
  expect(outcomeText("blocked")).toBe("BLOCKED");
  expect((["code", "case", "env"] as const).map(failText)).toEqual(["Code", "Case", "Environment"]);
});

test("noteStateText covers every NoteState", () => {
  expect((["draft", "sent"] as const).map(noteStateText)).toEqual(["Draft", "Sent"]);
});

test("kindText covers every AttachmentKind", () => {
  expect(
    [
      "file",
      "image",
      { "spec-doc": "design" },
      { "review-report": 2 },
      "qa-cases",
      "qa-case-review",
      "qa-run",
    ].map((k) => kindText(k as Parameters<typeof kindText>[0])),
  ).toEqual([
    "Attachment",
    "Image",
    "Design",
    "Code Review round 2",
    "QA cases",
    "QA case review",
    "QA run",
  ]);
});

test("an unknown value falls back instead of throwing", () => {
  expect(gateText("later" as never)).toBe("later");
  expect(kindText({ later: 1 } as never)).toBe("Attachment");
});
