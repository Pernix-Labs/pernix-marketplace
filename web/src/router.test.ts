import { readFileSync } from "node:fs";
import { afterEach, describe, expect, test, vi } from "vitest";
import { BoardPage } from "./board/BoardPage";
import { FormRoute } from "./form/lazy";
import { ItemRoute } from "./item/lazy";
import { keyOf } from "./project/text";
import { canon, match, navigate, setLeaveGuard } from "./router";
import { type Params, routes } from "./routes";
import { projectHref } from "./text/labels";

const ID = "it_0123456789";
const AT = "at_abcdef0123";

test("board route renders BoardPage", () => {
  expect(match("/board").route.page).toBe(BoardPage);
});

test("every item tab and the annotation view share one page component, so a tab switch keeps the page mounted", () => {
  for (const t of [
    "",
    "/history",
    "/threads",
    "/docs",
    "/reports",
    "/assignments",
    `/attachments/${AT}`,
  ]) {
    const m = match(`/items/${ID}${t}`);
    expect(m.route.page).toBe(ItemRoute);
    expect(m.route.loads).toBe(true);
  }
});

test("routes.ts has no static import of the item page (DS18)", () => {
  const src = readFileSync(new URL("./routes.ts", import.meta.url), "utf8");
  expect(src).not.toMatch(/item\/ItemPage/);
});

test("new and edit render the lazy form route (DS1)", () => {
  expect(match("/items/new").route.page).toBe(FormRoute);
  expect(match(`/items/${ID}/edit`).route.page).toBe(FormRoute);
});

test("routes.ts has no static import of the form page (DS1)", () => {
  const src = readFileSync(new URL("./routes.ts", import.meta.url), "utf8");
  expect(src).not.toMatch(/form\/FormPage/);
});

test("loads flag only on board, form, item, item tab and annotation", () => {
  expect(routes.filter((r) => r.loads).map((r) => r.key)).toEqual([
    "board",
    "item-new",
    "item-edit",
    "annotate",
    "item",
    "item-tab",
  ]);
  expect(routes.every((r) => r.loads === true || r.loads === undefined)).toBe(true);
});

describe("match", () => {
  test.each<[string, string, Params]>([
    ["/", "root", {}],
    ["/open", "open", {}],
    ["/board", "board", {}],
    ["/needs-you", "needs-you", {}],
    ["/projects", "projects", {}],
    ["/projects/orca-1", "project", { key: "orca-1" }],
    ["/projects/a%2Fb", "project", { key: "a%2Fb" }],
    ["/project", "project-legacy", {}],
    ["/system", "system", {}],
    ["/settings", "settings", {}],
    ["/items/new", "item-new", {}],
    [`/items/${ID}`, "item", { id: ID }],
    [`/items/${ID}/edit`, "item-edit", { id: ID }],
    [`/items/${ID}/attachments/${AT}`, "annotate", { id: ID, at: AT }],
    ...["docs", "threads", "reports", "history", "assignments"].map(
      (tab): [string, string, Params] => [`/items/${ID}/${tab}`, "item-tab", { id: ID, tab }],
    ),
  ])("%s -> %s", (path, key, params) => {
    const m = match(path);
    expect(m.route.key).toBe(key);
    expect(m.params).toEqual(params);
  });

  test.each([
    "/nope",
    "/items",
    "/items/it_012345678",
    "/items/it_01234567890",
    "/items/it_0123456789A",
    "/items/IT_0123456789",
    `/items/${ID}/overview`,
    `/items/${ID}/foo`,
    `/items/${ID}/Docs`,
    `/items/${ID}/attachments/at_123`,
    `/items/${ID}/attachments/${ID}`,
    `/items/${ID}/attachments`,
    `/items/${ID}/edit/x`,
    "/board/x",
    "/projects/a b",
    "/projects/a/b",
    `/projects/${"k".repeat(257)}`,
    `/projects/${encodeURIComponent("é".repeat(128))}k`,
    "/projects/a%zz",
  ])("%s -> not-found", (path) => {
    expect(match(path).route.key).toBe("not-found");
  });

  // The daemon caps an Orca project id at 256 bytes (pernix-orca schema ID), so 128 "é" is a key.
  test.each(["foo(1)", "a!b*'c", ".", "..", "a/b", "x.y", "é", "é".repeat(86), "é".repeat(128)])(
    "projectHref(%j) matches /projects/:key and reads back",
    (key) => {
      const path = new URL(projectHref(key), "http://x/").pathname;
      const m = match(path);
      expect(m.route.key).toBe("project");
      expect(keyOf(m.params.key)).toBe(key);
    },
  );

  test("new and edit match before :id", () => {
    const keys = routes.map((r) => r.key);
    expect(keys.indexOf("item-new")).toBeLessThan(keys.indexOf("item"));
    expect(keys.indexOf("item-edit")).toBeLessThan(keys.indexOf("item-tab"));
    expect(match("/items/new").route.key).toBe("item-new");
  });

  test("nav and header per design table", () => {
    const by = (p: string) => match(p).route;
    expect(by("/board")).toMatchObject({ nav: "board", header: "root" });
    expect(by("/needs-you")).toMatchObject({ nav: "needs-you", header: "root" });
    expect(by("/projects")).toMatchObject({ nav: "projects", header: "root" });
    expect(by("/projects/orca-1")).toMatchObject({ nav: "projects", header: "root" });
    expect(by("/project")).toMatchObject({ nav: "projects", header: "root" });
    expect(by("/system")).toMatchObject({ nav: "system", header: "root" });
    expect(by("/settings")).toMatchObject({ nav: "settings", header: "root" });
    expect(by("/open")).toMatchObject({ nav: null, header: "none" });
    expect(by("/items/new")).toMatchObject({ nav: "origin", header: "form" });
    expect(by(`/items/${ID}/edit`)).toMatchObject({ nav: "origin", header: "form" });
    expect(by(`/items/${ID}`)).toMatchObject({ nav: "origin", header: "detail" });
    expect(by(`/items/${ID}/docs`)).toMatchObject({ nav: "origin", header: "detail" });
    expect(by(`/items/${ID}/attachments/${AT}`)).toMatchObject({ nav: "origin", header: "detail" });
  });
});

describe("titles", () => {
  test.each([
    ["/board", "Board · Pernix"],
    ["/needs-you", "Needs you · Pernix"],
    ["/projects", "Projects · Pernix"],
    ["/projects/orca-1", "Project · Pernix"],
    ["/system", "System · Pernix"],
    ["/settings", "Settings · Pernix"],
    ["/items/new", "New item · Pernix"],
    [`/items/${ID}`, `${ID} · Pernix`],
    [`/items/${ID}/history`, `${ID} · Pernix`],
    [`/items/${ID}/edit`, `${ID} · Pernix`],
    [`/items/${ID}/attachments/${AT}`, `${ID} · Pernix`],
    ["/x", "Page not found · Pernix"],
  ])("%s", (path, title) => {
    const m = match(path);
    expect(m.route.title(m.params)).toBe(title);
  });
});

test("canon strips trailing slashes and maps / to /board", () => {
  expect(canon("/")).toBe("/board");
  expect(canon("/board/")).toBe("/board");
  expect(canon("/system//")).toBe("/system");
  expect(canon(`/items/${ID}`)).toBe(`/items/${ID}`);
});

test("canon collapses leading slashes so replaceState stays same-origin", () => {
  expect(canon("//board/")).toBe("/board");
  expect(canon("///system")).toBe("/system");
  expect(canon("//")).toBe("/board");
});

describe("navigate", () => {
  afterEach(() => vi.unstubAllGlobals());

  const stub = () => {
    const h = { pushState: vi.fn(), replaceState: vi.fn() };
    const scroll = vi.fn();
    vi.stubGlobal("location", {
      href: "http://127.0.0.1:7878/board?x=1",
      pathname: "/board",
      search: "?x=1",
    });
    vi.stubGlobal("history", h);
    vi.stubGlobal("scrollTo", scroll);
    vi.stubGlobal("scrollX", 0);
    vi.stubGlobal("scrollY", 120);
    return { h, scroll };
  };

  test("push saves the leaving entry's scroll, stamps px and the entry it came from, and scrolls to top", () => {
    const { h, scroll } = stub();
    navigate("/projects/a?t=rulings");
    expect(h.replaceState).toHaveBeenCalledWith(
      { scroll: [0, 120], view: {}, key: expect.any(String) },
      "",
    );
    expect(h.pushState).toHaveBeenCalledWith(
      { px: true, from: "/board?x=1", nav: "board", key: expect.any(String) },
      "",
      "/projects/a?t=rulings",
    );
    expect(h.replaceState.mock.invocationCallOrder[0]).toBeLessThan(
      h.pushState.mock.invocationCallOrder[0],
    );
    expect(scroll).toHaveBeenCalledWith(0, 0);
  });

  test("replace and canonical path", () => {
    const { h } = stub();
    navigate("/system/", { replace: true });
    navigate("/", { replace: true });
    expect(h.replaceState.mock.calls).toEqual([
      [{}, "", "/system"],
      [{}, "", "/board"],
    ]);
  });

  test("leaving by push keeps the hash: the URL argument is omitted", () => {
    const { h } = stub();
    navigate("/system");
    expect(h.replaceState.mock.calls[0]).toHaveLength(2);
  });

  test("navigating to the current URL replaces instead of pushing", () => {
    const { h } = stub();
    navigate("/board?x=1");
    expect(h.pushState).not.toHaveBeenCalled();
    expect(h.replaceState).toHaveBeenCalledWith({}, "", "/board?x=1");
  });

  test("bare /board resolves to the stored query, so Board while on that board adds no entry (D6)", () => {
    const { h } = stub();
    vi.stubGlobal("localStorage", { getItem: () => "x=1" });
    navigate("/board");
    expect(h.pushState).not.toHaveBeenCalled();
    expect(h.replaceState).toHaveBeenCalledWith({}, "", "/board?x=1");
    vi.stubGlobal("localStorage", { getItem: () => "mine=1" });
    navigate("/board");
    expect(h.pushState).toHaveBeenCalledWith(expect.anything(), "", "/board?mine=1");
  });

  test("replace keeps the entry's from (C11)", () => {
    const { h } = stub();
    // On the item page: on the board the same path opens the item dialog instead.
    vi.stubGlobal("location", {
      href: "http://127.0.0.1:7878/items/it_0123456789",
      pathname: "/items/it_0123456789",
      search: "",
    });
    Object.assign(h, { state: { px: true, from: "/items/it_0123456789" } });
    navigate("/items/it_0123456789/docs?doc=design", { replace: true });
    expect(h.replaceState).toHaveBeenCalledWith(
      { px: true, from: "/items/it_0123456789" },
      "",
      "/items/it_0123456789/docs?doc=design",
    );
  });

  test("a guard returning false blocks navigate, force bypasses, null clears (DS8)", () => {
    const { h } = stub();
    const g = vi.fn(() => false);
    setLeaveGuard(g);
    navigate("/system");
    expect(g).toHaveBeenCalledWith("/system");
    expect(h.pushState).not.toHaveBeenCalled();
    navigate("/system", { force: true });
    expect(h.pushState).toHaveBeenCalledTimes(1);
    expect(g).toHaveBeenCalledTimes(1);
    setLeaveGuard(null);
    navigate("/board");
    expect(h.pushState).toHaveBeenCalledTimes(2);
  });

  test("on /board an item path opens the dialog in place, a tab of the open item replaces, the guard sees the item path", () => {
    const { h, scroll } = stub();
    const g = vi.fn(() => true);
    setLeaveGuard(g);
    navigate(`/items/${ID}`);
    expect(g).toHaveBeenCalledWith(`/items/${ID}`);
    expect(h.pushState).toHaveBeenCalledWith(
      { px: true, from: "/board?x=1", nav: "board", key: expect.any(String) },
      "",
      `/board?x=1&item=${ID}`,
    );
    vi.stubGlobal("location", {
      href: `http://127.0.0.1:7878/board?x=1&item=${ID}`,
      pathname: "/board",
      search: `?x=1&item=${ID}`,
    });
    navigate(`/items/${ID}/threads?thread=x`);
    expect(g).toHaveBeenLastCalledWith(`/items/${ID}/threads?thread=x`);
    expect(h.replaceState).toHaveBeenLastCalledWith(
      {},
      "",
      `/board?x=1&item=${ID}&tab=threads&thread=x`,
    );
    expect(h.pushState).toHaveBeenCalledTimes(1);
    expect(scroll).not.toHaveBeenCalled();
    setLeaveGuard(null);
  });
});

test("popstate with a blocking guard pushes the current url back (DS8)", async () => {
  let pop = () => {};
  const loc = { pathname: `/items/${ID}/edit`, search: "", hash: "", href: "" };
  const h = {
    state: { px: true, from: `/items/${ID}` } as object | null,
    pushState: vi.fn(),
    replaceState: vi.fn(),
  };
  vi.stubGlobal("window", {});
  vi.stubGlobal("location", loc);
  vi.stubGlobal("history", h);
  vi.stubGlobal("addEventListener", (t: string, fn: () => void) => {
    if (t === "popstate") pop = fn;
  });
  vi.resetModules();
  try {
    const r = await import("./router");
    const g = vi.fn(() => false);
    r.setLeaveGuard(g);
    loc.pathname = "/board";
    h.state = null;
    pop();
    expect(g).toHaveBeenCalledWith("/board");
    // The re-pushed entry keeps the left entry's `from`, so a Docs close still goes Back (C11).
    expect(h.pushState).toHaveBeenCalledWith(
      { px: true, from: `/items/${ID}` },
      "",
      `/items/${ID}/edit`,
    );
    r.setLeaveGuard(null);
    pop();
    expect(h.pushState).toHaveBeenCalledTimes(1);
  } finally {
    vi.unstubAllGlobals();
    vi.resetModules();
  }
});

async function windowed(path: string, state: object | null) {
  let pop = () => {};
  const scrolls = new Set<() => void>();
  const sizes = new Set<() => void>();
  const loc = { pathname: path, search: "", hash: "", href: `http://127.0.0.1:7878${path}` };
  const h = {
    state,
    pushState: vi.fn((s: object) => {
      h.state = s;
    }),
    replaceState: vi.fn((s: object) => {
      h.state = s;
    }),
  };
  const frames: Array<() => void> = [];
  const focus = vi.fn();
  vi.stubGlobal("window", {});
  vi.stubGlobal("location", loc);
  vi.stubGlobal("history", h);
  vi.stubGlobal("scrollX", 0);
  vi.stubGlobal("scrollY", 640);
  vi.stubGlobal("innerHeight", 800);
  vi.stubGlobal("scrollTo", vi.fn());
  vi.stubGlobal("requestAnimationFrame", (f: () => void) => frames.push(f));
  const held = new Set<string>();
  const root = {
    scrollHeight: 10000,
    clientHeight: 800,
    classList: {
      add: (c: string) => held.add(c),
      remove: (c: string) => held.delete(c),
      has: (c: string) => held.has(c),
    },
  };
  const on: Record<string, () => void> = {};
  vi.stubGlobal("document", {
    title: "",
    documentElement: root,
    querySelector: () => ({ focus }),
  });
  vi.stubGlobal("addEventListener", (t: string, fn: () => void) => {
    on[t] = fn;
    if (t === "popstate") pop = fn;
    if (t === "scroll") scrolls.add(fn);
  });
  vi.stubGlobal("removeEventListener", (_: string, fn: () => void) => scrolls.delete(fn));
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(private fn: () => void) {}
      observe() {
        sizes.add(this.fn);
      }
      disconnect() {
        sizes.delete(this.fn);
      }
    },
  );
  vi.resetModules();
  vi.doMock("preact/hooks", async (orig) => ({
    ...(await orig<typeof import("preact/hooks")>()),
    useEffect: (fn: () => void) => fn(),
    useRef: <T>(current: T) => ({ current }),
    useState: <T>(init: () => T) => [init(), () => {}],
  }));
  const r = await import("./router");
  const effects = (u: string) => r.useRouteEffects({ ...r.match(u.split("?")[0]), url: u });
  const scroll = () => {
    for (const fn of [...scrolls]) fn();
  };
  /** The page gets this height; `at`: where scroll anchoring moved it. */
  const resize = (height: number, at?: number) => {
    root.scrollHeight = height;
    if (at !== undefined) vi.stubGlobal("scrollY", at);
    for (const fn of [...sizes]) fn();
  };
  const tick = async (n = 20) => {
    await Promise.resolve();
    for (let i = 0; i < n; i++) for (const f of frames.splice(0)) f();
  };
  return {
    tick,
    r,
    loc,
    h,
    frames,
    focus,
    root,
    on,
    pop: () => pop(),
    scroll,
    resize,
    sizes,
    effects,
  };
}

describe("view state (C1)", () => {
  afterEach(() => {
    vi.doUnmock("preact/hooks");
    vi.unstubAllGlobals();
    vi.resetModules();
  });

  test("a page's own title wins whichever effect runs last, and only on its own path (it_53020305c3)", async () => {
    const w = await windowed("/projects/orca-1", null);
    w.r.usePageTitle("sandbox · Pernix");
    w.effects("/projects/orca-1");
    expect(document.title).toBe("sandbox · Pernix");
    w.r.navigate("/projects/orca-2");
    w.effects("/projects/orca-2");
    expect(document.title).toBe("Project · Pernix");
  });

  test("push saves remembered views into the leaving entry; Back restores them and the scroll once, after the page effect, without scrolling to top", async () => {
    const w = await windowed("/board", { px: true });
    expect(w.r.useRemembered("board", () => ({ left: 428, expanded: ["qa"] }))).toBeUndefined();
    w.r.navigate(`/items/${ID}`);
    expect(w.h.replaceState).toHaveBeenCalledWith(
      {
        px: true,
        scroll: [0, 640],
        view: { board: { left: 428, expanded: ["qa"] } },
        key: expect.any(String),
      },
      "",
    );
    const left = w.h.replaceState.mock.calls[0][0];
    w.loc.pathname = "/board";
    w.h.state = left;
    vi.mocked(scrollTo).mockClear();
    w.pop();
    expect(scrollTo).not.toHaveBeenCalled();
    expect(w.r.useRemembered("board", () => null)).toEqual({ left: 428, expanded: ["qa"] });
    w.effects("/board");
    expect(scrollTo).not.toHaveBeenCalled();
    expect(w.frames).toHaveLength(1);
    w.frames[0]();
    expect(scrollTo).toHaveBeenCalledWith(0, 640);
    const frames = w.frames.length;
    w.effects("/board?mine=1");
    expect(w.frames).toHaveLength(frames);
  });

  test("leaving by popstate saves the leaving entry, so Back after Forward restores the newer scroll and view (R4.1)", async () => {
    const w = await windowed("/board", { px: true });
    let left = 428;
    w.r.useRemembered("board", () => ({ left }));
    w.r.navigate(`/items/${ID}`);
    const board = w.h.replaceState.mock.calls[0][0];
    const item = w.h.state;
    w.loc.pathname = "/board";
    w.h.state = board;
    w.pop();
    left = 900;
    vi.stubGlobal("scrollY", 1200);
    w.scroll();
    vi.stubGlobal("scrollY", 0);
    w.loc.pathname = `/items/${ID}`;
    w.h.state = item;
    w.pop();
    vi.stubGlobal("scrollY", 0);
    w.loc.pathname = "/board";
    w.h.state = board;
    w.pop();
    expect(w.r.useRemembered("board", () => null)).toEqual({ left: 900 });
    w.effects("/board");
    w.frames.at(-1)?.();
    expect(scrollTo).toHaveBeenLastCalledWith(0, 1200);
  });

  test("a replace to another path drops the entry's saved scroll and view (R4.2)", async () => {
    const w = await windowed("/board", { px: true });
    w.r.useRemembered("board", () => ({ left: 428 }));
    w.r.navigate(`/items/${ID}`);
    const board = w.h.replaceState.mock.calls[0][0];
    w.loc.pathname = "/board";
    w.h.state = board;
    w.pop();
    w.r.navigate("/needs-you", { replace: true });
    expect(w.h.state).not.toHaveProperty("scroll");
    expect(w.h.state).not.toHaveProperty("view");
  });

  const returned = async (height: number) => {
    const w = await windowed("/board", { px: true });
    const back = () => {
      w.root.scrollHeight = 10000;
      vi.stubGlobal("scrollY", 640);
      w.r.navigate(`/items/${ID}`);
      const board = w.h.replaceState.mock.lastCall?.[0] ?? null;
      w.loc.pathname = "/board";
      w.h.state = board;
      w.pop();
      w.root.scrollHeight = height;
      vi.stubGlobal("scrollY", 0);
      w.effects("/board");
      w.frames.at(-1)?.();
    };
    vi.stubGlobal(
      "scrollTo",
      vi.fn((_: number, y: number) =>
        vi.stubGlobal("scrollY", Math.min(y, w.root.scrollHeight - w.root.clientHeight)),
      ),
    );
    back();
    return { ...w, back };
  };

  test("the place is held while late parts load, whatever changes in one frame, and not after (R4.2, R4.5)", async () => {
    const { track } = await import("./store");
    const w = await returned(1000);
    let answer = () => {};
    track(new Promise<void>((ok) => (answer = ok)));
    w.back();
    expect(scrollY).toBe(200);
    expect(w.root.classList.has("px-held")).toBe(true);
    for (const height of [3000, 10000, 9000]) {
      w.resize(height);
      expect(scrollY).toBe(640);
    }
    w.resize(1200, 400);
    expect(scrollY).toBe(400);
    w.resize(5000);
    expect(scrollY).toBe(640);
    answer();
    await w.tick();
    expect(w.root.classList.has("px-held")).toBe(false);
    expect(w.sizes.size).toBe(0);
  });

  test("the end of a page with a horizontal scrollbar is held exactly (R4.5)", async () => {
    const w = await returned(1423);
    w.root.clientHeight = 783;
    w.back();
    expect(scrollY).toBe(640);
  });

  test("a page that stays shorter is held until its reads are answered or failed, and 5 s at most (R4.5)", async () => {
    const w = await returned(1000);
    const { track } = await import("./store");
    const free = () => {
      expect(w.sizes.size).toBe(0);
      expect(w.root.classList.has("px-held")).toBe(false);
      expect(w.frames).toHaveLength(0);
      vi.mocked(scrollTo).mockClear();
      w.resize(1100, 300);
      w.scroll();
      expect(scrollTo).not.toHaveBeenCalled();
    };
    await w.tick();
    free();
    for (const end of ["answer", "fail"]) {
      let settle = () => {};
      track(new Promise<void>((ok, no) => (settle = end === "answer" ? ok : no))).catch(() => {});
      w.back();
      await w.tick();
      w.back();
      await w.tick();
      expect(w.sizes.size).toBe(1);
      expect(w.root.classList.has("px-held")).toBe(true);
      settle();
      await w.tick();
      free();
    }
    track(new Promise(() => {}));
    vi.useFakeTimers({ toFake: ["Date"] });
    try {
      w.back();
      vi.advanceTimersByTime(4900);
      await w.tick();
      expect(w.sizes.size).toBe(1);
      vi.advanceTimersByTime(200);
      await w.tick(1);
      free();
    } finally {
      vi.useRealTimers();
    }
  });

  test("user input, or a scroll of the reader without any, ends the hold (R4.2)", async () => {
    const w = await returned(3000);
    const free = () => {
      vi.mocked(scrollTo).mockClear();
      w.resize(5000, 1640);
      expect(scrollTo).not.toHaveBeenCalled();
      expect(w.sizes.size).toBe(0);
      expect(w.root.classList.has("px-held")).toBe(false);
    };
    for (const t of ["wheel", "touchstart", "keydown", "pointerdown"]) {
      w.on[t]();
      free();
      w.back();
      expect(scrollTo).toHaveBeenLastCalledWith(0, 640);
    }
    vi.stubGlobal("scrollY", 500);
    w.scroll();
    free();
    w.back();
    w.resize(5000, 500);
    expect(scrollTo).toHaveBeenLastCalledWith(0, 640);
    expect(w.sizes.size).toBe(1);
    vi.stubGlobal("scrollY", 500);
    w.scroll();
    free();
  });

  test("a push lands without saved views", async () => {
    const w = await windowed("/board", { px: true, view: { board: { left: 9 } } });
    w.r.navigate("/needs-you");
    expect(w.r.useRemembered("board", () => null)).toBeUndefined();
  });

  test("replaceQuery keeps the entry state, moves no focus and does not scroll", async () => {
    const st = { px: true, from: "/needs-you", view: { board: { left: 3 } } };
    const w = await windowed("/board", st);
    w.r.replaceQuery("project=orca-1&mine=1");
    expect(w.h.replaceState).toHaveBeenCalledWith(st, "", "/board?project=orca-1&mine=1");
    w.effects("/board?project=orca-1&mine=1");
    w.r.replaceQuery("");
    expect(w.h.replaceState).toHaveBeenLastCalledWith(st, "", "/board");
    expect(w.h.pushState).not.toHaveBeenCalled();
    expect(w.focus).not.toHaveBeenCalled();
    expect(scrollTo).not.toHaveBeenCalled();
    expect(w.frames).toHaveLength(0);
  });
});

describe("Discard after a guarded Back", () => {
  afterEach(() => {
    vi.doUnmock("preact/hooks");
    vi.unstubAllGlobals();
    vi.resetModules();
  });

  test("a refused Back is finished with history.back, keeping the board entry's restore; a refused link pushes", async () => {
    const w = await windowed("/board", { px: true });
    w.r.useRemembered("board", () => ({ more: 2 }));
    w.r.navigate(`/items/${ID}/edit`);
    const board = w.h.replaceState.mock.calls[0][0];
    const back = vi.fn();
    Object.assign(w.h, { back });
    const asked: string[] = [];
    w.r.setLeaveGuard((to) => !asked.push(to));
    w.loc.pathname = "/board";
    w.h.state = board;
    w.pop();
    expect(asked).toEqual(["/board"]);
    expect(w.h.pushState).toHaveBeenCalledTimes(2);
    w.loc.pathname = `/items/${ID}/edit`;
    w.r.setLeaveGuard(null);
    w.r.leave("/board");
    expect(back).toHaveBeenCalledTimes(1);
    expect(w.h.pushState).toHaveBeenCalledTimes(2);
    w.loc.pathname = "/board";
    w.h.state = board;
    w.pop();
    expect(w.r.useRemembered("board", () => null)).toEqual({ more: 2 });

    w.r.navigate(`/items/${ID}/edit`);
    w.r.leave("/needs-you");
    expect(back).toHaveBeenCalledTimes(1);
    expect(w.h.pushState).toHaveBeenLastCalledWith(expect.anything(), "", "/needs-you");
  });

  test("Discard of a refused in-place replace finishes it as a replace, without scrolling", async () => {
    const w = await windowed("/board", null);
    const asked: unknown[] = [];
    w.r.setLeaveGuard((to, opts) => !asked.push([to, opts]));
    const opts = { replace: true, inPlace: true };
    w.r.navigate("/board?mine=1", opts);
    expect(asked).toEqual([["/board?mine=1", opts]]);
    expect(w.h.replaceState).not.toHaveBeenCalled();
    w.r.setLeaveGuard(null);
    w.r.leave("/board?mine=1", opts);
    expect(w.h.replaceState).toHaveBeenCalledWith({}, "", "/board?mine=1");
    expect(w.h.pushState).not.toHaveBeenCalled();
    expect(scrollTo).not.toHaveBeenCalled();
  });
});

describe("origin nav and Back (C1)", () => {
  afterEach(() => {
    vi.doUnmock("preact/hooks");
    vi.unstubAllGlobals();
    vi.resetModules();
  });
  const item = () => match(`/items/${ID}`).route;

  test("an item pushed from Needs you shows Needs you; the next push keeps it; Back pops", async () => {
    const w = await windowed("/needs-you", null);
    w.r.navigate(`/items/${ID}`);
    expect(w.h.pushState).toHaveBeenLastCalledWith(
      { px: true, from: "/needs-you", nav: "needs-you", key: expect.any(String) },
      "",
      `/items/${ID}`,
    );
    expect(w.r.useNav(item())).toBe("needs-you");
    w.r.navigate(`/items/${ID}/docs`);
    expect(w.h.state).toMatchObject({ nav: "needs-you" });
    expect(w.r.useNav(match("/system").route)).toBe("system");
    const back = vi.fn();
    Object.assign(w.h, { back });
    w.r.goBack("/board?project=orca-1");
    expect(back).toHaveBeenCalledTimes(1);
    expect(w.h.pushState).toHaveBeenCalledTimes(2);
  });

  test("a deep load shows no nav, and Back goes to the fallback", async () => {
    const w = await windowed(`/items/${ID}`, null);
    expect(w.r.useNav(item())).toBeNull();
    const back = vi.fn();
    Object.assign(w.h, { back });
    w.r.goBack("/board?project=orca-1");
    expect(back).not.toHaveBeenCalled();
    expect(w.h.pushState).toHaveBeenCalledWith(
      { px: true, from: `/items/${ID}`, nav: null, key: expect.any(String) },
      "",
      "/board?project=orca-1",
    );
  });

  test("a replace on a deep-loaded entry keeps it deep-loaded, so Back still falls back (R5.6)", async () => {
    const w = await windowed("/items/new", null);
    w.r.navigate(`/items/${ID}`, { replace: true });
    const back = vi.fn();
    Object.assign(w.h, { back });
    w.r.goBack("/board?project=orca-1");
    expect(back).not.toHaveBeenCalled();
    expect(w.h.pushState).toHaveBeenLastCalledWith(expect.anything(), "", "/board?project=orca-1");
  });
});
