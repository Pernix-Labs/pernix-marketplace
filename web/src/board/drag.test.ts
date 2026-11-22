import { afterEach, describe, expect, test, vi } from "vitest";
import type { Needs, Status } from "../api";
import type { Gesture, Target } from "../move/flow";
import {
  blockClick,
  columnState,
  dropHint,
  type Env,
  type Highlight,
  highlight,
  hitTest,
  memo,
  past,
  press,
  type Rect,
  THRESHOLD,
} from "./drag";

const TARGETS: Target[] = [
  { to: "draft", kind: "allowed", needs: {} as Needs, hint: "" },
  { to: "in-progress", kind: "rejected", text: "Needs an assignee." },
  { to: "abandoned", kind: "allowed", needs: {} as Needs, hint: "" },
];

const RECTS: Rect[] = [
  { status: "draft", left: 0, right: 272, top: 0, bottom: 600 },
  { status: "planned", left: 284, right: 556, top: 0, bottom: 600 },
  { status: "in-progress", left: 852, right: 1124, top: 0, bottom: 600 },
];

function fakeGesture(targets: Target[] | null = null) {
  const subs = new Set<() => void>();
  const g = {
    id: "it_c7a2e9104b",
    from: "planned" as Status,
    targets,
    item: null,
    failed: false,
    sub(fn: () => void) {
      subs.add(fn);
      return () => subs.delete(fn);
    },
    close: vi.fn(),
    emit: () => {
      for (const fn of [...subs]) fn();
    },
  };
  return g;
}

function setup(targets: Target[] | null = null) {
  const g = fakeGesture(targets);
  const env = {
    begin: vi.fn(() => g as unknown as Gesture),
    lift: vi.fn(),
    rects: vi.fn(() => RECTS),
    follow: vi.fn(),
    wait: vi.fn(),
    end: vi.fn(),
    suppressClick: vi.fn(),
    drop: vi.fn(),
  } satisfies Env;
  const s = press("planned", 300, 100, env);
  return { g, env, s };
}

afterEach(() => highlight.set(null));

describe("threshold", () => {
  test("strictly more than 4 px lifts", () => {
    expect(past(3, 2, THRESHOLD)).toBe(false);
    expect(past(4, 0, THRESHOLD)).toBe(false);
    expect(past(4, 1, THRESHOLD)).toBe(true);
  });

  test("moves are read at pointerdown, before the threshold", () => {
    const { env, s } = setup();
    expect(env.begin).toHaveBeenCalledOnce();
    s.move(302, 102);
    expect(s.dragging).toBe(false);
    expect(env.lift).not.toHaveBeenCalled();
    s.move(306, 100);
    expect(s.dragging).toBe(true);
    expect(env.lift).toHaveBeenCalledOnce();
    expect(env.follow).toHaveBeenLastCalledWith(6, 0, 306, 100);
  });

  test("up below the threshold is a click: gesture closed, no drop, click kept", () => {
    const { g, env, s } = setup();
    s.up();
    expect(g.close).toHaveBeenCalled();
    expect(env.drop).not.toHaveBeenCalled();
    expect(env.suppressClick).not.toHaveBeenCalled();
  });
});

describe("hit-testing", () => {
  test("from cached rects", () => {
    expect(hitTest(RECTS, 10, 10)).toBe("draft");
    expect(hitTest(RECTS, 900, 599)).toBe("in-progress");
    expect(hitTest(RECTS, 278, 10)).toBe(null);
    expect(hitTest(RECTS, 10, 700)).toBe(null);
  });

  test("rects read at lift and on rescan, not per move", () => {
    const { env, s } = setup();
    s.move(310, 100);
    s.move(20, 100);
    expect(env.rects).toHaveBeenCalledOnce();
    s.rescan();
    expect(env.rects).toHaveBeenCalledTimes(2);
  });

  test("drop hands the column under the pointer, suppresses the click, keeps the lift until it resolves", async () => {
    const { g, env, s } = setup(TARGETS);
    let resolve = () => {};
    env.drop.mockReturnValue(new Promise<void>((r) => (resolve = r)));
    s.move(310, 100);
    s.move(20, 100);
    s.up();
    expect(env.drop).toHaveBeenCalledWith(g, "draft");
    expect(env.suppressClick).toHaveBeenCalledOnce();
    expect(highlight.get()).toBe(null);
    expect(env.end).not.toHaveBeenCalled(); // lifted card + wait cursor while the drop resolves
    expect(env.wait).toHaveBeenLastCalledWith(true);
    resolve();
    await new Promise((r) => setTimeout(r, 0));
    expect(env.end).toHaveBeenCalledOnce();
    expect(g.close).not.toHaveBeenCalled();
  });

  test("drop outside every column passes null", () => {
    const { env, s } = setup(TARGETS);
    s.move(310, 700);
    s.up();
    expect(env.drop).toHaveBeenCalledWith(expect.anything(), null);
  });
});

describe("cancel paths", () => {
  test("cancel while dragging: no drop, gesture closed, click suppressed", () => {
    const { g, env, s } = setup(TARGETS);
    s.move(310, 100);
    s.cancel();
    s.up();
    expect(env.drop).not.toHaveBeenCalled();
    expect(g.close).toHaveBeenCalledOnce();
    expect(env.end).toHaveBeenCalledOnce();
    expect(env.suppressClick).toHaveBeenCalledOnce();
    expect(highlight.get()).toBe(null);
  });

  test("a failed moves read cancels the drag", () => {
    const { g, env, s } = setup();
    s.move(310, 100);
    g.failed = true;
    g.emit();
    expect(env.end).toHaveBeenCalledOnce();
    expect(g.close).toHaveBeenCalledOnce();
    s.up();
    expect(env.drop).not.toHaveBeenCalled();
  });

  test("cursor waits until targets arrive", () => {
    const { g, env, s } = setup();
    s.move(310, 100);
    expect(env.wait).toHaveBeenLastCalledWith(true);
    expect(highlight.get()?.targets).toBe(null);
    g.targets = TARGETS;
    g.emit();
    expect(env.wait).toHaveBeenLastCalledWith(false);
    expect(highlight.get()?.targets).toBe(TARGETS);
  });

  test("highlight changes only on a column crossing", () => {
    const { s } = setup(TARGETS);
    s.move(310, 100);
    const h = highlight.get();
    s.move(320, 120);
    expect(highlight.get()).toBe(h);
    s.move(20, 120);
    expect(highlight.get()).not.toBe(h);
    expect(highlight.get()?.over).toBe("draft");
  });
});

describe("highlight classification", () => {
  const h = (over: Status | null, targets: Target[] | null = TARGETS): Highlight => ({
    from: "planned",
    targets,
    over,
  });

  test("allowed columns accent with a back or forward hint", () => {
    expect(columnState(h(null), "draft")).toEqual({
      kind: "allowed",
      text: "Drop to move back to Draft",
    });
    expect(columnState(h(null), "abandoned")).toEqual({
      kind: "allowed",
      text: "Drop to move to Abandoned",
    });
    expect(dropHint("draft", "planned")).toBe("Drop to move to Planned");
  });

  test("rejected text only on the hovered column", () => {
    expect(columnState(h(null), "in-progress")).toBe(null);
    expect(columnState(h("draft"), "in-progress")).toBe(null);
    expect(columnState(h("in-progress"), "in-progress")).toEqual({
      kind: "rejected",
      text: "Needs an assignee.",
    });
  });

  test("unreachable, own column, loading and idle stay unchanged", () => {
    expect(columnState(h("qa"), "qa")).toBe(null);
    expect(columnState(h("planned"), "planned")).toBe(null);
    expect(columnState(h("draft", null), "draft")).toBe(null);
    expect(columnState(null, "draft")).toBe(null);
  });
});

describe("move UI loader", () => {
  test("memoised while pending or loaded", async () => {
    const load = vi.fn(() => Promise.resolve(1));
    const get = memo(load);
    expect(get()).toBe(get());
    await expect(get()).resolves.toBe(1);
    expect(load).toHaveBeenCalledOnce();
  });

  test("a rejection clears the memo, the next call fetches again", async () => {
    const load = vi.fn().mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce(2);
    const get = memo(load);
    await expect(get()).rejects.toThrow("offline");
    await expect(get()).resolves.toBe(2);
    expect(load).toHaveBeenCalledTimes(2);
  });
});

describe("click blocker", () => {
  const click = (t: EventTarget) => {
    const e = new Event("click", { cancelable: true });
    t.dispatchEvent(e);
    return e.defaultPrevented;
  };

  test("blocks the gesture's click even after a later task, then only that one", async () => {
    const t = new EventTarget();
    blockClick(t);
    await new Promise((ok) => setTimeout(ok, 10));
    expect(click(t)).toBe(true);
    expect(click(t)).toBe(false);
  });

  test("a new pointerdown or keydown lifts it when no click came", () => {
    for (const type of ["pointerdown", "keydown"]) {
      const t = new EventTarget();
      blockClick(t);
      t.dispatchEvent(new Event(type));
      expect(click(t)).toBe(false);
    }
  });
});
