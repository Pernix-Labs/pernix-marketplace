import { readFileSync } from "node:fs";
import { renderToString } from "preact-render-to-string";
import { describe, expect, test, vi } from "vitest";
import { attachment, item, post, thread } from "../../e2e/fake/fixtures";
import type { ItemView } from "../api";

const f = vi.hoisted(() => ({ online: true }));
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: f.online }),
}));
vi.mock("../ui/media", () => ({ useMobile: () => false, isMac: () => false }));

const { AttachmentsCard } = await import("./AttachmentsCard");

globalThis.DOMParser = class {
  parseFromString(html: string) {
    return { body: { textContent: html.replace(/<[^>]*>/g, "") } };
  }
} as unknown as typeof DOMParser;

const ID = "it_0123456789";
const v = (o: Partial<ItemView> = {}): ItemView => ({ ...item(ID), writable: true, ...o });
const html = (view: ItemView) =>
  renderToString(<AttachmentsCard view={view} set={vi.fn()} fresh={vi.fn(async () => null)} />);

const md = attachment({ id: "at_md", name: "notes.md", size: 4096, at: 1000 });
const png = attachment({
  id: "at_png",
  name: "shot.png",
  media: "png",
  size: 2048,
  at: 2000,
  origin: { post: { thread: "th_1", post: "po_1" } },
});

describe("AttachmentsCard", () => {
  test("rows newest first with size, author and count", () => {
    const out = html(v({ attachments: [md, png] }));
    expect(out).toContain("Attachments");
    expect(out).toContain("2 files");
    expect(out.indexOf("shot.png")).toBeLessThan(out.indexOf("notes.md"));
    expect(out).toContain("4 KB");
    expect(out).toContain("2 KB");
    expect(out).toContain("you");
  });

  test("origin links to the thread by its title", () => {
    const t = thread({ id: "th_1", posts: [post({ bodyHtml: "<p>Watch cursor</p>" })] });
    const out = html(v({ attachments: [png], threads: [t] }));
    expect(out).toContain(`href="/items/${ID}/threads?thread=th_1"`);
    expect(out).toContain("from thread Watch cursor");
    expect(out).not.toContain('aria-label="Copy th_1"');
  });

  test.each([
    ["without title or text", [thread({ id: "th_1", posts: [] })], "Thread th_1"],
    ["missing from the item", [], "th_1"],
  ])("F2: origin thread %s: its id is copyable, the button beside the link", (_, threads, name) => {
    expect(html(v({ attachments: [png], threads }))).toMatch(
      new RegExp(`from thread ${name}</a><button[^>]*aria-label="Copy th_1"`),
    );
  });

  test("image is a thumb button, markdown opens the annotation view, other files download", () => {
    const pdf = attachment({ id: "at_pdf", name: "r.pdf", media: { other: "application/pdf" } });
    const out = html(v({ attachments: [md, png, pdf] }));
    expect(out).toMatch(/<button[^>]*class="px-att__thumb"[^>]*aria-label="shot.png"/);
    expect(out).toMatch(
      /<a class="px-att__name" href="\/items\/it_0123456789\/attachments\/at_md">notes.md/,
    );
    expect(out).not.toContain('download="notes.md"');
    expect(out).toContain(`href="/api/items/${ID}/attachments/at_pdf"`);
    expect(out).toContain('download="r.pdf"');
    expect(out).not.toContain('download="shot.png"');
  });

  test("empty with Add file when writable", () => {
    const out = html(v());
    expect(out).toContain("No attachments yet.");
    expect(out).toContain("Add file");
    expect(out).toContain('type="file"');
    expect(out).not.toContain("accept=");
  });

  test("read-only: no Add file; other login gets the Info banner", () => {
    const done = html(v({ status: "done" }));
    expect(done).not.toContain("Add file");
    expect(done).not.toContain("another login");
    const other = html(v({ writable: false }));
    expect(other).not.toContain("Add file");
    expect(other).toContain("This item is on another login's board.");
  });

  test("shell offline: Add file disabled with Reconnect to send.", () => {
    f.online = false;
    const out = html(v());
    f.online = true;
    expect(out).toMatch(/<button[^>]*disabled[^>]*>Add file/);
    expect(out).toContain("Reconnect to send.");
  });

  test("a failed ImageView load toasts its own text, not the upload one", async () => {
    const T = await import("./text");
    expect(T.OPEN_FAILED).toBe("Couldn't open the image. Try again.");
    const src = readFileSync(new URL("./AttachmentsCard.tsx", import.meta.url), "utf8");
    expect(src).toMatch(
      /m\.openImage\(thumb, \{ \.\.\.a, src: attachmentUrl\(item, a\.id\) \}\),\s*\(\) => toast\("error", OPEN_FAILED\)/,
    );
  });

  test("no static import of upload or ImageView", () => {
    const src = readFileSync(new URL("./AttachmentsCard.tsx", import.meta.url), "utf8");
    expect(src).not.toMatch(/^import [^"]*from "\.\/(upload|ImageView)"/m);
    expect(src).toContain('import("./upload")');
  });
});

describe("E13 spec doc versions", () => {
  const tasks = (id: string, at: number) =>
    attachment({ id, name: "tasks.md", kind: { "spec-doc": "tasks" }, at });
  const spec = v({
    docs: [
      { gate: "missing", current: null, submittedAt: null, approval: null, changesOn: null },
      { gate: "missing", current: null, submittedAt: null, approval: null, changesOn: null },
      { gate: "missing", current: null, submittedAt: null, approval: null, changesOn: null },
      { gate: "approved", current: "at_t2", submittedAt: 3000, approval: null, changesOn: null },
    ],
    attachments: [tasks("at_t1", 1000), tasks("at_t2", 3000)],
    submissions: [{ id: "rc_1", by: "human", at: 2000, target: "at_t1", notes: ["nt_1", "nt_2"] }],
  });

  test("one entry per doc, linked to its current version", () => {
    const out = html(spec);
    expect(out.match(/class="px-att__name"/g)).toHaveLength(1);
    expect(out).toContain(`href="/items/${ID}/attachments/at_t2">tasks.md`);
    expect(out).toContain("1 file");
  });

  test("earlier versions are its history, with their notes", () => {
    const out = html(spec);
    expect(out).toContain("1 earlier version");
    expect(out).toMatch(new RegExp(`href="/items/${ID}/attachments/at_t1"[^>]*>Version 1<`));
    expect(out).toContain("2 notes");
  });

  test("no docs (null): the newest version is the entry", () => {
    const out = html(v({ attachments: [tasks("at_t1", 1000), tasks("at_t2", 3000)] }));
    expect(out.match(/class="px-att__name"/g)).toHaveLength(1);
    expect(out).toContain(`href="/items/${ID}/attachments/at_t2">tasks.md`);
    expect(out).toMatch(new RegExp(`href="/items/${ID}/attachments/at_t1"[^>]*>Version 1<`));
  });

  test("several docs: one entry each, own history, next to plain files", () => {
    const req = (id: string, at: number) =>
      attachment({ id, name: "requirements.md", kind: { "spec-doc": "requirements" }, at });
    const out = html({
      ...spec,
      attachments: [...spec.attachments, req("at_r1", 500), req("at_r2", 600), md],
    });
    expect(out.match(/class="px-att__name"/g)).toHaveLength(3);
    expect(out).toContain("3 files");
    expect(out).toContain(`href="/items/${ID}/attachments/at_r2">requirements.md`);
    expect(out).toContain(`href="/items/${ID}/attachments/at_t2">tasks.md`);
    expect(out.match(/1 earlier version</g)).toHaveLength(2);
    expect(out).toMatch(new RegExp(`href="/items/${ID}/attachments/at_r1"[^>]*>Version 1<`));
  });
});
