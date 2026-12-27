import { readFileSync } from "node:fs";
import type { VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { afterEach, describe, expect, test, vi } from "vitest";
import { attachment, item, post, thread } from "../../e2e/fake/fixtures";
import { MIX_LINES } from "../../e2e/fake/mix";
import type { ActorView, Flag, ItemView, ThreadView } from "../api";

const f = vi.hoisted(() => ({
  url: "/items/it_0123456789/threads",
  online: true,
  mobile: false,
  sent: [] as { body: unknown; key: string | undefined }[],
  reply: null as unknown,
}));

vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useBoard: () => ({ at: 0, entries: [{ id: "it_aaaaaaaaaa", title: "Store bootstrap" }] }),
  useLive: () => ({ writable: f.online }),
}));
vi.mock("../router", async (orig) => ({
  ...(await orig<typeof import("../router")>()),
  useRoute: () => ({ url: f.url }),
  navigate: vi.fn(),
}));
vi.mock("../ui/media", () => ({ useMobile: () => f.mobile, isMac: () => false }));
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: async (_id: string, body: unknown, key?: string) => {
    f.sent.push({ body, key });
    return f.reply;
  },
}));

const { ThreadsTab } = await import("./ThreadsTab");
const { ThreadList } = await import("./ThreadList");
const { Thread, toggle } = await import("./Thread");
const { Post } = await import("./Post");
const { enqueue, pendingFor, queue, send } = await import("./send");
const { toastStore } = await import("../ui/toasts");
const { recordMark } = await import("./unread");

globalThis.DOMParser = class {
  parseFromString(html: string) {
    return { body: { textContent: html.replace(/<[^>]*>/g, "") } };
  }
} as unknown as typeof DOMParser;

const ID = "it_0123456789";
const html = (v: VNode) => renderToString(v);
const claude: ActorView = {
  agent: { handle: "term_8ca9cf", agent: "claude", model: "opus-5.5", foreman: false },
};
const aider: ActorView = {
  agent: { handle: "term_2", agent: "aider", model: "deepseek-r1", foreman: false },
};
const NOW = Date.UTC(2026, 10, 23, 14, 0);
const v = (o: Partial<ItemView> = {}): ItemView => ({ ...item(ID), writable: true, ...o });
const turnFlag = (t: string): Flag => ({
  kind: "waiting-human",
  reason: { "thread-turn": t },
  raisedAt: NOW - 20 * 60_000,
});
const io = (view: ItemView) => ({ view, set: vi.fn(), fresh: vi.fn(async () => null) });

afterEach(() => {
  f.url = `/items/${ID}/threads`;
  f.online = true;
  f.mobile = false;
  f.sent = [];
  queue(ID).set([]);
});

describe("ThreadList", () => {
  test("sorts open first by latest post and shows the turn chip with age", () => {
    const view = v({
      threads: [
        thread({
          id: "th_r",
          posts: [post({ id: "a", at: 99, bodyHtml: "<p>Old</p>" })],
          state: { resolved: { by: "human", at: 1, note: null } },
        }),
        thread({ id: "th_a", posts: [post({ id: "b", at: 5, bodyHtml: "<p>Alpha</p>" })] }),
        thread({
          id: "th_b",
          posts: [post({ id: "c", at: 7, author: claude, bodyHtml: "<p>Beta</p>" })],
        }),
      ],
      flags: [turnFlag("th_b")],
    });
    const out = html(<ThreadList view={view} now={NOW} />);
    expect([...out.matchAll(/thread=(th_\w)/g)].map((m) => m[1])).toEqual(["th_b", "th_a", "th_r"]);
    expect(out).toContain("Waiting on you");
    expect(out).toContain("20m");
    expect(out.match(/Waiting on you/g)).toHaveLength(1);
    expect(out).toContain('<span class="px-tlist__text">Beta</span>');
    expect(out.replace(/<[^>]*>/g, "")).toContain("Claude · Opus 5.5 · term_8ca9cf");
    expect(out).not.toMatch(/<a [^>]*>(?:(?!<\/a>)[\s\S])*<button/);
    expect(out).toContain('aria-label="Copy handle"');
    expect(out).toContain("Resolved");
    expect(out).toContain('href="/items/it_0123456789/threads?thread=th_a"');
  });

  test("a thread without a title: the fallback name, copy button beside the link, not inside", () => {
    const out = html(<ThreadList view={v({ threads: [thread({ posts: [] })] })} now={NOW} />);
    expect(out).toContain(">Thread th_0000000001</span>");
    expect(out).not.toMatch(/<a [^>]*>(?:(?!<\/a>)[\s\S])*<button/);
    expect(out).toContain(
      '</a><button type="button" class="px-copy" aria-label="Copy th_0000000001">',
    );
  });
});

describe("ThreadsTab", () => {
  test("empty state with Start a thread", () => {
    const out = html(<ThreadsTab {...io(v())} />);
    expect(out).toContain("No threads yet");
    expect(out).toContain("the assignee is notified.");
    expect(out).toContain(`href="/items/${ID}/threads?thread=new"`);
    expect(out).toContain("Start a thread");
  });

  test("mobile empty state uses the shorter body", () => {
    f.mobile = true;
    const out = html(<ThreadsTab {...io(v())} />);
    expect(out).toContain("Each comment starts its own thread.");
    expect(out).not.toContain("assignee is notified");
  });

  test("desktop with no open thread shows Pick a thread beside the list", () => {
    const out = html(<ThreadsTab {...io(v({ threads: [thread()] }))} />);
    expect(out).toContain("Pick a thread");
    expect(out).toContain("New thread");
  });

  test("open thread shows header, posts and the composer slot", () => {
    f.url = `/items/${ID}/threads?thread=th_0000000001`;
    const out = html(<ThreadsTab {...io(v({ threads: [thread()] }))} />);
    expect(out).toContain("1 post");
    expect(out).toContain("Resolve");
    expect(out).toContain(">Reply</label>");
  });

  test("mobile thread screen has a back link and no list", () => {
    f.mobile = true;
    f.url = `/items/${ID}/threads?thread=th_0000000001`;
    const out = html(<ThreadsTab {...io(v({ threads: [thread()] }))} />);
    expect(out).toContain(`href="/items/${ID}/threads"`);
    expect(out).toContain(">Threads</a>");
    expect(out).not.toContain("Thread list");
  });

  test.each(["done", "abandoned"] as const)("%s item: no actions, no banner", (status) => {
    f.url = `/items/${ID}/threads?thread=th_0000000001`;
    const out = html(<ThreadsTab {...io(v({ status, threads: [thread()] }))} />);
    expect(out).not.toContain("New thread");
    expect(out).not.toContain("Resolve");
    expect(out).toMatch(/<textarea[^>]*readonly/);
    expect(out).not.toContain("another login");
  });

  test("another login's item: info banner, no actions, no Start a thread", () => {
    const out = html(<ThreadsTab {...io(v({ writable: false }))} />);
    expect(out).toContain("This item is on another login's board. It can't be changed here.");
    expect(out).not.toContain("Start a thread");
  });

  test("shell offline: Resolve disabled with Reconnect to send.", () => {
    f.online = false;
    f.url = `/items/${ID}/threads?thread=th_0000000001`;
    const out = html(<ThreadsTab {...io(v({ threads: [thread()] }))} />);
    expect(out).toMatch(/<button[^>]*disabled[^>]*>Resolve/);
    expect(out).toContain("Reconnect to send.");
  });
});

describe("Post", () => {
  const P = (
    p: ReturnType<typeof post>,
    mobile = false,
    attachments = [] as ReturnType<typeof attachment>[],
  ) => html(<Post p={p} item={ID} attachments={attachments} now={NOW} mobile={mobile} />);

  test("rendered html passed through unchanged", () => {
    expect(P(post({ bodyHtml: MIX_LINES }))).toContain(`px-md">${MIX_LINES}</div>`);
  });

  test("human is You", () => {
    expect(P(post({ at: NOW - 60_000 }))).toMatch(/aria-label="You, \d\d:\d\d"/);
  });

  test("agent with a logo shows model only; desktop meta has handle", () => {
    const out = P(post({ author: claude, at: NOW, needsReply: false }));
    expect(out).toContain('src="/agents/claude.png"');
    expect(out).toContain('<span class="px-agent__name">Opus 5.5</span>');
    expect(out).toContain(
      'aria-label="Focus terminal term_8ca9cf" title="term_8ca9cf">term_8ca9cf</button>',
    );
    expect(out).toContain("</span> · ");
    expect(out).toContain("No reply needed");
    expect(out).toContain('aria-label="Claude · Opus 5.5, ');
  });

  test("agent without a logo shows agent · model; mobile drops handle", () => {
    const out = P(post({ author: aider, at: NOW, needsReply: true }), true);
    expect(out).toContain('<span class="px-agent__name">aider · deepseek-r1</span>');
    expect(out).not.toContain("term_2");
    expect(out).not.toContain("No reply needed");
  });

  test("system meta ends with daemon", () => {
    expect(P(post({ author: "system", at: NOW }))).toMatch(/\d\d:\d\d · daemon/);
  });

  test("cites link with board title, images vs downloads", () => {
    const img = attachment({ id: "at_img", name: "shot.png", media: "png" });
    const svg = attachment({
      id: "at_svg",
      name: "x.svg",
      media: { other: "image/svg+xml" } as never,
    });
    const out = P(post({ cites: ["it_aaaaaaaaaa"], images: ["at_img", "at_svg"] }), false, [
      img,
      svg,
    ]);
    expect(out).toContain('href="/items/it_aaaaaaaaaa"');
    expect(out).toContain("Store bootstrap");
    expect(out).toMatch(/<img src="[^"]*at_img" alt="shot.png" loading="lazy"/);
    expect(out).toMatch(/<a href="[^"]*at_svg" download="x.svg"/);
    expect(out).not.toMatch(/<img[^>]*at_svg/);
  });
});

describe("Post images (F7)", () => {
  test("each thumb has a <name> · <size> caption (R6.4)", () => {
    const img = attachment({ id: "at_img", name: "shot.png", media: "png", size: 2048 });
    const out = html(
      <Post
        p={post({ images: ["at_img"] })}
        item={ID}
        attachments={[img]}
        now={NOW}
        mobile={false}
      />,
    );
    expect(out).toMatch(/<img[^>]*at_img[\s\S]*shot\.png · 2 KB/);
  });

  test("a failed ImageView load toasts OPEN_FAILED", () => {
    const src = readFileSync(new URL("./Post.tsx", import.meta.url), "utf8");
    expect(src).toMatch(
      /m\.openImage\(thumb, pic\(a\), all\.map\(pic\)\),\s*\(\) => toast\("error", OPEN_FAILED\)/,
    );
  });
});

describe("Thread", () => {
  const t1 = (o: Partial<ThreadView> = {}) => thread({ id: "t1", ...o });

  test("turn text and post count", () => {
    const t = t1({
      posts: [post({ id: "a", author: claude }), post({ id: "b", needsReply: true, at: 2 })],
    });
    const out = html(
      <Thread t={t} io={io(v({ threads: [t] }))} ro={false} online now={NOW} mobile={false} />,
    );
    expect(out).toContain("2 posts");
    expect(out).toContain("Claude's turn");
    const mine = html(
      <Thread
        t={t1()}
        io={io(v({ flags: [turnFlag("t1")] }))}
        ro={false}
        online
        now={NOW}
        mobile={false}
      />,
    );
    expect(mine).toContain("Your turn");
  });

  test("resolved: Resolved by and Reopen", () => {
    const t = t1({ state: { resolved: { by: "human", at: NOW - 3 * 60_000, note: null } } });
    const out = html(<Thread t={t} io={io(v())} ro={false} online now={NOW} mobile={false} />);
    expect(out).toContain("Resolved by you · 3m");
    expect(out).toContain("Reopen");
    expect(html(<Thread t={t} io={io(v())} ro online now={NOW} mobile={false} />)).not.toContain(
      "Reopen",
    );
  });

  test("pending rows after posts: Sending has no Retry, Failed has Retry", () => {
    enqueue(ID, {
      key: "k1",
      thread: "t1",
      body: "first",
      needsReply: true,
      images: [],
      state: "sending",
      at: 10,
    });
    enqueue(ID, {
      key: "k2",
      thread: "t1",
      body: "second",
      needsReply: true,
      images: [],
      state: "failed",
      at: 11,
    });
    const out = html(<Thread t={t1()} io={io(v())} ro={false} online now={NOW} mobile={false} />);
    expect(out.indexOf("Fixture post")).toBeLessThan(out.indexOf("first"));
    expect(out).toContain("Sending");
    expect(out).toContain("Couldn't send.");
    expect(out.match(/Retry/g)).toHaveLength(1);
    expect(out.indexOf("Retry")).toBeGreaterThan(out.indexOf("second"));
    // R15.2: Sending/Failed go through the thread's one persistent live region (F8).
    expect(out.match(/role="status"/g)).toHaveLength(1);
  });
});

describe("unread (R2)", () => {
  const un = (id: string, o: Partial<ThreadView> = {}) =>
    thread({
      id,
      unread: true,
      posts: [
        post({ id: `${id}a`, unread: false }),
        post({ id: `${id}b`, author: claude, at: 2, unread: true }),
      ],
      ...o,
    });
  const dots = (s: string) => s.match(/px-tlist__unread/g)?.length ?? 0;
  const lit = (s: string) => s.match(/px-post--unread/g)?.length ?? 0;
  const pendingRow = (thread: string) =>
    enqueue(ID, {
      key: "k9",
      thread,
      body: "mine",
      needsReply: true,
      images: [],
      state: "failed",
      at: 9,
    });

  test("unread row and post states, none when absent", () => {
    const t = un("ua");
    const read = thread({ id: "ub", unread: false, posts: [post({ id: "ubx", unread: false })] });
    const agent = thread({ id: "uc", posts: [post({ id: "ucx" })] });
    const list = html(<ThreadList view={v({ threads: [t, read, agent] })} now={NOW} />);
    expect(dots(list)).toBe(1);
    expect(list).toContain('<span class="px-sr-only">Unread</span>');
    // DS6: the dot sits before the meta, not inside it.
    expect(list).toContain(
      '<span class="px-tlist__unread" aria-hidden="true"></span><span class="px-tlist__meta">',
    );
    pendingRow("ua");
    const out = html(
      <Thread t={t} io={io(v({ threads: [t] }))} ro={false} online now={NOW} mobile={false} />,
    );
    expect(lit(out)).toBe(1);
    expect(out.match(/>Unread</g)).toHaveLength(1);
    const plain = (x: ThreadView) =>
      html(<Thread t={x} io={io(v({ threads: [x] }))} ro online now={NOW} mobile={false} />);
    expect([lit(plain(read)), lit(plain(agent))]).toEqual([0, 0]);
    expect(
      html(<Post p={post()} item={ID} attachments={[]} now={NOW} mobile={false} />),
    ).not.toContain("Unread");
  });

  test("row clears only after the 200; post highlight held until remount", () => {
    const t = un("ud");
    const view = v({ threads: [t] });
    const row = () => dots(html(<ThreadList view={view} now={NOW} />));
    const open = () =>
      lit(html(<Thread t={t} io={io(view)} ro={false} online={false} now={NOW} mobile={false} />));
    expect([row(), open()]).toEqual([1, 1]);
    recordMark(ID, t, "udb");
    expect([row(), open()]).toEqual([0, 0]);
  });
});

describe("resolve and reopen commands", () => {
  const ok = (itemView: ItemView | null) => ({
    ok: true,
    status: 200,
    value: { item: ID, replayed: false, events: [], itemView },
  });

  test("resolve sends resolve-thread, one new key per action, 200 -> set", async () => {
    const next = v();
    f.reply = ok(next);
    const x = io(v());
    await toggle(thread({ id: "t1" }), x);
    await toggle(thread({ id: "t1" }), x);
    expect(f.sent.map((s) => s.body)).toEqual([
      { kind: "resolve-thread", thread: "t1", note: null },
      { kind: "resolve-thread", thread: "t1", note: null },
    ]);
    expect(f.sent[0]?.key).toBeTruthy();
    expect(f.sent[0]?.key).not.toBe(f.sent[1]?.key);
    expect(x.set).toHaveBeenCalledWith(next, []);
  });

  test("reopen sends reopen-thread; no itemView -> fresh", async () => {
    f.reply = ok(null);
    const x = io(v());
    await toggle(thread({ id: "t1", state: { resolved: { by: "human", at: 0, note: null } } }), x);
    expect(f.sent[0]?.body).toEqual({ kind: "reopen-thread", thread: "t1" });
    expect(x.fresh).toHaveBeenCalledOnce();
  });

  test("rule refusal -> ruleText toast; network -> Couldn't resolve", async () => {
    f.reply = {
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "thread-resolved" }, message: "raw" },
      },
    };
    await toggle(thread({ id: "t1" }), io(v()));
    expect(toastStore.get()).toEqual({ tone: "error", text: "That thread is resolved." });
    f.reply = { ok: false, fail: { type: "network" } };
    await toggle(thread({ id: "t1" }), io(v()));
    expect(toastStore.get()).toEqual({ tone: "error", text: "Couldn't resolve. Try again." });
  });
});

test("send: a 401 keeps the post Failed (send.ts 401 branch)", async () => {
  f.reply = {
    ok: false,
    fail: { type: "api", status: 401, error: { kind: "auth", detail: {}, message: "x" } },
  };
  const p = {
    key: "k401",
    thread: "t1",
    body: "b",
    needsReply: true,
    images: [],
    state: "sending" as const,
    at: 1,
  };
  expect(await send(ID, p, io(v()))).toEqual({});
  expect(pendingFor(ID, "t1")).toEqual([{ ...p, state: "failed" }]);
});
