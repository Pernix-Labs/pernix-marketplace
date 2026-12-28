import { expect, test } from "vitest";
import { REPO_STATES, SYS_NOW, systemAll } from "../../e2e/fake/fixtures";
import type { RepoRow } from "../api";
import { reportText } from "./model";
import { loginError, opening } from "./RepoState";

const pending: RepoRow = { ...REPO_STATES[1], lastFetch: null, items: 0, ci: undefined };

test("opening: a login, no fetch and no items yet", () => {
  expect(opening(pending)).toBe(true);
  for (const o of [{ lastFetch: 1 }, { items: 1 }, { login: null }, { state: "in-sync" as const }])
    expect(opening({ ...pending, ...o })).toBe(false);
});

test("Copy report keeps the wire state and the login command", () => {
  const t = reportText({ ...systemAll, repos: [pending, REPO_STATES[6]] }, SYS_NOW, SYS_NOW);
  expect(t).toContain(" · 0 items · Local commits only\n");
  expect(t).toContain("\n  Bind a GitHub login: pernix repo login acme/nologin\n");
});

test("Copy report leaves out an unreadable repo's reason, which can hold a repo path", () => {
  const reason = "branch pernix is checked out at /Users/me/other — switch that worktree";
  const unreadable: RepoRow = { ...REPO_STATES[1], state: { unreadable: { reason } } };
  const t = reportText({ ...systemAll, repos: [unreadable] }, SYS_NOW, SYS_NOW);
  expect(t).toContain("Can't read this repo");
  expect(t).not.toContain("/Users/me/other");
  expect(t).not.toContain("switch that worktree");
});

test("loginError is plain words for every kind of failure", () => {
  const api = (detail: object) =>
    loginError({
      type: "api",
      status: 400,
      error: { kind: "store", detail, message: "raw" } as never,
    });
  expect(api({ "bad-request": { field: "login" } })).toBe(
    "That is not a valid GitHub account name.",
  );
  expect(api({ unavailable: { reason: "x" } })).toBe("Couldn't log in. Try again.");
  expect(api({ unavailable: { reason: "repo r: pernix tries to open it now" } })).toBe(
    "This repo is still opening. Try again in a moment.",
  );
  expect(api({ unavailable: { reason: "stopping" } })).toBe(
    "Pernix is stopping. Try again in a moment.",
  );
  expect(api({ unavailable: { reason: "repo r: first fetch pending" } })).toBe(
    "This repo is still opening. Try again in a moment.",
  );
  expect(api({ store: { code: "locked" } })).toBe(
    "Couldn't open this repo. The reason is shown above.",
  );
  expect(api({ "not-found": { id: "x" } })).toBe("Couldn't log in. Try again.");
  expect(loginError({ type: "http", status: 500 })).toBe("Couldn't log in. Try again.");
  expect(loginError({ type: "network" })).toBe("Couldn't reach Pernix. Try to log in again.");
});
