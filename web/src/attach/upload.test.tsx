import { readFileSync } from "node:fs";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import type { Error as ApiError, Applied, CommandKind, EventView, Staged } from "../api";
import type { Result } from "../client/http";

const f = vi.hoisted(() => ({
  uploads: [] as { id: string; media: string; key: string }[],
  commands: [] as { id: string; body: CommandKind; key: string }[],
  reply: null as unknown as Result<unknown>,
  /** Command reply when it differs from the upload's. */
  cmd: undefined as Result<unknown> | undefined,
}));

vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  upload: async (id: string, _b: Blob, media: string, key: string) => {
    f.uploads.push({ id, media, key });
    return f.reply;
  },
  command: async (id: string, body: CommandKind, key: string) => {
    f.commands.push({ id, body, key });
    return f.cmd ?? f.reply;
  },
}));

const { addFile, addImage, addImages, ImageRows, start, toNew, UploadRow } = await import(
  "./upload"
);
type Upload = import("./upload").Upload;

const staged: Staged = { hash: "h1", size: 2048, lines: null, media: "png" };
const file = (name = "shot.png", size = 2048) =>
  new File([new Uint8Array(size)], name, { type: "image/png" });
const apiFail = (status: number, detail: object, message = "msg"): Result<unknown> => ({
  ok: false,
  fail: { type: "api", status, error: { kind: "rule", detail, message } as ApiError },
});

beforeEach(() => {
  f.uploads = [];
  f.commands = [];
  f.cmd = undefined;
});

describe("start", () => {
  test("200 -> uploading then done with staged", async () => {
    f.reply = { ok: true, status: 200, value: staged };
    const seen: Upload[] = [];
    const u = await start("I-1", file(), (x) => seen.push(x));
    expect(seen.map((x) => x.state)).toEqual(["uploading", "done"]);
    expect(u.staged).toEqual(staged);
    expect(f.uploads).toEqual([{ id: "I-1", media: "image/png", key: u.id }]);
  });

  test.each([
    [apiFail(413, { "too-large": { limit: 1048576 } }), "2 KB · limit is 1 MB"],
    [
      apiFail(422, { rule: { "attachment-too-large": { limit: 1024 } } }),
      "The file is over 1024 bytes.",
    ],
    [apiFail(422, { rule: { "body-too-large": { limit: 512 } } }), "The text is over 512 bytes."],
    [apiFail(400, { "bad-request": { field: "media" } }, "unsupported media"), "unsupported media"],
    [{ ok: false, fail: { type: "network" } } as Result<unknown>, "Couldn't upload."],
  ])("failure -> failed with daemon text %#", async (reply, text) => {
    f.reply = reply;
    const u = await start("I-1", file(), () => {});
    expect(u.state).toBe("failed");
    expect(u.error).toBe(text);
  });

  test("image-rejected uses ruleText", async () => {
    f.reply = apiFail(422, { rule: { "image-rejected": { reason: "media-type" } } });
    const u = await start("I-1", file(), () => {});
    expect(u.error).toBeTruthy();
    expect(u.error).not.toBe("msg");
  });

  test("Retry reuses the key", async () => {
    f.reply = { ok: false, fail: { type: "network" } };
    const a = await start("I-1", file(), () => {});
    f.reply = { ok: true, status: 200, value: staged };
    const b = await start("I-1", a.file, () => {}, a.id);
    expect(b.state).toBe("done");
    expect(f.uploads[0].key).toBe(f.uploads[1].key);
  });
});

test.each([
  ["shot.png", staged, "shot.png"],
  ["", staged, "pasted-image.png"],
  ["", { ...staged, media: "jpeg" }, "pasted-image.jpeg"],
] as const)("toNew name %s", (name, s, out) => {
  const n = toNew({ id: "k", file: file(name), state: "done", staged: s });
  expect(n).toEqual({ name: out, media: s.media, size: 2048, hash: "h1", lines: null });
});

test("addFile sends add-attachment and reads the id from the event", async () => {
  const ev = { detail: { op: { "attachment-added": "at_9" } } } as unknown as EventView;
  const value: Applied = { item: "I-1", replayed: false, events: [ev], itemView: null };
  f.reply = { ok: true, status: 200, value };
  const r = await addFile("I-1", { id: "k", file: file(), state: "done", staged }, "key1");
  expect(r.id).toBe("at_9");
  expect(f.commands[0]).toMatchObject({
    id: "I-1",
    key: "key1",
    body: { kind: "add-attachment", name: "shot.png" },
  });
});

describe("addImages / ImageRows (R8)", () => {
  const ev = { detail: { op: { "attachment-added": "at_9" } } } as unknown as EventView;
  const added: Result<unknown> = {
    ok: true,
    status: 200,
    value: { item: "I-1", replayed: false, events: [ev], itemView: null } as Applied,
  };
  const rows = (item = "I-1") => renderToString(<ImageRows item={item} />);
  const setup = (cmd: Result<unknown>) => {
    f.reply = { ok: true, status: 200, value: staged };
    f.cmd = cmd;
    const insertAt = vi.fn();
    return { insertAt, spot: { at: 2 }, api: { current: { insertAt } } };
  };

  test("added: inserts markdown at the spot; one add key per file, not the upload's", async () => {
    const { insertAt, spot, api } = setup(added);
    addImages("I-2", [file(), file("b.png")], spot, api);
    await vi.waitFor(() => expect(insertAt).toHaveBeenCalledTimes(2));
    expect(insertAt).toHaveBeenCalledWith("![shot.png](at_9)", spot);
    const keys = f.commands.map((c) => c.key);
    expect(new Set([...keys, ...f.uploads.map((u) => u.key)]).size).toBe(4);
    expect(rows("I-2")).not.toContain('role="alert"');
  });

  test("add refused: failed row with the daemon text, nothing inserted; Retry reuses the add key", async () => {
    const { insertAt, spot, api } = setup(
      apiFail(422, { "bad-request": { field: "name" } }, "bad name"),
    );
    const row = {
      item: "I-1",
      spot,
      api,
      file: file(),
      id: "u1",
      key: "k1",
      state: "uploading" as const,
    };
    await addImage(row);
    expect(insertAt).not.toHaveBeenCalled();
    const html = rows();
    expect(html).toMatch(/role="alert"[^>]*>bad name/);
    expect(html).toContain("Images are added to the item when they upload.");
    expect(rows("I-other")).toBe("");
    f.cmd = added;
    await addImage(row); // what Retry does with the stored row
    expect(f.uploads.map((u) => u.key)).toEqual(["u1", "u1"]);
    expect(f.commands.map((c) => c.key)).toEqual(["k1", "k1"]);
    expect(insertAt).toHaveBeenCalledWith("![shot.png](at_9)", spot);
  });
});

describe("UploadRow", () => {
  const row = (u: Upload) =>
    renderToString(<UploadRow u={u} onRetry={() => {}} onRemove={() => {}} />);
  test("uploading shows progressbar and size", () => {
    const html = row({ id: "k", file: file(), state: "uploading" });
    expect(html).toContain('role="progressbar"');
    expect(html).toContain("Uploading · 2 KB");
    expect(html).not.toContain("Remove");
  });
  test("failed shows alert, Retry, Remove", () => {
    const html = row({ id: "k", file: file(), state: "failed", error: "boom" });
    expect(html).toMatch(/role="alert"[^>]*>boom/);
    expect(html).toContain("Retry");
    expect(html).toContain("Remove");
  });
  test("done shows Remove only", () => {
    const html = row({ id: "k", file: file(), state: "done", staged });
    expect(html).toContain("Remove");
    expect(html).not.toContain("Retry");
    expect(html).not.toContain("progressbar");
  });
});

test("no client type or size checks, no unsafe sinks (R6.6, D13)", () => {
  for (const name of ["upload.tsx", "ImageView.tsx"]) {
    const src = readFileSync(new URL(name, import.meta.url), "utf8");
    expect(src).not.toMatch(/\.size\s*>|\.type\s*===/);
    expect(src).not.toMatch(/innerHTML|iframe|<object|<embed|data:|blob:|createObjectURL/);
  }
});
