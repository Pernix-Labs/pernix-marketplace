import { describe, expect, test } from "vitest";
import type { ActorView, Flag, PostView, ThreadStateView, ThreadView } from "../api";
import { asks, excerpt, sortThreads, turnOf } from "./model";
import { threadStateText } from "./text";
import { threadFallback, titleOf } from "./title";

// Node has no DOMParser; this stub mirrors textContent for daemon HTML (tags dropped, entities decoded). e2e covers domText.
const text = (html: string) =>
  html
    .replace(/<[^>]*>/g, "")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&amp;/g, "&");

const claude: ActorView = {
  agent: { handle: "term_1", agent: "claude", model: "opus", foreman: false },
};
const codex: ActorView = {
  agent: { handle: "term_2", agent: "codex", model: "gpt", foreman: false },
};

let n = 0;
const post = (author: ActorView, bodyHtml: string, at: number, needsReply = false): PostView => ({
  id: `p${n++}`,
  author,
  at,
  body: "",
  bodyHtml,
  needsReply,
  images: [],
  cites: [],
});
const thread = (id: string, posts: PostView[], state: ThreadStateView = "open"): ThreadView => ({
  id,
  openedBy: "human",
  at: 0,
  state,
  posts,
});
const resolved: ThreadStateView = { resolved: { by: "human", at: 9, note: null } };

describe("titleOf", () => {
  test("markdown heading", () => {
    expect(titleOf(thread("t1", [post("human", "<h1>Plan</h1>\n<p>Body</p>\n", 1)]), text)).toBe(
      "Plan",
    );
  });
  test("code block", () => {
    expect(
      titleOf(
        thread("t1", [post("human", "<pre><code>let x = 1;\nlet y;\n</code></pre>\n", 1)]),
        text,
      ),
    ).toBe("let x = 1;");
  });
  test("leading blank lines skipped", () => {
    expect(titleOf(thread("t1", [post("human", "\n<p>  </p>\n<p>Hi</p>", 1)]), text)).toBe("Hi");
  });
  test("HTML entity text", () => {
    expect(titleOf(thread("t1", [post("human", "<p>a &amp; &lt;b&gt;</p>", 1)]), text)).toBe(
      "a & <b>",
    );
  });
  test("empty first post falls back", () => {
    expect(titleOf(thread("t1", [post("human", "", 1), post(claude, "<p>x</p>", 2)]), text)).toBe(
      "Thread t1",
    );
  });
  test("no posts falls back", () => {
    expect(titleOf(thread("t9", []), text)).toBe(threadFallback("t9"));
  });
  test("titleOf uses the served title, first line as fallback", () => {
    const t = thread("t1", [post("human", "<p>First line</p>", 1)]);
    expect(titleOf({ ...t, title: "Retry budget" }, text)).toBe("Retry budget");
    expect(titleOf({ ...t, title: "<b>x</b>" }, text)).toBe("<b>x</b>");
    for (const title of [null, undefined, ""])
      expect(titleOf({ ...t, title }, text)).toBe("First line");
    expect(titleOf({ ...thread("t2", []), title: null }, text)).toBe("Thread t2");
  });
});

test("excerpt uses latest author and first line", () => {
  const t = thread("t1", [
    post("human", "<p>q</p>", 1),
    post(claude, "<p>Done.</p>\n<p>More</p>", 2),
  ]);
  expect(excerpt(t, text)).toEqual({ by: claude, text: "Done." });
  expect(excerpt(thread("t1", [post("human", "<p>q</p>", 1)]), text)).toEqual({
    by: "human",
    text: "q",
  });
});

describe("turnOf", () => {
  const turn = (id: string): Flag => ({
    kind: "waiting-human",
    reason: { "thread-turn": id },
    raisedAt: 0,
  });
  test("thread-turn flag -> you", () => {
    const t = thread("t1", [post(claude, "<p>?</p>", 1, true)]);
    expect(turnOf(t, [turn("t1")])).toBe("you");
    expect(turnOf(t, [turn("t2")])).toBeNull();
  });
  test("human latest with needsReply -> latest agent author", () => {
    const t = thread("t1", [
      post(codex, "a", 1),
      post(claude, "b", 2),
      post("human", "c", 3, true),
    ]);
    expect(turnOf(t, [])).toEqual({ agent: "claude" });
  });
  test("no agent in thread -> agent null", () => {
    expect(turnOf(thread("t1", [post("human", "c", 1, true)]), [])).toEqual({ agent: null });
  });
  test("system post ignored", () => {
    const t = thread("t1", [
      post(claude, "a", 1),
      post("human", "c", 2, true),
      post("system", "s", 3),
    ]);
    expect(turnOf(t, [])).toEqual({ agent: "claude" });
  });
  test("human without needsReply -> null", () => {
    expect(turnOf(thread("t1", [post(claude, "a", 1), post("human", "c", 2)]), [])).toBeNull();
  });
  test("agent latest with needsReply false -> null", () => {
    expect(
      turnOf(thread("t1", [post("human", "c", 1, true), post(claude, "a", 2)]), []),
    ).toBeNull();
  });
  test("resolved -> null", () => {
    const t = thread("t1", [post(claude, "a", 1), post("human", "c", 2, true)], resolved);
    expect(turnOf(t, [turn("t1")])).toBeNull();
  });
});

test("sortThreads: open first, latest post desc, then id", () => {
  const ts = [
    thread("r", [post("human", "x", 99)], resolved),
    thread("b", [post("human", "x", 5)]),
    thread("a", [post("human", "x", 5)]),
    thread("c", [post("human", "x", 1), post("human", "x", 7)]),
  ];
  expect(sortThreads(ts).map((t) => t.id)).toEqual(["c", "a", "b", "r"]);
  expect(ts[0]?.id).toBe("r");
});

test("threadStateText covers every variant", () => {
  const all: ThreadStateView[] = ["open", resolved];
  expect(all.map(threadStateText)).toEqual(["Open", "Resolved"]);
});

describe("asks: the post that waits for the human (turn_at)", () => {
  const sys: ActorView = "system";
  test.each([
    ["agent asks, nothing after", [post(claude, "<p>Q1</p>", 1, true)], 0],
    [
      "agent asks, agent follows up without a question: still asks",
      [post(claude, "<p>Q1</p>", 1, true), post(claude, "<p>more</p>", 2)],
      0,
    ],
    [
      "agent asks again: the newer question",
      [post(claude, "<p>Q1</p>", 1, true), post(claude, "<p>Q2</p>", 2, true)],
      1,
    ],
    [
      "system post between does not change the turn",
      [post(claude, "<p>Q1</p>", 1, true), post(sys, "<p>note</p>", 2)],
      0,
    ],
    [
      "human answers: nobody asks",
      [post(claude, "<p>Q1</p>", 1, true), post("human", "<p>yes</p>", 2)],
      null,
    ],
    [
      "human asks the agent: the agent's turn, not the human's",
      [post("human", "<p>Do X</p>", 1, true)],
      null,
    ],
    [
      "agent answers a human question without a question: nobody",
      [post("human", "<p>Do X</p>", 1, true), post(codex, "<p>done</p>", 2)],
      null,
    ],
  ])("%s", (_, posts, want) => {
    const got = asks(thread("t1", posts));
    expect(got === null ? null : posts.indexOf(got)).toBe(want);
  });

  test("a resolved thread asks nothing", () => {
    expect(asks(thread("t1", [post(claude, "<p>Q1</p>", 1, true)], resolved))).toBeNull();
  });
});
