import { readFileSync } from "node:fs";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import type { Error as ApiError, Applied, CommandKind, EventView, ItemView, Staged } from "../api";
import type { Result } from "../client/http";

const f = vi.hoisted(() => ({
  uploads: [] as { id: string; media: string; key: string }[],
  commands: [] as { id: string; body: CommandKind; key: string }[],
  reply: null as unknown as Result<unknown>,
  /** Command reply when it differs from the upload's. */
  cmd: undefined as Result<unknown> | undefined,
  online: true,
  gate: undefined as Promise<void> | undefined,
  effects: [] as (() => (() => void) | undefined)[],
  bitmap: { width: 320, height: 160, close: vi.fn() },
}));

vi.stubGlobal("createImageBitmap", async () => f.bitmap);

vi.mock("preact/hooks", async (orig) => ({
  ...(await orig<typeof import("preact/hooks")>()),
  useEffect: (fn: () => (() => void) | undefined) => void f.effects.push(fn),
}));

vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: f.online }),
}));

vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: async (id: string, body: CommandKind, key: string) => {
    f.commands.push({ id, body, key });
    return f.cmd ?? f.reply;
  },
}));

vi.mock("../client/attachments", async (orig) => ({
  ...(await orig<typeof import("../client/attachments")>()),
  upload: async (id: string, _b: Blob, media: string, key: string) => {
    f.uploads.push({ id, media, key });
    await f.gate;
    return f.reply;
  },
}));

const {
  addFile,
  addFiles,
  addImage,
  addImages,
  FileRows,
  ImageRows,
  start,
  toNew,
  UploadRow,
  Uploads,
} = await import("./upload");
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
  f.gate = undefined;
  f.effects = [];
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
    expect(u.error?.map((x) => (typeof x === "string" ? x : x.id)).join("")).toBe(text);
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

describe("rows of an unmounted owner (R8)", () => {
  test("an image that settles after ImageRows unmounts does not come back", async () => {
    let finish = () => {};
    f.gate = new Promise<void>((r) => {
      finish = r;
    });
    f.reply = { ok: true, status: 200, value: staged };
    f.cmd = apiFail(422, { "bad-request": { field: "name" } }, "bad name");
    const p = addImage({
      item: "I-7",
      spot: { at: 0 },
      api: { current: { insertAt: vi.fn() } },
      file: file(),
      id: "u7",
      key: "k7",
      state: "uploading",
    });
    expect(renderToString(<ImageRows item="I-7" />)).toContain("shot.png");
    // ImageRows' own cleanup (store, busy, cleanup); its thumbnail's effect comes after it.
    const unmount = f.effects[2]?.();
    unmount?.();
    finish();
    await p;
    expect(renderToString(<ImageRows item="I-7" />)).toBe("");
  });
});

describe("in-flight description images (F2)", () => {
  const ev = { detail: { op: { "attachment-added": "at_9" } } } as unknown as EventView;
  const added: Result<unknown> = {
    ok: true,
    status: 200,
    value: { item: "I-8", replayed: false, events: [ev], itemView: null } as Applied,
  };
  test("busy until the add lands, never inserted after the owner unmounts", async () => {
    let finish = () => {};
    f.gate = new Promise<void>((r) => {
      finish = r;
    });
    f.reply = { ok: true, status: 200, value: staged };
    let land = () => {};
    // The mocked command awaits this, holding the add in flight.
    f.cmd = new Promise((r) => {
      land = () => r(added);
    }) as never;
    const insertAt = vi.fn();
    const busy = vi.fn();
    const p = addImage({
      item: "I-8",
      spot: { at: 0 },
      api: { current: { insertAt } },
      file: file(),
      id: "u8",
      key: "k8",
      state: "uploading",
    });
    renderToString(<ImageRows item="I-8" onBusy={busy} />);
    for (const fx of f.effects.splice(0)) fx();
    expect(busy).toHaveBeenLastCalledWith(true);
    finish();
    await vi.waitFor(() => expect(f.commands).toHaveLength(1));
    // Staged but not yet added: still in flight.
    renderToString(<ImageRows item="I-8" onBusy={busy} />);
    const unmount = f.effects[2]?.();
    unmount?.();
    land();
    await p;
    expect(insertAt).not.toHaveBeenCalled();
  });

  test("done once inserted", async () => {
    f.reply = { ok: true, status: 200, value: staged };
    f.cmd = added;
    const insertAt = vi.fn();
    const busy = vi.fn();
    await addImage({
      item: "I-9",
      spot: { at: 0 },
      api: { current: { insertAt } },
      file: file(),
      id: "u9",
      key: "k9",
      state: "uploading",
    });
    expect(insertAt).toHaveBeenCalledOnce();
    renderToString(<ImageRows item="I-9" onBusy={busy} />);
    for (const fx of f.effects.splice(0)) fx();
    expect(busy).toHaveBeenLastCalledWith(false);
  });
});

describe("addFiles / FileRows (R7.3)", () => {
  const ev = { detail: { op: { "attachment-added": "at_9" } } } as unknown as EventView;
  const view = { id: "I-5" } as ItemView;
  const added: Result<unknown> = {
    ok: true,
    status: 200,
    value: { item: "I-5", replayed: false, events: [ev], itemView: view } as Applied,
  };
  const cards = (item = "I-5") => renderToString(<FileRows item={item} />);

  test("added: row leaves and set gets itemView + events; one add key per file", async () => {
    f.reply = { ok: true, status: 200, value: staged };
    f.cmd = added;
    const set = vi.fn();
    addFiles("I-5", [file("a.md"), file("b.png")], set);
    await vi.waitFor(() => expect(set).toHaveBeenCalledTimes(2));
    expect(set).toHaveBeenCalledWith(view, [ev]);
    expect(new Set(f.commands.map((c) => c.key)).size).toBe(2);
    expect(cards()).toBe("");
  });

  test("refused: failed row in the card only; Retry reuses upload id and add key", async () => {
    f.reply = { ok: true, status: 200, value: staged };
    f.cmd = apiFail(422, { "bad-request": { field: "name" } }, "bad name");
    const set = vi.fn();
    const row = {
      item: "I-6",
      file: file(),
      id: "u6",
      key: "k6",
      state: "uploading" as const,
      set,
    };
    await addImage(row);
    expect(cards("I-6")).toMatch(/role="alert"[^>]*>bad name/);
    expect(renderToString(<ImageRows item="I-6" />)).toBe("");
    f.cmd = added;
    await addImage(row);
    expect(f.uploads.map((u) => u.key)).toEqual(["u6", "u6"]);
    expect(f.commands.map((c) => c.key)).toEqual(["k6", "k6"]);
    expect(set).toHaveBeenCalledWith(view, [ev]);
    expect(cards("I-6")).toBe("");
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
    const html = row({ id: "k", file: file(), state: "failed", error: ["boom"] });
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

describe("Uploads: image thumbnails", () => {
  const list = (l: (Upload & { at?: string })[], item?: string) =>
    renderToString(<Uploads list={l} item={item} onRetry={() => {}} onRemove={() => {}} />);
  const done = { id: "a", file: file(), state: "done" as const, staged };

  test("an image is a thumbnail named on hover and for screen readers; other files keep name + size", () => {
    const md = new File(["a\n"], "plan.md", { type: "text/markdown" });
    const html = list([
      { id: "a", file: file(), state: "failed", error: ["boom"] },
      { id: "b", file: md, state: "done", staged },
    ]);
    expect(html).toContain('<div class="px-upload px-upload--thumb" title="shot.png"><canvas');
    expect(html).toContain('<span class="px-sr-only">shot.png</span>');
    expect(html).not.toContain("2 KB");
    expect(html).toMatch(/Retry.*Remove.*role="alert"[^>]*>boom/);
    expect(html).toMatch(/plan\.md<\/span><span>2 B/);
  });

  test("a thumbnail opens the image view only once its image is on the item", () => {
    const opens = (u: Upload & { at?: string }, item?: string) =>
      list([u], item).includes("px-upload__open");
    expect(opens({ ...done, at: "at_1" }, "I-1")).toBe(true);
    expect(opens(done, "I-1")).toBe(false);
    expect(opens({ ...done, at: "at_1", state: "uploading" }, "I-1")).toBe(false);
  });

  test("the bitmap is closed, also when the field closes before it decodes", async () => {
    f.bitmap.close.mockClear();
    list([done]);
    f.effects.splice(0)[0]()?.();
    await vi.waitFor(() => expect(f.bitmap.close).toHaveBeenCalledOnce());
  });
});

describe("offline and read-only rows (R9.3, DS12)", () => {
  const failed = {
    item: "I-8",
    file: file(),
    id: "u8",
    key: "k8",
    state: "uploading" as const,
  };
  const refuse = async () => {
    f.reply = { ok: true, status: 200, value: staged };
    f.cmd = apiFail(422, { "bad-request": { field: "name" } }, "bad name");
    await addImage(failed);
    await addImage({ ...failed, id: "u9", api: { current: undefined }, spot: { at: 0 } });
  };
  const buttons = (html: string) => html.match(/<button[^>]*>(Retry|Remove)/g) ?? [];

  test("offline: Retry and Remove disabled, described by Reconnect to send.", async () => {
    await refuse();
    f.online = false;
    const card = renderToString(<FileRows item="I-8" off="hint" />);
    const img = renderToString(<ImageRows item="I-8" />);
    f.online = true;
    expect(buttons(card)).toHaveLength(2);
    for (const b of buttons(card)) expect(b).toMatch(/disabled[^>]*aria-describedby="hint"/);
    expect(buttons(img)).toHaveLength(2);
    const id = img.match(/aria-describedby="([^"]+)"/)?.[1];
    for (const b of buttons(img)) expect(b).toMatch(/disabled/);
    expect(img).toMatch(new RegExp(`id="${id}"[^>]*>Reconnect to send.`));
  });

  test("online: enabled, no hint", async () => {
    await refuse();
    const img = renderToString(<ImageRows item="I-8" />);
    expect(buttons(img).join("")).not.toContain("disabled");
    expect(img).not.toContain("Reconnect to send.");
  });

  test("read-only: Retry and Remove hidden, the row stays", async () => {
    await refuse();
    const card = renderToString(<FileRows item="I-8" ro />);
    expect(card).toContain("bad name");
    expect(buttons(card)).toEqual([]);
  });
});

test("no client type or size checks, no unsafe sinks (R6.6, D13)", () => {
  for (const name of ["upload.tsx", "ImageView.tsx"]) {
    const src = readFileSync(new URL(name, import.meta.url), "utf8");
    expect(src).not.toMatch(/\.size\s*>|\.type\s*===/);
    expect(src).not.toMatch(/innerHTML|iframe|<object|<embed|data:|blob:|createObjectURL/);
  }
});
