import type { ComponentChildren } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { renderPayload, sealChanges } from "../../e2e/fake/fixtures";
import type { Error as ApiError } from "../api";
import type { Result } from "../client/http";

const H = vi.hoisted(() => ({
  s: null as unknown,
  set: [] as unknown[],
  attempt: [] as unknown[],
  effect: null as null | (() => (() => void) | undefined),
  reply: null as unknown,
  asked: [] as string[],
}));

vi.mock("preact/hooks", async (orig) => ({
  ...(await orig<typeof import("preact/hooks")>()),
  useState: (init: unknown) =>
    init === 0 ? [0, (x: unknown) => H.attempt.push(x)] : [H.s, (x: unknown) => H.set.push(x)],
  useEffect: (fn: () => (() => void) | undefined) => {
    H.effect = fn;
  },
}));
vi.mock("../ui/media", () => ({ useMobile: () => false }));
vi.mock("../ui/Overlay", () => ({
  Overlay: (p: { title: string; summary: string; children: ComponentChildren }) => (
    <div>
      <h2>{p.title}</h2>
      <p>{p.summary}</p>
      {p.children}
    </div>
  ),
}));
vi.mock("../client/seal", () => ({
  sealChanges: async (id: string) => {
    H.asked.push(id);
    return H.reply;
  },
}));

const { ShowChanges } = await import("./changes");

const ID = "it_7a3e000001";
const page = () =>
  renderToString(
    <ShowChanges id={ID} summary="4 files differ from the seal." onClose={() => {}} />,
  );
const load = async (reply: Result<unknown>) => {
  H.reply = reply;
  page();
  H.effect?.();
  await vi.waitFor(() => expect(H.set.length).toBeGreaterThan(1));
  return H.set.at(-1);
};

beforeEach(() => {
  H.s = null;
  H.set = [];
  H.attempt = [];
  H.effect = null;
  H.asked = [];
});

describe("ShowChanges", () => {
  test("loading: title, summary and skeleton rows", () => {
    const s = page();
    expect(s).toContain("Changes since sealing");
    expect(s).toContain("4 files differ from the seal.");
    expect(s).toContain('aria-busy="true"');
    expect(s).toContain("px-skel");
  });

  test("requests the item's seal on mount", async () => {
    expect(await load({ ok: true, status: 200, value: sealChanges(ID) })).toEqual(sealChanges(ID));
    expect(H.asked).toEqual([ID]);
  });

  test("error: daemon message or network text, Retry re-requests", async () => {
    const err: ApiError = {
      kind: "store",
      detail: { store: { code: "seal-source-missing", item: ID, path: null } },
      message: "the commit that sealed this item is gone",
    };
    expect(await load({ ok: false, fail: { type: "api", status: 409, error: err } })).toEqual({
      error: ["the commit that sealed this item is gone"],
    });
    H.set = [];
    expect(await load({ ok: false, fail: { type: "network" } })).toEqual({
      error: ["Couldn't load the changes."],
    });
    H.s = { error: ["Couldn't load the changes."] };
    let retry: (() => void) | undefined;
    const { options } = await import("preact");
    const prev = options.vnode;
    options.vnode = (n) => {
      const p = n.props as { children?: unknown; onClick?: () => void };
      if (p.children === "Retry") retry = p.onClick;
      prev?.(n);
    };
    let s: string;
    try {
      s = page();
    } finally {
      options.vnode = prev;
    }
    expect(s).toContain('role="alert"');
    expect(s).toContain("Couldn't load the changes.");
    retry?.();
    expect(H.attempt).toHaveLength(1);
  });

  describe("loaded", () => {
    beforeEach(() => {
      H.s = sealChanges(ID);
    });
    test("text diff in a code block, change labels", () => {
      const s = page();
      expect(s).toContain(
        '<h3><button type="button" class="px-link px-link--mono" aria-label="Copy path item.md">item.md</button></h3>',
      );
      expect(s).toContain("Changed");
      expect(s).toContain("Added");
      expect(s).toContain("Removed");
      expect(s).toMatch(/<pre class="px-code"><code>@@ -0,0 \+1 @@\n\+new\n<\/code><\/pre>/);
    });
    test("binary: sizes and short hashes of both sides; missing side omitted", () => {
      const s = page();
      expect(s).toContain("Sealed 2048 B · ");
      expect(s).toContain(">4444444<");
      expect(s).toContain("Current 4096 B · ");
      expect(s).toContain(">5555555<");
      H.s = {
        ...sealChanges(ID),
        paths: [{ ...sealChanges(ID).paths[2], change: "added", sealed: null }],
      };
      const added = page();
      expect(added).not.toContain("Sealed ");
      expect(added).toContain("Current 4096 B · ");
      expect(added).toContain(">5555555<");
    });
    test("truncated -> Diff shortened, only on that path", () => {
      expect(page().match(/Diff shortened/g)).toHaveLength(1);
    });
    test("markup payloads in a changed file render as text", () => {
      const s = page();
      expect(renderPayload).toContain("<script>");
      expect(s).not.toContain("<script");
      expect(s).not.toContain("<img");
      expect(s).toContain("&lt;script>window.__px=1&lt;/script>&lt;img src=x onerror=");
    });
  });
});
