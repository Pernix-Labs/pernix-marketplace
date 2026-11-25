import { readFileSync } from "node:fs";
import type { VNode } from "preact";
import { afterEach, describe, expect, test, vi } from "vitest";
import { BoardPage } from "./board/BoardPage";
import { FormRoute } from "./form/lazy";
import { ItemRoute } from "./item/lazy";
import { canon, match, navigate, setLeaveGuard } from "./router";
import { type Params, routes } from "./routes";

const ID = "it_0123456789";
const AT = "at_abcdef0123";

test("board route renders BoardPage", () => {
  expect(match("/board").route.page).toBe(BoardPage);
});

test("every item tab but Assignments and the annotation view share one page component, so a tab switch keeps the page mounted", () => {
  const page = match(`/items/${ID}`).route.page;
  expect(match(`/items/${ID}/history`).route.page).toBe(page);
  const tab = (t: string) => {
    const m = match(t ? `/items/${ID}/${t}` : `/items/${ID}`);
    return (m.route.page as (p: { params: Params }) => VNode)({ params: m.params }).type;
  };
  expect(tab("")).toBe(ItemRoute);
  expect(tab("history")).toBe(ItemRoute);
  for (const t of ["threads", "docs", "reports"]) expect(tab(t)).toBe(ItemRoute);
  expect(tab("assignments")).not.toBe(ItemRoute);
  const m = match(`/items/${ID}/attachments/${AT}`);
  expect(m.route.page).toBe(page);
  expect(m.route.loads).toBe(true);
  expect((page as (p: { params: Params }) => VNode)({ params: m.params }).type).toBe(ItemRoute);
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
    ["/project", "project", {}],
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
  ])("%s -> not-found", (path) => {
    expect(match(path).route.key).toBe("not-found");
  });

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
    expect(by("/project")).toMatchObject({ nav: "project", header: "root" });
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
    ["/project", "Project · Pernix"],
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
    vi.stubGlobal("location", { href: "http://127.0.0.1:7878/board" });
    vi.stubGlobal("history", h);
    vi.stubGlobal("scrollTo", scroll);
    return { h, scroll };
  };

  test("push with px state and scroll to top", () => {
    const { h, scroll } = stub();
    navigate("/project?p=a");
    expect(h.pushState).toHaveBeenCalledWith({ px: true }, "", "/project?p=a");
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
    state: null,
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
    pop();
    expect(g).toHaveBeenCalledWith("/board");
    expect(h.pushState).toHaveBeenCalledWith({ px: true }, "", `/items/${ID}/edit`);
    r.setLeaveGuard(null);
    pop();
    expect(h.pushState).toHaveBeenCalledTimes(1);
  } finally {
    vi.unstubAllGlobals();
    vi.resetModules();
  }
});
