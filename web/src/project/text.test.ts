import { expect, test } from "vitest";
import type { Error as ApiError } from "../api";
import { dayTimeText } from "../assign/model";
import type { Fail } from "../client/http";
import { segsText } from "../text/labels";
import { ruleText } from "../text/rules";
import {
  dayTime,
  eventText,
  GONE,
  refusal,
  SAVE_FAILED,
  STALE,
  sourceText,
  webLink,
  whoText,
} from "./text";

test("source words", () => {
  const words = (r: Parameters<typeof sourceText>[0]) => segsText(sourceText(r));
  expect(words({ source: "ui" })).toBe("added in the web app");
  expect(words({ source: "thread", item: "it_0123456789" })).toBe("in a thread on it_0123456789");
  expect(words({ source: "thread" })).toBe("in a thread");
  expect(words({ source: "verbal" })).toBe("told to the foreman");
  expect(words({ source: "migrated" })).toBe("imported from plan.md");
});

test("webLink: http(s) with a host and no credentials only", () => {
  expect(webLink("https://example.com/a?b=1")).toBe("https://example.com/a?b=1");
  expect(webLink("http://example.com")).toBe("http://example.com");
  expect(webLink("javascript:alert(1)")).toBeNull();
  expect(webLink("https://user:pw@example.com/")).toBeNull();
  expect(webLink("https://user@example.com/")).toBeNull();
  expect(webLink("ftp://example.com/")).toBeNull();
  expect(webLink("file:///etc/passwd")).toBeNull();
  expect(webLink("docs/readme.md")).toBeNull();
  expect(webLink(undefined)).toBeNull();
});

test("whoText names the agent with its model, and the foreman", () => {
  expect(whoText("human")).toBe("you");
  expect(whoText("system")).toBe("system");
  expect(
    whoText({ agent: { handle: "fm-1", agent: "claude", model: "opus", foreman: true } }),
  ).toBe("Foreman · fm-1");
  expect(
    whoText({ agent: { handle: "w-2", agent: "codex", model: "gpt-5", foreman: false } }),
  ).toBe("Codex · GPT-5 · w-2");
});

test("dayTime matches dayTimeText", () => {
  for (const t of [0, 1_795_000_000_000, 1_795_043_999_000, Date.UTC(2026, 11, 31, 23, 59)])
    expect(dayTime(t)).toBe(dayTimeText(t));
});

const api = (status: number, detail: ApiError["detail"], message = "daemon words"): Fail => ({
  type: "api",
  status,
  error: { kind: Object.keys(detail)[0] as ApiError["kind"], detail, message },
});

test("refusal per code, in plain words", () => {
  expect(refusal(api(403, { rule: { "human-only": { action: "edit-charter" } } }))).toEqual({
    text: ["Only you may edit the charter."],
  });
  expect(
    segsText(
      refusal(api(403, { rule: { "actor-not-allowed": { action: "add-ruling", role: "AG" } } }))
        .text,
    ),
  ).toBe(ruleText({ "actor-not-allowed": { action: "add-ruling", role: "AG" } }));
  expect(refusal(api(409, { store: { code: "stale-charter", item: null, path: null } }))).toEqual({
    text: [STALE],
    stale: true,
  });
  for (const id of ["ruling", "context"])
    expect(refusal(api(404, { "not-found": { id } }))).toEqual({ text: [GONE], gone: true });
  expect(refusal(api(503, { unavailable: { reason: "project repo" } }))).toEqual({
    text: ["No repo of this project can take changes right now."],
  });
  expect(refusal(api(503, { unavailable: { reason: "repo r1: first fetch pending" } }))).toEqual({
    text: ["A repo of this project is still opening. Try again in a moment."],
  });
  const closed = refusal(
    api(503, {
      unavailable: { reason: "repo r1: needs a login: run `pernix repo login r1 --login <login>`" },
    }),
  );
  expect(segsText(closed.text)).toBe("No repo of this project can take changes right now.");
  const bad = refusal(api(400, { "bad-request": { field: "quote" } }));
  expect(bad.field).toBe("quote");
  expect(segsText(bad.text)).not.toMatch(/quote|bad-request/);
  for (const f of [
    { type: "network" },
    { type: "offline" },
    { type: "http", status: 502 },
  ] as Fail[])
    expect(refusal(f)).toEqual({ text: [SAVE_FAILED] });
  expect(SAVE_FAILED).toBe("Couldn't save. Try again.");
});

test("eventText per kind", () => {
  const charter = {
    rev: "pe_c1",
    version: 3,
    text: "t",
    html: "<p>t</p>",
    by: "human",
    at: 0,
  } as const;
  expect(eventText({ kind: "charter-saved", charter })).toBe("Charter saved · version 3");
  expect(eventText({ kind: "ruling-added" })).toBe("Ruling added");
  expect(eventText({ kind: "ruling-retired" })).toBe("Ruling retired");
  expect(eventText({ kind: "context-added" })).toBe("Context added");
  expect(eventText({ kind: "context-removed" })).toBe("Context removed");
  expect(eventText({ kind: "migrated" })).toBe("Imported from plan.md");
});

test("G5: the item id in a thread-sourced ruling is a copyable segment", () => {
  const T = "it_0123456789";
  const segs = sourceText({ source: "thread", item: T });
  expect(segs.flatMap((s) => (typeof s === "object" ? [s.id] : []))).toEqual([T]);
});
