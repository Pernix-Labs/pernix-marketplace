import { readFileSync } from "node:fs";
import { afterEach, describe, expect, test, vi } from "vitest";
import { BoardPage } from "./board/BoardPage";
import { FormRoute } from "./form/lazy";
import { ItemRoute } from "./item/lazy";
import { canon, match, navigate, setLeaveGuard } from "./router";
import { type Params, routes } from "./routes";
import { keyOf, projectHref } from "./text/labels";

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
  ])("%s -> not-found", (path) => {
    expect(match(path).route.key).toBe("not-found");
  });

  test.each(["foo(1)", "a!b*'c", ".", "..", "a/b", "x.y", "é"])(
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
    expect(by("/open")).toMatchObject({ nav: null, header: "none" });
    expect(by("/items/new")).toMatchObject({ nav: "board", header: "form" });
    expect(by(`/items/${ID}/edit`)).toMatchObject({ nav: "board", header: "form" });
    expect(by(`/items/${ID}`)).toMatchObject({ nav: "board", header: "detail" });
    expect(by(`/items/${ID}/docs`)).toMatchObject({ nav: "board", header: "detail" });
    expect(by(`/items/${ID}/attachments/${AT}`)).toMatchObject({ nav: "board", header: "detail" });
  });
});

describe("titles", () => {
  test.each([
    ["/board", "Board · Pernix"],
    ["/needs-you", "Needs you · Pernix"],
    ["/projects", "Projects · Pernix"],
    ["/projects/orca-1", "Project · Pernix"],
    ["/system", "System status · Pernix"],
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
    return { h, scroll };
  };

  test("push stamps px and the entry it came from, and scrolls to top", () => {
    const { h, scroll } = stub();
    navigate("/projects/a?t=rulings");
    expect(h.pushState).toHaveBeenCalledWith(
      { px: true, from: "/board?x=1" },
      "",
      "/projects/a?t=rulings",
    );
    expect(h.replaceState).not.toHaveBeenCalled();
    expect(scroll).toHaveBeenCalledWith(0, 0);
  });

  test("replace and canonical path", () => {
    const { h } = stub();
    navigate("/system/", { replace: true });
    navigate("/", { replace: true });
    expect(h.replaceState.mock.calls).toEqual([
      [{ px: true }, "", "/system"],
      [{ px: true }, "", "/board"],
    ]);
  });

  test("replace keeps the entry's from (C11)", () => {
    const { h } = stub();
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
