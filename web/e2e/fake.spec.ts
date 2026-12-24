import { createHash } from "node:crypto";
import type { BoardEntry, ItemView, RuleError, Status } from "../src/api";
import * as fx from "./fake/fixtures";
import {
  AT,
  applied,
  attachment,
  boardOf,
  createRefused,
  event,
  hashOf,
  itemFor,
  itemOf,
  movesFor,
  ONE_OFF,
  oneOff,
  PAYLOAD,
  payload,
  post,
  refusal,
  renderPayload,
  ruleError,
  spec,
  systemNullProjects,
  textRefused,
  thread,
  withEvents,
} from "./fake/fixtures";
import { MIX_LINES, mixDoc } from "./fake/mix";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test } from "./test";

async function session(fake: Fake): Promise<string> {
  const res = await fetch(`${fake.url}/api/session`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ token: fake.issueToken() }),
  });
  expect(res.status).toBe(204);
  return (res.headers.get("set-cookie") ?? "").split(";")[0];
}

async function stream(fake: Fake, cookie: string, since?: string) {
  const ctl = new AbortController();
  const q = since ? `?since=${since}` : "";
  const res = await fetch(`${fake.url}/api/events${q}`, {
    headers: { cookie },
    signal: ctl.signal,
  });
  expect(res.headers.get("content-type")).toBe("text/event-stream");
  const reader = (res.body as ReadableStream<Uint8Array>).getReader();
  const dec = new TextDecoder();
  let buf = "";
  return {
    async frames(n: number): Promise<string[]> {
      while (buf.split("\n\n").length - 1 < n) {
        const { value, done } = await reader.read();
        if (done) throw new Error(`stream ended: ${buf}`);
        buf += dec.decode(value, { stream: true });
      }
      const all = buf.split("\n\n");
      buf = all.slice(n).join("\n\n");
      return all.slice(0, n);
    },
    close: () => ctl.abort(),
  };
}

test("static and SPA fallback serve during down; API does not", async ({ fake, page, request }) => {
  fake.down(true);
  for (const path of ["/", "/board", "/items/item-1/docs"]) {
    const res = await request.get(path);
    expect(res.status()).toBe(200);
    expect(await res.text()).toContain('<div id="app">');
    expect(res.headers()["content-security-policy"]).toBe(
      "default-src 'self'; img-src 'self' blob:",
    );
    expect(res.headers()["x-frame-options"]).toBe("DENY");
  }
  expect((await request.get("/assets/missing.js")).status()).toBe(404);
  await expect(request.get("/api/board")).rejects.toThrow();
  await expect(request.get("/healthz")).rejects.toThrow();
  const res = await page.goto("/theme-boot.js");
  expect(res?.status()).toBe(200);
  fake.down(false);
  expect((await request.get("/healthz")).status()).toBe(200);
  expect(fake.requests).toContain("GET /api/board");
});

test("API is 401 session-ended without cookie; R5.10 headers", async ({ request }) => {
  const res = await request.get("/api/board");
  expect(res.status()).toBe(401);
  expect(await res.json()).toMatchObject({ kind: "auth", detail: { auth: "session-ended" } });
  const h = res.headers();
  expect(h["cache-control"]).toBe("no-store");
  expect(h["content-security-policy"]).toBe("default-src 'self'; img-src 'self' blob:");
  expect(h["x-content-type-options"]).toBe("nosniff");
  expect(h["referrer-policy"]).toBe("no-referrer");
  expect(h["x-frame-options"]).toBe("DENY");
});

test("token exchange sets cookie once; reused token is link-invalid", async ({ fake, request }) => {
  const token = fake.issueToken();
  const ok = await request.post("/api/session", { data: { token } });
  expect(ok.status()).toBe(204);
  expect(ok.headers()["set-cookie"]).toMatch(
    new RegExp(
      `^pernix_session_${new URL(fake.url).port}=[0-9a-f]+; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000$`,
    ),
  );
  expect((await request.get("/api/board")).status()).toBe(200);
  const again = await request.post("/api/session", { data: { token } });
  expect(again.status()).toBe(401);
  expect(await again.json()).toMatchObject({ kind: "auth", detail: { auth: "link-invalid" } });
  fake.endSessions();
  expect((await request.get("/api/board")).status()).toBe(401);
});

test("SSE: resync first, since replay, newBoot resync, keepalive", async ({ fake }) => {
  const cookie = await session(fake);
  const s1 = await stream(fake, cookie);
  expect(await s1.frames(1)).toEqual(["event: resync\ndata: {}"]);
  expect(fake.streams()).toBe(1);

  fake.emit(event("item-1"));
  fake.emit(event("item-2"));
  const [f1, f2] = await s1.frames(2);
  const id1 = /^id: (\S+)/.exec(f1)?.[1] ?? "";
  expect(id1).toMatch(/^[0-9a-f]+-1$/);
  expect(f2).toContain("\nevent: ev\ndata: ");
  expect(JSON.parse(f2.split("data: ")[1])).toMatchObject({ pos: 2, id: { item: "item-2" } });

  await fake.keepalive();
  expect(await s1.frames(1)).toEqual([":"]);

  const s2 = await stream(fake, cookie, id1);
  expect((await s2.frames(1))[0]).toMatch(/-2\nevent: ev\n/);

  fake.newBoot();
  expect(fake.streams()).toBe(0);
  const s3 = await stream(fake, cookie, id1);
  expect(await s3.frames(1)).toEqual(["event: resync\ndata: {}"]);
  fake.emit(event());
  expect((await s3.frames(1))[0]).not.toContain(id1.split("-")[0]);
  s1.close();
  s2.close();
  s3.close();
});

test("resync() writes the frame and then ends the stream", async ({ fake }) => {
  const s = await stream(fake, await session(fake));
  await s.frames(1);
  fake.resync();
  expect(await s.frames(1)).toEqual(["event: resync\ndata: {}"]);
  await expect(s.frames(1)).rejects.toThrow("stream ended");
  expect(fake.streams()).toBe(0);
});

test("collector fails on a missing static asset, ignores API 401", async ({ context }) => {
  const page = await context.newPage();
  const errors = await collectErrors(page);
  await page.goto("/theme-boot.js");
  await page.evaluate(async () => {
    await fetch("/api/board");
    await new Promise((done) => {
      const s = document.createElement("script");
      s.src = "/assets/missing.js";
      s.onerror = done;
      document.head.append(s);
    });
  });
  await expect.poll(() => errors).toContainEqual(expect.stringContaining("status of 404"));
  expect(errors.some((e) => /status of 401\b/.test(e))).toBe(false);
  await page.close();
});

test("repos/sync and orca/read-now answer 202 like the daemon", async ({ fake }) => {
  const cookie = await session(fake);
  for (const p of ["/api/repos/sync", "/api/orca/read-now"]) {
    const res = await fetch(`${fake.url}${p}`, { method: "POST", headers: { cookie } });
    expect(res.status, p).toBe(202);
  }
});

test("mutations without Idempotency-Key are 400 bad-request like the daemon", async ({ fake }) => {
  const cookie = await session(fake);
  for (const p of ["/api/items", "/api/items/it_0123456789/commands"]) {
    const missing = await fetch(`${fake.url}${p}`, { method: "POST", headers: { cookie } });
    expect(missing.status, p).toBe(400);
    expect(await missing.json()).toEqual({
      kind: "bad-request",
      detail: { "bad-request": { field: "idempotency-key" } },
      message: "bad request",
    });
    const keyed = await fetch(`${fake.url}${p}`, {
      method: "POST",
      headers: { cookie, "Idempotency-Key": crypto.randomUUID() },
    });
    expect(keyed.status, p).toBe(200);
  }
});

const keyed = (cookie: string) => ({ cookie, "Idempotency-Key": crypto.randomUUID() });

test("setItem is served by GET /api/items/:id; other ids stay the default", async ({ fake }) => {
  const cookie = await session(fake);
  const e = boardOf(9).entries[3];
  const v = itemOf(e, { moves: movesFor(e.status, "override"), history: withEvents(50, e.id) });
  fake.setItem(v);
  const served =
    v.type === "spec"
      ? {
          ...v,
          roleAgents: expect.any(Array),
          autoMergeSetting: { own: v.autoMerge, default: false },
          autoApproveSetting: { own: v.autoApprove, default: true },
        }
      : v;
  const res = await fetch(`${fake.url}/api/items/${e.id}`, { headers: { cookie } });
  expect(await res.json()).toEqual(served);
  const other = await (await fetch(`${fake.url}/api/items/item-2`, { headers: { cookie } })).json();
  expect(other).toMatchObject({ id: "item-2", title: "Fixture item-2" });
  const cmd = await fetch(`${fake.url}/api/items/${e.id}/commands`, {
    method: "POST",
    headers: keyed(cookie),
    body: "{}",
  });
  expect((await cmd.json()).itemView).toEqual(served);
});

test("override lifts the hold; only in the held stage does it also move back (engine T8)", async ({
  fake,
}) => {
  const cookie = await session(fake);
  const b = boardOf(24);
  fake.setBoard(b);
  const at = (s: Status) => b.entries.find((x) => x.status === s) as BoardEntry;
  const ip = itemOf(at("in-progress"), { moves: movesFor("in-progress", "override") });
  const cr = itemOf(at("code-review"), { moves: movesFor("code-review", "override") });
  expect([ip.review.heldSince, cr.review.heldSince]).not.toContain(null);
  fake.setItem(ip);
  fake.setItem(cr);
  const post = (id: string) =>
    fetch(`${fake.url}/api/items/${id}/commands`, {
      method: "POST",
      headers: keyed(cookie),
      body: JSON.stringify({ kind: "override", reason: "r" }),
    });
  const lifted = { heldSince: null, overrides: 1 };
  expect((await (await post(ip.id)).json()).itemView).toMatchObject({
    status: "in-progress",
    review: lifted,
  });
  expect((await (await post(cr.id)).json()).itemView).toMatchObject({
    status: "in-progress",
    review: lifted,
  });
  const again = await post(ip.id);
  expect(again.status).toBe(409);
  expect(await again.json()).toEqual(ruleError("nothing-held"));
});

test("onCommand responds with status/body, 409 rule error, or destroys the socket", async ({
  fake,
}) => {
  const cookie = await session(fake);
  const seen: [string, unknown][] = [];
  const rule = ruleError("item-terminal");
  fake.onCommand((id, body) => {
    seen.push([id, body]);
    return id === "gone" ? "destroy" : { status: 409, body: rule };
  });
  const post = (id: string) =>
    fetch(`${fake.url}/api/items/${id}/commands`, {
      method: "POST",
      headers: keyed(cookie),
      body: JSON.stringify({ kind: "move", to: "done" }),
    });
  const res = await post("it_0123456789");
  expect(res.status).toBe(409);
  expect(await res.json()).toEqual({
    kind: "rule",
    detail: { rule: "item-terminal" },
    message: "rule",
  });
  expect(seen).toEqual([["it_0123456789", { kind: "move", to: "done" }]]);
  await expect(post("gone")).rejects.toThrow();
});

test("hold keeps matching API requests pending until release; static never held", async ({
  fake,
  request,
}) => {
  const cookie = await session(fake);
  const release = fake.hold("/");
  let done = false;
  const pending = fetch(`${fake.url}/api/items/item-1`, { headers: { cookie } }).then((r) => {
    done = true;
    return r;
  });
  expect((await request.get("/theme-boot.js")).status()).toBe(200);
  await new Promise((ok) => setTimeout(ok, 100));
  expect(done).toBe(false);
  release();
  expect((await pending).status).toBe(200);
  const unheld = await fetch(`${fake.url}/api/items/item-1`, { headers: { cookie } });
  expect(unheld.status).toBe(200);
});

test("withLiveness gives every agent entry a state and covers every LivenessState", () => {
  const b = fx.withLiveness(boardOf(24));
  const agents = b.entries.filter((e) => typeof e.assignee === "object");
  expect(new Set(agents.map((e) => e.liveness))).toEqual(new Set(fx.LIVENESS));
  for (const e of b.entries.filter((e) => typeof e.assignee !== "object"))
    expect(e).not.toHaveProperty("liveness");
});

test("boardOf(300) covers every status, type, flag, assignee, project and repo", () => {
  const { entries } = boardOf(300);
  expect(entries).toHaveLength(300);
  expect(boardOf(300)).toEqual(boardOf(300, 1));
  expect(boardOf(300, 2).entries[0].id).not.toBe(entries[0].id);
  const ids = new Set(entries.map((e) => e.id));
  expect(ids.size).toBe(300);
  for (const id of ids) expect(id).toMatch(/^it_[0-9a-f]{10}$/);
  const set = (f: (e: (typeof entries)[number]) => unknown) => new Set(entries.map(f)).size;
  expect(set((e) => e.status)).toBe(9);
  expect(set((e) => e.type)).toBe(2);
  expect(set((e) => e.project)).toBe(3);
  expect(set((e) => e.repo)).toBe(5);
  expect(set((e) => JSON.stringify(e.assignee))).toBe(4);
  expect(new Set(entries.flatMap((e) => e.flags.map((f) => f.kind))).size).toBe(6);
  expect(entries.every((e) => e.flags.every((f) => f.raisedAt > 0))).toBe(true);
  expect(set((e) => JSON.stringify(e.gates))).toBeGreaterThan(3);
  expect(entries.filter((e) => e.seal === "match").length).toBeGreaterThan(0);
  expect(entries.filter((e) => e.error !== null)).toHaveLength(1);
  expect(boardOf(49).entries.some((e) => e.error !== null)).toBe(false);
  const moves = movesFor("planned", "assignee-required");
  expect(moves.map((m) => m.to)).toHaveLength(9);
  expect(moves[2].verdict).toMatchObject({
    rejected: { error: { preconditions: { primary: "assignee-required" } } },
  });
  expect(withEvents(50)).toHaveLength(50);
});

test("onCreate gets body and key; default answers a new id with its itemView", async ({ fake }) => {
  const cookie = await session(fake);
  const create = (headers: Record<string, string>) =>
    fetch(`${fake.url}/api/items`, { method: "POST", headers, body: '{"title":"t"}' });
  const a = await (await create(keyed(cookie))).json();
  const b = await (await create(keyed(cookie))).json();
  expect(a.item).toMatch(/^it_[0-9a-f]{10}$/);
  expect(a.item).not.toBe(b.item);
  expect(a.itemView.id).toBe(a.item);
  const got = await fetch(`${fake.url}/api/items/${a.item}`, { headers: { cookie } });
  expect(await got.json()).toEqual(a.itemView);

  const seen: [unknown, string | null][] = [];
  const refused = createRefused(["title-valid", "model-set"]);
  fake.onCreate((body, key) => {
    seen.push([body, key]);
    return seen.length === 1 ? { status: 409, body: refused } : "destroy";
  });
  const res = await create({ cookie, "Idempotency-Key": "k1" });
  expect(res.status).toBe(409);
  expect(await res.json()).toEqual(refused);
  expect(refused.detail.rule).toMatchObject({
    preconditions: { row: "T1", failed: ["title-valid", "model-set"], primary: "title-invalid" },
  });
  expect(seen).toEqual([[{ title: "t" }, "k1"]]);
  await expect(create(keyed(cookie))).rejects.toThrow();
});

test("onRender gets the body; default is the fixture preview", async ({ fake }) => {
  const cookie = await session(fake);
  const render = () =>
    fetch(`${fake.url}/api/render`, {
      method: "POST",
      headers: { cookie },
      body: JSON.stringify({ markdown: "# x", item: null }),
    });
  expect(await (await render()).json()).toEqual({ html: "<p>fixture</p>" });
  const seen: unknown[] = [];
  fake.onRender((body) => {
    seen.push(body);
    return { status: 200, body: { html: renderPayload } };
  });
  expect(await (await render()).json()).toEqual({ html: renderPayload });
  expect(seen).toEqual([{ markdown: "# x", item: null }]);
});

test("mutations() logs mutating requests with key and body, incl. destroyed ones", async ({
  fake,
}) => {
  const cookie = await session(fake);
  fake.onCommand(() => "destroy");
  await fetch(`${fake.url}/api/items`, {
    method: "POST",
    headers: { cookie, "Idempotency-Key": "c1" },
    body: '{"title":"t"}',
  });
  await expect(
    fetch(`${fake.url}/api/items/it_1/commands`, {
      method: "POST",
      headers: { cookie, "Idempotency-Key": "c2" },
      body: '{"kind":"edit-title"}',
    }),
  ).rejects.toThrow();
  await fetch(`${fake.url}/api/items/it_1/commands`, { method: "POST", headers: { cookie } });
  await fetch(`${fake.url}/api/render`, { method: "POST", headers: { cookie }, body: "{}" });
  await fetch(`${fake.url}/api/board`, { headers: { cookie } });
  expect(fake.mutations()).toEqual([
    { method: "POST", path: "/api/items", key: "c1", body: { title: "t" } },
    { method: "POST", path: "/api/items/it_1/commands", key: "c2", body: { kind: "edit-title" } },
    { method: "POST", path: "/api/items/it_1/commands", key: null, body: null },
  ]);
  expect(fake.requests).toContain("GET /api/board");
});

test("form fixtures: textRefused, itemFor, systemNullProjects", async ({ fake }) => {
  expect(textRefused("title", "too-long", 120)).toEqual({
    kind: "rule",
    detail: { rule: { text: { "too-long": { field: "title", max: 120 } } } },
    message: "rule",
  });
  expect(textRefused("title", "too-short", 1).detail.rule).toEqual({
    text: { "too-short": { field: "title", min: 1 } },
  });
  const v = itemFor("planned", { id: "it_0000000001", title: "T" });
  expect(v).toMatchObject({ id: "it_0000000001", status: "planned", title: "T" });
  expect(v.moves[2].verdict).toHaveProperty("allowed");
  const s = systemNullProjects();
  expect(s.repos.length).toBeGreaterThan(0);
  expect(s.repos.every((r) => r.project === null)).toBe(true);
  fake.setSystem(s);
  const cookie = await session(fake);
  expect(
    (await (await fetch(`${fake.url}/api/system`, { headers: { cookie } })).json()).repos,
  ).toEqual(s.repos);
});

const upload = (fake: Fake, cookie: string, type: string, body: string, key: string) =>
  fetch(`${fake.url}/api/items/it_1/uploads`, {
    method: "POST",
    headers: { cookie, "Content-Type": type, "Idempotency-Key": key },
    body,
  });

test("upload default answers Staged; onUpload gets id, media, bytes and key", async ({ fake }) => {
  const cookie = await session(fake);
  const res = await upload(fake, cookie, "text/markdown; charset=utf-8", "a\nb", "u1");
  expect(res.status).toBe(200);
  expect(await res.json()).toEqual({
    hash: `sha256:${createHash("sha256").update("a\nb").digest("hex")}`,
    size: 3,
    lines: 2,
    media: "markdown",
  });
  expect(
    (await (await upload(fake, cookie, "IMAGE/SVG+XML", "<svg/>", "u2")).json()).media,
  ).toEqual({ other: "image/svg+xml" });
  const seen: unknown[] = [];
  fake.onUpload((id, media, bytes, key) => {
    seen.push([id, media, bytes.toString(), key]);
    return refusal({ "too-large": 10 });
  });
  const big = await upload(fake, cookie, "image/png", "x", "u3");
  expect(big.status).toBe(413);
  expect((await big.json()).detail).toEqual({ "too-large": { limit: 10 } });
  expect(seen).toEqual([["it_1", "png", "x", "u3"]]);
  expect(fake.mutations().map((m) => [m.path, m.key])).toEqual([
    ["/api/items/it_1/uploads", "u1"],
    ["/api/items/it_1/uploads", "u2"],
    ["/api/items/it_1/uploads", "u3"],
  ]);
});

test("attachment bytes carry daemon headers per media", async ({ fake }) => {
  const cookie = await session(fake);
  const get = (at: string) =>
    fetch(`${fake.url}/api/items/it_1/attachments/${at}`, { headers: { cookie } });
  const svg = '<svg onload="window.__px=2"><script>window.__px=1</script></svg>';
  fake.addAttachment(
    "it_1",
    attachment({ id: "at_00000000s1", name: "x.svg", media: { other: "image/svg+xml" } }),
    Buffer.from(svg),
  );
  fake.addAttachment("it_1", attachment({ id: "at_00000000p1", media: "png" }), Buffer.from("PNG"));
  fake.addAttachment("it_1", attachment({ id: "at_00000000m1" }), Buffer.from("# hi"));
  const cases = [
    ["at_00000000s1", "image/svg+xml", "attachment", svg],
    ["at_00000000p1", "image/png", "inline", "PNG"],
    ["at_00000000m1", "text/plain; charset=utf-8", "inline", "# hi"],
  ];
  for (const [at, type, disposition, body] of cases) {
    const res = await get(at);
    expect(res.status).toBe(200);
    expect(res.headers.get("content-type")).toBe(type);
    expect(res.headers.get("content-disposition")).toBe(disposition);
    expect(res.headers.get("x-content-type-options")).toBe("nosniff");
    expect(res.headers.get("content-security-policy")).toBe(
      "default-src 'self'; img-src 'self' blob:",
    );
    expect(await res.text()).toBe(body);
  }
  const staged = await (await upload(fake, cookie, "text/html", "<p>x</p>", "u1")).json();
  fake.setItem({
    ...itemFor("in-progress", { id: "it_1" }),
    attachments: [attachment({ id: "at_00000000h1", media: staged.media, hash: staged.hash })],
  });
  const html = await get("at_00000000h1");
  expect(html.headers.get("content-type")).toBe("text/html");
  expect(html.headers.get("content-disposition")).toBe("attachment");
  expect(await html.text()).toBe("<p>x</p>");
});

test("thread fixtures, applied ops and refusals", () => {
  const p = post({ author: "system", body: "b", needsReply: true, images: ["at_1"] });
  const t = thread({ id: "th_0000000002", posts: [p] });
  expect(t).toMatchObject({ id: "th_0000000002", openedBy: "system", state: "open", posts: [p] });
  expect(attachment({ media: "gif" })).toMatchObject({ kind: "image", lines: null });
  const v = { ...itemFor("in-progress", { id: "it_1" }), threads: [t] };
  const a = applied(v, [
    { "thread-opened": { thread: t.id, post: p.id } },
    { post: { thread: t.id, post: p.id } },
    { "attachment-added": "at_1" },
  ]);
  expect(a.itemView).toBe(v);
  expect(a.events.map((e) => e.kind)).toEqual(["thread-open", "thread-post", "attach"]);
  expect(new Set(a.events.map((e) => e.id.key)).size).toBe(3);
  expect(applied("it_2")).toMatchObject({ item: "it_2", events: [] });
  expect(refusal("image-rejected")).toEqual({
    status: 422,
    body: ruleError({ "image-rejected": { reason: "media-type" } }),
  });
  expect(refusal("thread-resolved").status).toBe(409);
});

const get = (fake: Fake, cookie: string, path: string) =>
  fetch(`${fake.url}/api/items/${path}`, { headers: { cookie } });

test("review fixtures: docs, distinct hashes, rounds, QA runs, payload", () => {
  expect(spec.docs?.map((d) => d.gate)).toEqual(["approved", "pending-review", "missing", "draft"]);
  const hashes = spec.attachments.map((a) => a.hash);
  expect(new Set(hashes).size).toBe(hashes.length);
  expect(spec.attachments.find((a) => a.id === AT.design)?.hash).toBe(hashOf(AT.design));
  expect(spec.review.rounds.map((r) => r.report)).toEqual([AT.review1, null]);
  expect(spec.qa.runs[0].cases.map((c) => c.outcome)).toEqual([
    "pass",
    { fail: "code" },
    "blocked",
    { fail: "env" },
  ]);
  expect(spec.qa.runs[0].cases.filter((c) => c.waiver)).toHaveLength(1);
  expect(spec.notes.map((n) => n.state)).toEqual(["sent", "draft"]);
  expect(oneOff.docs).toBeNull();
  for (const s of ["<script>", "onerror=", 'href="javascript:']) expect(payload).toContain(s);
});

test("rendered and notes per attachment; not-markdown 409; unknown 404", async ({ fake }) => {
  const cookie = await session(fake);
  const r = await (await get(fake, cookie, `${spec.id}/attachments/${AT.design}/rendered`)).json();
  expect(r.lines).toBe(12);
  expect(r.html.match(/<div data-l="\d+-\d+">/g)).toHaveLength(4);
  expect(r.html).toContain("design.md");
  const req = await (
    await get(fake, cookie, `${spec.id}/attachments/${AT.requirements}/rendered`)
  ).json();
  expect(req.html).not.toBe(r.html);
  const n = await (await get(fake, cookie, `${spec.id}/attachments/${AT.design}/notes`)).json();
  expect(n).toMatchObject({ attachment: AT.design, file: "design.md" });
  expect(n.notes.map((x: { number: number }) => x.number)).toEqual([1, 2]);
  const f = await (await get(fake, cookie, `${ONE_OFF}/attachments/${AT.file}/notes`)).json();
  expect(f.notes).toHaveLength(1);
  const p = await (await get(fake, cookie, `${PAYLOAD}/attachments/${AT.review1}/rendered`)).json();
  expect(p.html).toContain(payload);
  for (const leaf of ["rendered", "notes"]) {
    const img = await get(fake, cookie, `${ONE_OFF}/attachments/${AT.image}/${leaf}`);
    expect(img.status).toBe(409);
    expect(await img.json()).toEqual(ruleError("not-markdown"));
    const gone = await get(fake, cookie, `${ONE_OFF}/attachments/at_0000000099/${leaf}`);
    expect(gone.status).toBe(404);
    expect((await gone.json()).kind).toBe("not-found");
  }
});

const command = (fake: Fake, cookie: string, id: string, body: unknown, key?: string) =>
  fetch(`${fake.url}/api/items/${id}/commands`, {
    method: "POST",
    headers: { cookie, "Idempotency-Key": key ?? crypto.randomUUID() },
    body: JSON.stringify(body),
  });

test("approve-doc: gate, hash mismatch after swapDoc, via ui, replay by key", async ({ fake }) => {
  const cookie = await session(fake);
  const approve = (doc: string, hash: string, key?: string) =>
    command(fake, cookie, spec.id, { kind: "approve-doc", doc, hash, via: "ui", quote: null }, key);
  const gate = await approve("requirements", hashOf(AT.requirements));
  expect(gate.status).toBe(409);
  expect(await gate.json()).toEqual(
    ruleError({ "doc-gate-invalid": { doc: "requirements", gate: "approved" } }),
  );
  const fresh = fake.swapDoc("design");
  expect(fresh.hash).not.toBe(hashOf(AT.design));
  const html = await (
    await get(fake, cookie, `${spec.id}/attachments/${fresh.id}/rendered`)
  ).json();
  expect(html.html).toContain("new version");
  const stale = await approve("design", hashOf(AT.design));
  expect(stale.status).toBe(409);
  expect(await stale.json()).toEqual(ruleError({ "doc-hash-mismatch": { doc: "design" } }));
  const ok = await (await approve("design", fresh.hash, "k-approve")).json();
  expect(ok.replayed).toBe(false);
  expect(ok.itemView.docs[1]).toMatchObject({
    gate: "approved",
    current: fresh.id,
    approval: { by: "human", via: "ui", hash: fresh.hash },
  });
  expect(ok.itemView.flags).toEqual([]);
  const again = await approve("design", fresh.hash, "k-approve");
  expect(again.status).toBe(200);
  expect(await again.json()).toEqual({ ...ok, replayed: true });
  expect(fake.commands().map((c) => [c.item, c.body?.kind, c.key])).toContainEqual([
    spec.id,
    "approve-doc",
    "k-approve",
  ]);
});

test("notes: add, edit, delete, request-changes, refusals", async ({ fake }) => {
  const cookie = await session(fake);
  const cmd = async (body: unknown) => {
    const r = await command(fake, cookie, spec.id, body);
    return { status: r.status, body: await r.json() };
  };
  const target = AT.design;
  const bad = await cmd({ kind: "add-note", target, lines: { start: 4, end: 13 }, body: "x" });
  expect(bad).toEqual({ status: 422, body: ruleError("line-range-invalid") });
  const added = await cmd({ kind: "add-note", target, lines: { start: 1, end: 1 }, body: "<b>" });
  const n = added.body.itemView.notes.at(-1);
  expect(n).toMatchObject({ number: 3, state: "draft", bodyHtml: "<p>&#60;b&#62;</p>" });
  const edited = await cmd({ kind: "edit-note", note: n.id, body: "y" });
  expect(edited.body.itemView.notes.at(-1).body).toBe("y");
  const sent = await cmd({ kind: "edit-note", note: "nt_0000000001", body: "z" });
  expect(sent).toEqual({ status: 409, body: ruleError("note-sent") });
  expect((await cmd({ kind: "delete-note", note: n.id })).body.itemView.notes).toHaveLength(2);
  expect((await cmd({ kind: "delete-note", note: n.id })).status).toBe(404);
  const rc = await cmd({ kind: "request-changes", target });
  expect(rc.status).toBe(200);
  expect(rc.body.itemView.notes.map((x: { state: string }) => x.state)).toEqual(["sent", "sent"]);
  expect(rc.body.itemView.docs[1]).toMatchObject({ gate: "changes-requested", changesOn: target });
  expect(rc.body.itemView.submissions).toHaveLength(2);
  expect(await cmd({ kind: "request-changes", target })).toEqual({
    status: 409,
    body: ruleError("no-notes"),
  });
});

test("auto-approve, auto-merge, grant-merge, override needs a reason", async ({ fake }) => {
  const cookie = await session(fake);
  const cmd = async (body: unknown) => (await command(fake, cookie, spec.id, body)).json();
  expect((await cmd({ kind: "set-auto-approve", set: ["tasks"] })).itemView.autoApprove).toEqual([
    "tasks",
  ]);
  const am = async (on: boolean | null) => (await cmd({ kind: "set-auto-merge", on })).itemView;
  expect(await am(true)).toMatchObject({
    autoMerge: true,
    autoMergeSetting: { own: true, default: false },
  });
  expect(await am(null)).toMatchObject({
    autoMerge: false,
    autoMergeSetting: { own: null, default: false },
  });
  fake.setItem({
    ...spec,
    flags: [{ kind: "waiting-human", reason: "merge-permission", raisedAt: 1 }],
  });
  const g = await cmd({ kind: "grant-merge" });
  expect(g).toMatchObject({ item: spec.id, replayed: false, events: [] });
  expect(g.itemView.flags).toEqual([]);
  const empty = await command(fake, cookie, spec.id, { kind: "override", reason: "  " });
  expect(empty.status).toBe(422);
  expect(await empty.json()).toEqual(textRefused("reason", "too-short", 1));
});

test("edit-agent-model and edit-effort check the stored effort like matrix.rs (F1)", async ({
  fake,
}) => {
  const cookie = await session(fake);
  const v = { ...fx.ASSIGN.ready, agent: "codex", model: "gpt-5", effort: "minimal" as const };
  fake.setItem(v);
  const cmd = (body: unknown) => command(fake, cookie, v.id, body);
  const refused: RuleError = {
    preconditions: {
      row: v.type === "spec" ? "T4" : "T5",
      checked: ["agent-set", "model-set"],
      failed: ["model-set"],
      primary: "model-missing",
    },
  };
  const r = await cmd({ kind: "edit-agent-model", agent: "codex", model: "gpt-5-mini" });
  expect(r.status).toBe(409);
  expect(await r.json()).toEqual(ruleError(refused));
  expect((await cmd({ kind: "edit-effort", effort: null })).status).toBe(200);
  const m = await cmd({ kind: "edit-agent-model", agent: "codex", model: "gpt-5-mini" });
  expect((await m.json()).itemView.model).toBe("gpt-5-mini");
  expect((await cmd({ kind: "edit-effort", effort: "low" })).status).toBe(409);
});

test("request-start follows start.rs check_request: status and startRequest branches (F13)", async ({
  fake,
}) => {
  const cookie = await session(fake);
  const start = async (v: ItemView) => {
    fake.setItem(v);
    const r = await command(fake, cookie, v.id, { kind: "request-start" });
    return { status: r.status, body: await r.json() };
  };
  const ok = await start(fx.ASSIGN.ready);
  expect(ok.body.itemView.startRequest).toMatchObject({ restart: false });
  expect(await start(fx.ASSIGN.requested)).toEqual({
    status: 409,
    body: ruleError("assignment-open"),
  });
  const live = await start(fx.ASSIGN.working);
  expect(live.body.itemView.startRequest).toMatchObject({ restart: true });
  const held = { ...fx.ASSIGN.gone, startRequest: { by: "human" as const, at: 0, restart: true } };
  expect((await start(held)).body).toEqual(ruleError("assignment-open"));
  expect((await start({ ...fx.ASSIGN.working, status: "specifying" })).status).toBe(200);
  const review = { ...fx.ASSIGN.gone, status: "code-review" as const };
  expect(await start(review)).toEqual({
    status: 409,
    body: ruleError({
      "invalid-transition": { ty: review.type, from: "code-review", to: to(review) },
    }),
  });
  const draft = itemFor("draft", { id: "it_d1a0000001" });
  expect((await start(draft)).body).toEqual(
    ruleError({ "invalid-transition": { ty: draft.type, from: "draft", to: to(draft) } }),
  );
});
const to = (v: ItemView) => (v.type === "spec" ? "specifying" : "in-progress");

const objectsOf = (x: unknown, out: Record<string, unknown>[] = []) => {
  if (Array.isArray(x)) for (const y of x) objectsOf(y, out);
  else if (x && typeof x === "object") {
    out.push(x as Record<string, unknown>);
    for (const v of Object.values(x)) objectsOf(v, out);
  }
  return out;
};

test("default fixtures carry no api-switch optional field (R9.2)", async ({ fake }) => {
  const cookie = await session(fake);
  const get = async (p: string) => (await fetch(`${fake.url}${p}`, { headers: { cookie } })).json();
  const [board, system, ...views] = [
    await get("/api/board"),
    await get("/api/system"),
    await get("/api/items/item-1"),
    await get(`/api/items/${spec.id}`),
  ];
  const items = [
    ...views,
    fx.spec,
    fx.oneOff,
    fx.payloadSpec,
    fx.merging,
    fx.capped(),
    fx.itemFor("planned"),
    fx.itemOf(boardOf(30).entries[3]),
  ];
  for (const s of [fx.system, fx.systemNullProjects(), system])
    expect(s).not.toHaveProperty("projects");
  for (const e of [...fx.board.entries, ...boardOf(300).entries, ...board.entries])
    expect(e).not.toHaveProperty("moves");
  for (const v of items) {
    for (const k of ["locks", "prUrl", "tampered"]) expect(v).not.toHaveProperty(k);
    for (const k of ["checks", "runUrl"]) expect(v.pr ?? {}).not.toHaveProperty(k);
  }
  const all = objectsOf([items, fx.movesFor("planned", "assignee-required"), fx.withEvents(5)]);
  for (const o of all.filter((o) => "prRef" in o)) expect(o).not.toHaveProperty("assignee");
  for (const o of all.filter((o) => "wonAt" in o))
    for (const k of ["fields", "wonOn", "lostOn"]) expect(o).not.toHaveProperty(k);
  expect(fx.lwwLoss(false)).not.toHaveProperty("fields");
});

test("search: default matches id, title, description; 422 empty or over 200; onSearch", async ({
  fake,
}) => {
  const cookie = await session(fake);
  fake.setItem({ ...fx.item("item-3"), description: "Needle in the DESCRIPTION" });
  const search = (t: string) =>
    fetch(`${fake.url}/api/board/search?text=${encodeURIComponent(t)}`, { headers: { cookie } });
  const ids = async (t: string) => (await (await search(t)).json()).ids;
  expect(await ids("ITEM-2")).toEqual(["item-2"]);
  expect(await ids("fixture item 4")).toEqual(["item-4"]);
  expect(await ids("description")).toEqual(["item-3"]);
  expect(await ids("nothing")).toEqual([]);
  const hits = await (await search("item")).json();
  expect(hits).toEqual({ ids: fx.board.entries.map((e) => e.id), at: expect.any(Number) });
  const empty = await search("");
  expect(empty.status).toBe(422);
  expect(await empty.json()).toEqual({
    kind: "rule",
    detail: { rule: { text: { "too-short": { field: "body", min: 1 } } } },
    message: "rule",
  });
  expect(
    await (await fetch(`${fake.url}/api/board/search`, { headers: { cookie } })).json(),
  ).toEqual(textRefused("body", "too-short", 1));
  expect((await search("x".repeat(200))).status).toBe(200);
  const long = await search("x".repeat(201));
  expect(long.status).toBe(422);
  expect(await long.json()).toEqual(textRefused("body", "too-long", 200));
  const seen: string[] = [];
  fake.onSearch((t) => {
    seen.push(t);
    return t === "gone" ? "destroy" : { status: 200, body: { ids: ["item-9"], at: 1 } };
  });
  expect(await ids("a b&c")).toEqual(["item-9"]);
  await expect(search("gone")).rejects.toThrow();
  expect(seen).toEqual(["a b&c", "gone"]);
  expect(fake.mutations()).toEqual([]);
});

test("seal: default SealChanges (text, binary, truncated, markup); onSeal", async ({ fake }) => {
  const cookie = await session(fake);
  const seal = (id: string) => fetch(`${fake.url}/api/items/${id}/seal`, { headers: { cookie } });
  const v = fx.tamperedItem();
  const res = await seal(v.id);
  expect(res.status).toBe(200);
  const body = await res.json();
  expect(body).toEqual(fx.sealChanges(v.id));
  expect(body.paths.map((p: { path: string }) => p.path)).toEqual(fx.TAMPERED.map((p) => p.path));
  const [text, , binary, markup] = body.paths;
  expect(text.text).toContain(renderPayload);
  expect(binary).toMatchObject({ text: null, sealed: { size: 2048 }, current: { size: 4096 } });
  expect(binary.sealed.oid).toMatch(/^[0-9a-f]{40}$/);
  expect(markup).toMatchObject({ path: renderPayload, truncated: true, current: null });
  const refused = fx.restoreRefusal("seal-source-missing", v.id);
  fake.onSeal((id) => (id === "gone" ? "destroy" : refused));
  const r = await seal(v.id);
  expect(r.status).toBe(409);
  expect(await r.json()).toEqual(refused.body);
  await expect(seal("gone")).rejects.toThrow();
});

test("restore: default clears tampered; onRestore refusals; recorded with key", async ({
  fake,
}) => {
  const cookie = await session(fake);
  const v = fx.tamperedItem();
  fake.setItem(v);
  fake.setBoard({ ...fx.board, entries: [{ ...fx.entry(1), id: v.id, seal: "mismatch" }] });
  const restore = (id: string, key?: string) =>
    fetch(`${fake.url}/api/items/${id}/seal/restore`, {
      method: "POST",
      headers: key ? { cookie, "Idempotency-Key": key } : { cookie },
    });
  const res = await restore(v.id, "r1");
  expect(res.status).toBe(200);
  expect(await res.json()).toEqual({ item: v.id, paths: fx.TAMPERED });
  const after = await (
    await fetch(`${fake.url}/api/items/${v.id}`, { headers: { cookie } })
  ).json();
  expect(after.seal).toBe("match");
  expect(after).not.toHaveProperty("tampered");
  expect(after.flags).toEqual([]);
  const board = await (await fetch(`${fake.url}/api/board`, { headers: { cookie } })).json();
  expect(board.entries[0].seal).toBe("match");

  const answers: fx.RestoreRefusal[] = [
    "human-only",
    { unclean: ["scratch.txt", "notes/a.md"] },
    "not-tampered",
    "seal-source-missing",
  ];
  const seen: string[] = [];
  fake.onRestore((id) => {
    seen.push(id);
    const a = answers.shift();
    return a ? fx.restoreRefusal(a, id) : "destroy";
  });
  const bodies = [];
  for (const _ of [1, 2, 3, 4]) {
    const r = await restore(v.id);
    bodies.push([r.status, await r.json()]);
  }
  expect(bodies).toEqual([
    [
      403,
      {
        kind: "rule",
        detail: { rule: { "human-only": { action: "override" } } },
        message: "only the human may perform Override",
      },
    ],
    [
      409,
      {
        kind: "store",
        detail: { store: { code: "unclean", item: v.id, path: null } },
        message:
          "2 local edit(s) in this item: scratch.txt, notes/a.md. Commit or discard the local edit, or delete it if git ignores it, then restore.",
      },
    ],
    [
      409,
      {
        kind: "store",
        detail: { store: { code: "not-tampered", item: v.id, path: null } },
        message:
          "this item is not tampered (never sealed, or it matches its seal); nothing to restore",
      },
    ],
    [
      409,
      {
        kind: "store",
        detail: { store: { code: "seal-source-missing", item: v.id, path: null } },
        message:
          "the commit that sealed this item is not in the pernix branch history; nothing changed",
      },
    ],
  ]);
  await expect(restore(v.id, "r2")).rejects.toThrow();
  expect(seen).toHaveLength(5);
  const path = `/api/items/${v.id}/seal/restore`;
  expect(fake.mutations().map((m) => [m.path, m.key])).toEqual([
    [path, "r1"],
    [path, null],
    [path, null],
    [path, null],
    [path, null],
    [path, "r2"],
  ]);
});

test("opt-in builders: projects, entry moves, locks, PR links, tampered, lww", () => {
  expect(fx.withProjects().projects).toEqual(fx.PROJECT_ROWS);
  const e = fx.entryWithMoves(fx.entry(1, []), { needsAssignee: true });
  expect(e.moves).toHaveLength(9);
  const allowed = e.moves?.filter((m) => typeof m.verdict === "object" && "allowed" in m.verdict);
  expect(allowed?.length).toBeGreaterThan(0);
  for (const m of allowed ?? [])
    expect(m.verdict).toMatchObject({ allowed: { needs: { assignee: true } } });
  expect(JSON.stringify(fx.entryWithMoves(fx.entry(1)).moves)).not.toContain('"assignee":');
  expect(fx.LOCKS).toContainEqual({ skip: "qa" });
  const pr = fx.withPrLinks();
  expect(pr.prUrl).toBe(fx.PR_URL);
  expect(pr.pr?.runUrl).toBe(fx.RUN_URL);
  expect(pr.pr?.checks?.map((c) => c.state)).toEqual(["pass", "fail", "running"]);
  const t = fx.tamperedItem();
  expect(t).toMatchObject({ status: "done", seal: "mismatch", tampered: fx.TAMPERED });
  expect(fx.lwwLoss()).toMatchObject({
    fields: ["title"],
    wonOn: "mac-7f3a",
    lostOn: "linux-02c1",
  });
  expect(fx.restored("it_1").paths).toEqual(fx.TAMPERED);
});

const readPath = (fake: Fake, id: string, th: string) =>
  `${fake.url}/api/items/${encodeURIComponent(id)}/threads/${encodeURIComponent(th)}/read`;

async function markRead(fake: Fake, cookie: string, id: string, th: string, body: unknown) {
  const res = await fetch(readPath(fake, id, th), {
    method: "POST",
    headers: { cookie, "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  return { status: res.status, body: await res.json() };
}

test("mark-read route: 200, never back, 400 upTo, 404", async ({ fake }) => {
  const cookie = await session(fake);
  const get = async (): Promise<ItemView> =>
    (await fetch(`${fake.url}/api/items/${fx.UNREAD}`, { headers: { cookie } })).json();
  const [t1, t2] = fx.unread.threads;
  const [p1, p2, p3] = t1.posts;
  const unreadOf = (v: ItemView) => [
    v.threads[0].unread,
    ...v.threads[0].posts.map((p) => p.unread),
  ];
  const resolved = {
    ...fx.unread,
    roleAgents: expect.any(Array),
    autoMergeSetting: { own: false, default: false },
    autoApprove: ["test-cases"],
    autoApproveSetting: { own: null, default: true },
  };
  expect(await get()).toEqual(resolved);
  expect(await get()).toEqual(resolved);
  expect(unreadOf(fx.unread)).toEqual([true, false, true, true]);
  const mark = (upTo: string) => ({ item: fx.UNREAD, thread: t1.id, upTo });
  expect(await markRead(fake, cookie, fx.UNREAD, t1.id, { upTo: p2.id })).toEqual({
    status: 200,
    body: mark(p2.id),
  });
  expect(unreadOf(await get())).toEqual([true, false, false, true]);
  expect((await markRead(fake, cookie, fx.UNREAD, t1.id, { upTo: p3.id })).body).toEqual(
    mark(p3.id),
  );
  expect(unreadOf(await get())).toEqual([false, false, false, false]);
  expect((await markRead(fake, cookie, fx.UNREAD, t1.id, { upTo: p1.id })).body).toEqual(
    mark(p3.id),
  );
  expect(unreadOf(await get())).toEqual([false, false, false, false]);
  expect((await get()).threads[1]).toEqual(t2);
  expect(t2.title).toBeNull();
  expect(JSON.stringify(fx.unreadAgent)).not.toContain('"unread"');
  const bad = { kind: "bad-request", detail: { "bad-request": { field: "upTo" } } };
  for (const upTo of [t2.posts[0].id, "po_0000000bad"])
    expect(await markRead(fake, cookie, fx.UNREAD, t1.id, { upTo })).toMatchObject({
      status: 400,
      body: bad,
    });
  for (const [id, th, missing] of [
    [fx.UNREAD, "th_0000000bad", "th_0000000bad"],
    ["it_0000000404", t1.id, "it_0000000404"],
  ])
    expect(await markRead(fake, cookie, id, th, { upTo: p1.id })).toMatchObject({
      status: 404,
      body: { kind: "not-found", detail: { "not-found": { id: missing } } },
    });
  expect(fake.markReads().map((m) => m.upTo)).toEqual([
    p2.id,
    p3.id,
    p1.id,
    t2.posts[0].id,
    "po_0000000bad",
    p1.id,
    p1.id,
  ]);
  expect(fake.markReads()[0]).toEqual({ item: fx.UNREAD, thread: t1.id, upTo: p2.id });
  fake.onMarkRead(() => ({ status: 503, body: { kind: "unavailable" } }));
  expect((await markRead(fake, cookie, fx.UNREAD, t1.id, { upTo: p1.id })).status).toBe(503);
  fake.onMarkRead(() => "destroy");
  await expect(
    fetch(readPath(fake, fx.UNREAD, t1.id), { method: "POST", headers: { cookie } }),
  ).rejects.toThrow();
});

test("mark-read empty or unparsable body is 400 body, as the daemon", async ({ fake }) => {
  const cookie = await session(fake);
  const th = fx.unread.threads[0].id;
  for (const body of [undefined, "", "{", "null", "not json"]) {
    const res = await fetch(readPath(fake, fx.UNREAD, th), {
      method: "POST",
      headers: { cookie, "Content-Type": "application/json" },
      body,
    });
    expect([res.status, await res.json()]).toMatchObject([
      400,
      { kind: "bad-request", detail: { "bad-request": { field: "body" } } },
    ]);
  }
});

test("mark-read repeat same upTo and raced older upTo return the current mark", async ({
  fake,
}) => {
  const cookie = await session(fake);
  const t = fx.unread.threads[0];
  const [, p2, p3] = t.posts.map((p) => p.id);
  const upTo = async (b: unknown) => (await markRead(fake, cookie, fx.UNREAD, t.id, b)).body.upTo;
  expect(await upTo({ upTo: p3 })).toBe(p3);
  expect(await upTo({ upTo: p3 })).toBe(p3);
  expect(await upTo({ upTo: p2 })).toBe(p3);
  expect(await Promise.all([upTo({ upTo: p2 }), upTo({ upTo: p3 })])).toEqual([p3, p3]);
  expect(await upTo({})).toBe(p3);
});

test("api-gaps-2 fixtures: findings, cap, caseReviews, skips, MIX and BREAKS docs", async ({
  fake,
}) => {
  const cookie = await session(fake);
  expect(fx.reviewed.review.rounds.map((r) => r.findings)).toEqual([3, 1, null]);
  expect([fx.reviewed.review.cap, fx.reviewed.qa.cap]).toEqual([3, 3]);
  const qa = fx.caseReviewed.qa;
  expect([qa.phase, qa.caseReviews?.length]).toEqual(["cases", 6]);
  expect(qa.caseReviews?.filter((c) => c.verdict === "changes-requested")).toEqual([
    { case: expect.any(String), verdict: "changes-requested", note: expect.any(String) },
  ]);
  const skipped = fx.skipsBoard.entries.filter((e) => e.skips?.length);
  expect(skipped.length).toBeGreaterThan(0);
  const qaMove = skipped[0].moves?.find((m) => m.to === "qa")?.verdict;
  expect(qaMove).toEqual({
    rejected: {
      error: { "invalid-transition": { ty: "task", from: "planned", to: "qa" } },
      needs: expect.any(Object),
    },
  });
  expect(skipped[0].skips).toEqual(["code-review"]);
  for (const a of fx.lines.attachments) {
    const r = await fetch(`${fake.url}/api/items/${fx.LINES}/attachments/${a.id}/rendered`, {
      headers: { cookie },
    });
    expect(await r.json()).toEqual(fx.renderedOf[`${fx.LINES}/${a.id}`]);
  }
  expect(fx.renderedOf[`${fx.LINES}/${fx.lines.attachments[0].id}`].html).toBe(MIX_LINES);
  const big = mixDoc(1);
  expect(big.html.length).toBeGreaterThanOrEqual(1 << 20);
  expect(
    big.html.endsWith(
      `<span data-sl="${big.lines}-${big.lines}">code</span>\n</code></pre>\n</div>\n`,
    ),
  ).toBe(true);
});

test("auto-approve default: GET, PUT sets it and unset Spec views resolve against it, bad body 400", async ({
  fake,
}) => {
  const cookie = await session(fake);
  const path = `${fake.url}/api/settings/auto-approve`;
  const put = (body: string) =>
    fetch(path, {
      method: "PUT",
      headers: { ...keyed(cookie), "content-type": "application/json" },
      body,
    });
  expect(await (await fetch(path, { headers: { cookie } })).json()).toEqual(fx.autoApproveDefault);
  fake.setItem({ ...spec, autoApproveSetting: { own: null, default: true } });
  const before = (await (await get(fake, cookie, spec.id)).json()) as ItemView;
  expect(before).toMatchObject({
    autoApprove: ["requirements", "design", "test-cases", "tasks"],
    autoApproveSetting: { own: null, default: true },
  });
  const set = await put(JSON.stringify({ on: false }));
  expect(set.status).toBe(200);
  expect(await set.json()).toMatchObject({ on: false, changedBy: "ui" });
  const v = (await (await get(fake, cookie, spec.id)).json()) as ItemView;
  expect(v).toMatchObject({ autoApprove: [], autoApproveSetting: { own: null, default: false } });
  const oneOff = (await (await get(fake, cookie, fx.ONE_OFF)).json()) as ItemView;
  expect(oneOff.autoApproveSetting).toMatchObject({ default: false });
  const bad = await put(JSON.stringify({ on: "yes" }));
  expect(bad.status).toBe(400);
  expect(await bad.json()).toMatchObject({ detail: { "bad-request": { field: "on" } } });
  fake.onAutoApproveDefault(() => fx.autoApproveHumanOnly);
  const refused = await put(JSON.stringify({ on: true }));
  expect(refused.status).toBe(403);
  expect(await refused.json()).toEqual(fx.autoApproveHumanOnly.body);
});

test("auto-merge default: GET, PUT sets it and Spec and Task views resolve against it, bad body 400", async ({
  fake,
}) => {
  const cookie = await session(fake);
  const path = `${fake.url}/api/settings/auto-merge`;
  const put = (body: string) =>
    fetch(path, {
      method: "PUT",
      headers: { ...keyed(cookie), "content-type": "application/json" },
      body,
    });
  expect(await (await fetch(path, { headers: { cookie } })).json()).toEqual(fx.autoMergeDefault);
  const set = await put(JSON.stringify({ on: true }));
  expect(set.status).toBe(200);
  expect(await set.json()).toMatchObject({ on: true, changedBy: "ui" });
  const v = (await (await get(fake, cookie, spec.id)).json()) as ItemView;
  expect(v).toMatchObject({ autoMerge: true, autoMergeSetting: { own: null, default: true } });
  const oneOff = (await (await get(fake, cookie, fx.ONE_OFF)).json()) as ItemView;
  expect(oneOff).toMatchObject({
    autoMerge: false,
    autoMergeSetting: { own: false, default: true },
  });
  const bad = await put(JSON.stringify({ on: "yes" }));
  expect(bad.status).toBe(400);
  expect(await bad.json()).toMatchObject({ detail: { "bad-request": { field: "on" } } });
  fake.onAutoMergeDefault(() => fx.autoMergeHumanOnly);
  const refused = await put(JSON.stringify({ on: false }));
  expect(refused.status).toBe(403);
  expect(await refused.json()).toEqual(fx.autoMergeHumanOnly.body);
});

const projectApi = (fake: Fake, cookie: string, name = fx.projectRow.name) => {
  const q = `project=${encodeURIComponent(name)}`;
  return {
    view: async () => (await fetch(`${fake.url}/api/project?${q}`, { headers: { cookie } })).json(),
    history: (extra = "") =>
      fetch(`${fake.url}/api/project/history?${q}${extra}`, { headers: { cookie } }),
    command: (body: unknown, key: string = crypto.randomUUID()) =>
      fetch(`${fake.url}/api/project/commands?${q}`, {
        method: "POST",
        headers: { cookie, "Idempotency-Key": key },
        body: JSON.stringify(body),
      }),
  };
};

test("project read: key shape, unknown key, history paging", async ({ fake }) => {
  const cookie = await session(fake);
  const shape = await fetch(`${fake.url}/api/project?project=Beta%20Project`, {
    headers: { cookie },
  });
  expect(shape.status).toBe(400);
  expect(await shape.json()).toMatchObject({ detail: { "bad-request": { field: "project" } } });
  expect(await projectApi(fake, cookie).view()).toEqual(fx.projectView());
  expect(fx.projectView().project).toBe(fx.projectRow.name);
  expect((await projectApi(fake, cookie, fx.projectRow.key).history()).status).toBe(404);
  expect(fx.projectRow.key).not.toBe(fx.projectRow.name);
  fake.setProject("pk", fx.projectView({ project: "pk" }), fx.projectEvents(5));
  const p = projectApi(fake, cookie, "pk");
  expect(await p.view()).toEqual(fx.projectView({ project: "pk" }));
  const ids = (r: unknown) => (r as { id: string }[]).map((e) => e.id);
  const all = ids(fx.projectEvents(5));
  expect(ids(await (await p.history()).json())).toEqual(all);
  const first = ids(await (await p.history("&limit=2")).json());
  expect(first).toEqual(all.slice(0, 2));
  const second = ids(await (await p.history(`&limit=2&before=${first[1]}`)).json());
  expect(second).toEqual(all.slice(2, 4));
  expect(ids(await (await p.history(`&limit=2&before=${all[4]}`)).json())).toEqual([]);
  expect((await p.history("&limit=201")).status).toBe(400);
  expect((await p.history("&before=pe_0000000000")).status).toBe(400);
});

test("project commands: stale, resolves, idempotent retry, not-found, overrides", async ({
  fake,
}) => {
  const cookie = await session(fake);
  fake.setProject("pk", fx.projectView({ project: "pk" }));
  const p = projectApi(fake, cookie, "pk");
  const noKey = await fetch(`${fake.url}/api/project/commands?project=pk`, {
    method: "POST",
    headers: { cookie },
    body: "{}",
  });
  expect(noKey.status).toBe(400);
  const stale = await p.command({ kind: "save-charter", base: null, text: "x" });
  expect(stale.status).toBe(409);
  expect(await stale.json()).toMatchObject({
    kind: "store",
    detail: { store: { code: "stale-charter" } },
  });
  const base = fx.charterView().rev;
  const res = await p.command({
    kind: "save-charter",
    base,
    text: "x",
    resolves: ["pe_c999999999"],
  });
  expect(res.status).toBe(400);
  expect(await res.json()).toMatchObject({ detail: { "bad-request": { field: "resolves" } } });
  const body = { kind: "save-charter", base, text: "Second" };
  const once = await (await p.command(body, "k1")).json();
  expect(once).toMatchObject({ held: 2, repos: 2, summary: "Saved in both repos of the project." });
  expect(await (await p.command(body, "k1")).json()).toEqual(once);
  expect((await p.command({ ...body, text: "Other" }, "k1")).status).toBe(409);
  expect(await p.view()).toMatchObject({ charter: { rev: once.id, version: 2, text: "Second" } });
  const ruling = fx.rulingView().id;
  expect((await p.command({ kind: "retire-ruling", id: ruling })).status).toBe(200);
  expect((await p.view()).rulings).toEqual([]);
  const gone = await p.command({ kind: "retire-ruling", id: ruling });
  expect(gone.status).toBe(404);
  expect(await gone.json()).toMatchObject({ detail: { "not-found": { id: "ruling" } } });
  const missingCtx = await p.command({ kind: "remove-context", id: "pe_b999999999" });
  expect(await missingCtx.json()).toMatchObject({ detail: { "not-found": { id: "context" } } });
  await p.command({ kind: "add-ruling", quote: "Keep it small" });
  await p.command({ kind: "add-context", link: "https://example.com", why: "Ref" });
  await p.command({ kind: "remove-context", id: fx.contextView().id });
  const v = await p.view();
  expect(v.rulings.map((r: { quote: string }) => r.quote)).toEqual(["Keep it small"]);
  expect(v.context.map((c: { why: string }) => c.why)).toEqual(["Ref"]);
  const kinds = (await (await p.history()).json()).map((e: { kind: string }) => e.kind);
  expect(kinds).toEqual([
    "context-removed",
    "context-added",
    "ruling-added",
    "ruling-retired",
    "charter-saved",
  ]);
  fake.onProjectCommand(() => ({
    status: 403,
    body: ruleError({ "human-only": { action: "edit-charter" } }),
  }));
  expect((await p.command(body, "k1")).status).toBe(403);
  fake.onProjectCommand(() => undefined);
});

test("project conflicts: case A, case B, emitProject frame, history keeps losing texts", async ({
  fake,
}) => {
  const cookie = await session(fake);
  const v1 = fx.charterView();
  fake.setProject("pk", fx.projectView({ project: "pk" }), [
    { id: v1.rev, kind: "charter-saved", by: v1.by, at: v1.at, charter: v1 },
  ]);
  const s = await stream(fake, cookie);
  await s.frames(1);
  const p = projectApi(fake, cookie, "pk");
  const a = fx.charterView(2, { text: "From sync A" });
  fake.addConflict("pk", a);
  expect(await s.frames(1)).toEqual(['event: project\ndata: {"project":"pk"}']);
  expect(await p.view()).toMatchObject({ charter: a, conflicts: [v1] });
  const b = fx.charterView(1, { rev: "pe_c000000000", text: "From sync B" });
  fake.addConflict("pk", b);
  expect(await s.frames(1)).toEqual(['event: project\ndata: {"project":"pk"}']);
  expect(await p.view()).toMatchObject({ charter: a, conflicts: [v1, b] });
  const merge = { kind: "save-charter", base: a.rev, text: "Merged", resolves: [v1.rev, b.rev] };
  const res = await p.command(merge, "m1");
  expect(res.status).toBe(200);
  expect(await p.view()).toMatchObject({ charter: { version: 3, text: "Merged" }, conflicts: [] });
  const texts = (await (await p.history()).json()).map(
    (e: { charter?: { text: string } }) => e.charter?.text,
  );
  expect(texts).toEqual(["Merged", "From sync B", "From sync A", "Charter version 1"]);
  // One frame per accepted write; replay, refusal and override emit none.
  expect((await p.command(merge, "m1")).status).toBe(200);
  expect((await p.command({ ...merge, resolves: [] })).status).toBe(409);
  fake.onProjectCommand(() => ({
    status: 403,
    body: ruleError({ "human-only": { action: "edit-charter" } }),
  }));
  await p.command({ kind: "add-ruling", quote: "x" });
  fake.onProjectCommand(() => undefined);
  fake.emitProject("marker");
  expect(await s.frames(2)).toEqual([
    'event: project\ndata: {"project":"pk"}',
    'event: project\ndata: {"project":"marker"}',
  ]);
  s.close();
});
