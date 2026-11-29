import { expect, test } from "vitest";
import type { ActorView } from "../api";
import { dayTimeText } from "../assign/model";
import { actorText } from "../text/history";
import { dayTime, sourceText, webLink, whoText } from "./text";

test("source words", () => {
  expect(sourceText({ source: "ui" })).toBe("added in the web app");
  expect(sourceText({ source: "thread", item: "it_0123456789" })).toBe(
    "in a thread on it_0123456789",
  );
  expect(sourceText({ source: "thread" })).toBe("in a thread");
  expect(sourceText({ source: "verbal" })).toBe("told to the foreman");
  expect(sourceText({ source: "migrated" })).toBe("imported from plan.md");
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

test("whoText and dayTime match actorText and dayTimeText", () => {
  const actors: ActorView[] = [
    "human",
    "system",
    { agent: { handle: "fm-1", agent: "claude", model: "opus", foreman: true } },
    { agent: { handle: "w-2", agent: "codex", model: "gpt", foreman: false } },
  ];
  for (const a of actors) expect(whoText(a)).toBe(actorText(a));
  for (const t of [0, 1_795_000_000_000, 1_795_043_999_000, Date.UTC(2026, 11, 31, 23, 59)])
    expect(dayTime(t)).toBe(dayTimeText(t));
});
