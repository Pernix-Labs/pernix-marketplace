import { event } from "./fake/fixtures";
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
    expect(res.headers()["content-security-policy"]).toBe("default-src 'self'");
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
  expect(h["content-security-policy"]).toBe("default-src 'self'");
  expect(h["x-content-type-options"]).toBe("nosniff");
  expect(h["referrer-policy"]).toBe("no-referrer");
  expect(h["x-frame-options"]).toBe("DENY");
});

test("token exchange sets cookie once; reused token is link-invalid", async ({ fake, request }) => {
  const token = fake.issueToken();
  const ok = await request.post("/api/session", { data: { token } });
  expect(ok.status()).toBe(204);
  expect(ok.headers()["set-cookie"]).toMatch(
    /^pernix_session=[0-9a-f]+; HttpOnly; SameSite=Strict; Path=\/$/,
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
  expect(errors.join("\n")).not.toContain("401");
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
