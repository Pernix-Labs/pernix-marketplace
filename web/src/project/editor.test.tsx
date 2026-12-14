import { expect, test } from "vitest";
import { charterView, projectView } from "../../e2e/fake/fixtures";
import type { ProjectView } from "../api";
import { attempt, guard, type Open, opened, saveCmd, type Write } from "./CharterEditor";
import { type Refusal, SAVE_FAILED, STALE } from "./text";

const c1 = charterView(1);
const lose = (n: number) => charterView(n, { rev: `pe_lose${n}`, version: 1 });
const view = (o: Partial<ProjectView> = {}) => projectView({ charter: c1, conflicts: [], ...o });

function writer(replies: (Refusal | null)[]) {
  const sent: { cmd: unknown; key: string }[] = [];
  const write: Write = async (cmd, key) => {
    sent.push({ cmd, key });
    return replies.shift() ?? null;
  };
  return { sent, write };
}

test("one key across retries of one opening", async () => {
  const v = view();
  const o = opened(v);
  const w = writer([{ text: ["Couldn't save. Try again."] }, null]);
  const n = await attempt(o, "draft", async () => v, w.write, SAVE_FAILED);
  expect(n?.error).toEqual(["Couldn't save. Try again."]);
  expect(await attempt(n as Open, "draft", async () => v, w.write, SAVE_FAILED)).toBeNull();
  expect(w.sent.map((s) => s.key)).toEqual([o.key, o.key]);
  expect(w.sent[0].cmd).toEqual({ kind: "save-charter", base: c1.rev, text: "draft" });
});

test("a new conflict blocks Save; the next Save resolves the full current set", async () => {
  const a = lose(2);
  const o = opened(view({ conflicts: [a] }));
  expect(o.seen).toEqual([a.rev]);
  const b = lose(3);
  const now = view({ conflicts: [a, b] });
  const w = writer([]);
  const n = (await attempt(o, "draft", async () => now, w.write, SAVE_FAILED)) as Open;
  expect(w.sent).toEqual([]);
  expect(n.state).toBe("new-conflict");
  expect(n.seen).toEqual([a.rev, b.rev]);
  expect(n.key).toBe(o.key);
  expect(await attempt(n, "draft", async () => now, w.write, SAVE_FAILED)).toBeNull();
  expect(w.sent[0].cmd).toEqual({
    kind: "save-charter",
    base: c1.rev,
    text: "draft",
    resolves: [a.rev, b.rev],
  });
  expect(guard(o, now).state).toBe("new-conflict");
  expect(guard(n, now)).toBe(n);
});

test("stale keeps the draft: a new current rev or a stale-charter refusal", async () => {
  const o = opened(view());
  const w = writer([{ text: [STALE], stale: true }]);
  const moved = view({ charter: charterView(2), conflicts: [c1] });
  const g = (await attempt(o, "draft", async () => moved, w.write, SAVE_FAILED)) as Open;
  expect(g.state).toBe("stale");
  expect(w.sent).toEqual([]);
  const r = (await attempt(o, "draft", async () => view(), w.write, SAVE_FAILED)) as Open;
  expect(r.state).toBe("stale");
  expect(w.sent.map((s) => (s.cmd as { text: string }).text)).toEqual(["draft"]);
});

test("a rebase takes the current rev and conflicts with a new key", () => {
  const o = opened(view());
  const moved = view({ charter: charterView(2), conflicts: [c1] });
  const r = opened(moved);
  expect(r).toMatchObject({ base: charterView(2).rev, seen: [c1.rev], state: "editing" });
  expect(r.key).not.toBe(o.key);
  expect(saveCmd(r, "x")).toEqual({
    kind: "save-charter",
    base: charterView(2).rev,
    text: "x",
    resolves: [c1.rev],
  });
});

test("a failed pre-save read keeps the draft and sends nothing", async () => {
  const o = opened(view());
  const w = writer([]);
  const n = await attempt(o, "draft", async () => null, w.write, SAVE_FAILED);
  expect(w.sent).toEqual([]);
  expect(n).toEqual({ ...o, error: ["Couldn't save. Try again."] });
});

test("first charter: base null, no resolves", () => {
  const o = opened(projectView({ charter: undefined }));
  expect(saveCmd(o, "x")).toEqual({ kind: "save-charter", base: null, text: "x" });
});

test("a conflict leaving the view drops from seen; Save resolves only the remaining ones (F5)", async () => {
  const a = lose(2);
  const b = lose(3);
  const o = opened(view({ conflicts: [a, b] }));
  const now = view({ conflicts: [b] });
  expect(guard(o, now)).toMatchObject({ seen: [b.rev], state: "editing", key: o.key });
  const w = writer([]);
  expect(await attempt(o, "draft", async () => now, w.write, SAVE_FAILED)).toBeNull();
  expect(w.sent).toEqual([
    {
      cmd: { kind: "save-charter", base: c1.rev, text: "draft", resolves: [b.rev] },
      key: o.key,
    },
  ]);
  const gone = opened(view({ conflicts: [a] }));
  await attempt(gone, "draft", async () => view(), w.write, SAVE_FAILED);
  expect(w.sent[1].cmd).toEqual({ kind: "save-charter", base: c1.rev, text: "draft" });
});
