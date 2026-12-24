import { renderToString } from "preact-render-to-string";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { match } from "../router";
import { lazyPage } from "./lazy";
import { NotFound } from "./NotFound";
import { copyPernixOpen, copyStore, OpenView, openSession, type Phase } from "./Open";

const TOKEN = "tok-secret-0123";
const noop = () => {};

test("no route renders placeholder text; root pages start as their skeleton (R1.2)", () => {
  for (const [path, title] of [
    ["/needs-you", "Needs you"],
    ["/projects", "Project"],
    ["/projects/orca-1", "Project"],
    ["/project", "Project"],
    ["/system", "System"],
    ["/settings", "Settings"],
  ]) {
    const m = match(path);
    const Page = m.route.page;
    const html = renderToString(<Page params={m.params} />);
    expect(html).toContain(`<h1 class="px-sr-only" tabindex="-1">${title}</h1>`);
    expect(html).toContain('aria-busy="true"');
  }
});

test("root page shells show their title and no placeholder text", async () => {
  for (const [load, name, title] of [
    [() => import("../needs/NeedsPage"), "NeedsPage", "Needs you"],
    [() => import("../project/ProjectPage"), "ProjectPage", "Project"],
    [() => import("../project/ProjectsList"), "ProjectsList", "Projects"],
    [() => import("../system/SystemPage"), "SystemPage", "pernixd"],
    [() => import("../system/SettingsPage"), "SettingsPage", "Settings"],
  ] as const) {
    const P = ((await load()) as Record<string, (p: { params: object }) => preact.VNode>)[name];
    const html = renderToString(<P params={{ key: "orca-1" }} />);
    expect(html).toContain(`<h1 class="px-page__title" tabindex="-1">${title}</h1>`);
    expect(html).not.toContain("not available yet");
  }
});

describe("lazyPage", () => {
  test("memoises the import; a rejection clears the memo so the next load fetches again", async () => {
    const mod = { P: () => null };
    const imp = vi
      .fn<() => Promise<typeof mod>>()
      .mockRejectedValueOnce(new Error("chunk"))
      .mockResolvedValue(mod);
    const page = lazyPage(imp, (m) => m.P);
    await expect(page.load()).rejects.toThrow("chunk");
    await expect(page.load()).resolves.toBe(mod);
    await expect(page.load()).resolves.toBe(mod);
    expect(imp).toHaveBeenCalledTimes(2);
  });

  test("prefetch loads once and swallows failure", async () => {
    const imp = vi.fn(() => Promise.reject(new Error("chunk")));
    const page = lazyPage(imp, () => () => null);
    page.prefetch();
    page.prefetch();
    await Promise.resolve();
    expect(imp).toHaveBeenCalledTimes(1);
  });

  test("route shows the PageSkeleton titled by a string skeleton", () => {
    const page = lazyPage(
      () => new Promise<never>(() => {}),
      () => () => null,
      {
        skeleton: "Project",
      },
    );
    const html = renderToString(<page.Route params={{}} />);
    expect(html).toContain('aria-busy="true"');
    expect(html).toContain(">Project</h1>");
    expect(html.match(/px-skel/g)).toHaveLength(3);
  });
});

test("not-found texts and board action", () => {
  const html = renderToString(<NotFound />);
  expect(html).toContain('tabindex="-1"');
  expect(html).toContain("Page not found");
  expect(html).toContain("There is nothing at this address.");
  expect(html).toContain("Go to board");
});

describe("OpenView", () => {
  beforeEach(() => vi.stubGlobal("location", { host: "127.0.0.1:7878", hostname: "127.0.0.1" }));
  afterEach(() => vi.unstubAllGlobals());
  const view = (phase: Phase) =>
    renderToString(<OpenView phase={phase} onRetry={noop} onCopy={noop} />);

  test("opening", () => {
    const html = view({ kind: "opening" });
    expect(html).toContain("Opening your board");
    expect(html).toContain("Checking the one-time link from pernix open. This takes a moment.");
    expect(html).toContain("127.0.0.1:7878");
  });

  test("dead", () => {
    const html = view({ kind: "dead" });
    expect(html).toContain("This link no longer works");
    expect(html).toContain("Each link from pernix open works once, within 60 seconds.");
    expect(html).toContain("Copy pernix open");
  });

  test("unreachable", () => {
    const html = view({ kind: "unreachable", retryAt: Date.now() + 5000 });
    expect(html).toContain("Can't reach pernixd");
    expect(html).toContain("pernix daemon status");
    expect(html).toContain("Retry now");
    expect(html).toContain("Retrying in 5 s");
  });
});

describe("openSession", () => {
  let fetchMock: ReturnType<typeof vi.fn>;
  let replace: ReturnType<typeof vi.fn>;
  let order: string[];

  const respond = (...statuses: (number | "net")[]) => {
    for (const s of statuses) {
      fetchMock.mockImplementationOnce(async () => {
        order.push("fetch");
        if (s === "net") throw new TypeError("fail");
        return { ok: s < 300, status: s, text: async () => "" };
      });
    }
  };

  beforeEach(() => {
    vi.useFakeTimers();
    order = [];
    fetchMock = vi.fn();
    replace = vi.fn(() => order.push("replace"));
    vi.stubGlobal("fetch", fetchMock);
    vi.stubGlobal("history", { replaceState: replace });
  });
  const flush = async () => {
    for (let i = 0; i < 20; i++) await Promise.resolve();
  };
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  const expectTokenOnlyInBody = () => {
    for (const [url, init] of fetchMock.mock.calls) {
      expect(String(url)).toBe("/api/session");
      expect(String(url)).not.toContain(TOKEN);
      expect(JSON.parse(init.body)).toEqual({ token: TOKEN });
    }
    for (const call of replace.mock.calls) expect(JSON.stringify(call)).not.toContain(TOKEN);
  };

  test("204: scrubs before the request, then done", async () => {
    respond(204);
    const done = vi.fn();
    openSession(`#t=${TOKEN}`, noop, done);
    await flush();
    expect(done).toHaveBeenCalledOnce();
    expect(replace).toHaveBeenCalledWith(null, "", "/open");
    expect(order).toEqual(["replace", "fetch"]);
    expectTokenOnlyInBody();
  });

  test("no token: dead, no request", () => {
    const on = vi.fn();
    openSession("", on, noop);
    expect(on).toHaveBeenCalledWith({ kind: "dead" });
    expect(replace).toHaveBeenCalledWith(null, "", "/open");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  test.each([401, 400, 404, 409])("%s -> dead", async (status) => {
    respond(status);
    const on = vi.fn();
    openSession(`#t=${TOKEN}`, on, noop);
    await flush();
    expect(on).toHaveBeenCalledWith({ kind: "dead" });
  });

  test("network and 5xx -> unreachable, retry every 5 s with the same token", async () => {
    respond("net", 503, 204);
    const on = vi.fn();
    const done = vi.fn();
    openSession(`#t=${TOKEN}`, on, done);
    await flush();
    expect(on).toHaveBeenCalledTimes(1);
    expect(on.mock.calls[0][0].kind).toBe("unreachable");
    await vi.advanceTimersByTimeAsync(4999);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    await flush();
    expect(on).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(5000);
    await flush();
    expect(done).toHaveBeenCalledOnce();
    expect(fetchMock).toHaveBeenCalledTimes(3);
    expectTokenOnlyInBody();
  });

  test("retry now sends at once and resets the timer", async () => {
    respond("net", 204);
    const on = vi.fn();
    const done = vi.fn();
    const c = openSession(`#t=${TOKEN}`, on, done);
    await flush();
    expect(on).toHaveBeenCalledTimes(1);
    c.retryNow();
    await flush();
    expect(done).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });
});

describe("copyPernixOpen", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    copyStore.set(null);
  });
  const stubClipboard = (writeText: () => Promise<void>) =>
    vi.stubGlobal("navigator", { clipboard: { writeText: vi.fn(writeText) } });

  test("success text, clears after 4 s", async () => {
    stubClipboard(async () => {});
    await copyPernixOpen();
    expect(navigator.clipboard.writeText).toHaveBeenCalledWith("pernix open");
    expect(copyStore.get()).toEqual({ tone: "success", text: "Copied pernix open" });
    vi.advanceTimersByTime(3999);
    expect(copyStore.get()).not.toBeNull();
    vi.advanceTimersByTime(1);
    expect(copyStore.get()).toBeNull();
  });

  test("error text, clears after 6 s", async () => {
    stubClipboard(async () => {
      throw new Error("denied");
    });
    await copyPernixOpen();
    expect(copyStore.get()).toEqual({
      tone: "error",
      text: "Couldn't copy. Run pernix open in a terminal.",
    });
    vi.advanceTimersByTime(5999);
    expect(copyStore.get()).not.toBeNull();
    vi.advanceTimersByTime(1);
    expect(copyStore.get()).toBeNull();
  });
});
