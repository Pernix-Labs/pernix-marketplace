import { useEffect, useRef } from "preact/hooks";
import type { PostView, ThreadView } from "../api";
import { markRead } from "../client/threads";
import { store } from "../store";

// R2: the only reader of `.unread`; served flags minus daemon-confirmed marks, page-lifetime only (C3).
const confirmed = new Map<string, string>(); // `${item}/${thread}` -> post id
export const marks = store(0);

const at = (t: ThreadView, id: string | undefined) => t.posts.findIndex((p) => p.id === id);
const markAt = (item: string, t: ThreadView) => at(t, confirmed.get(`${item}/${t.id}`));

export const unreadPost = (item: string, t: ThreadView, p: PostView) =>
  p.unread === true && at(t, p.id) > markAt(item, t);

export const unreadThread = (item: string, t: ThreadView) =>
  t.unread === true && t.posts.some((p) => unreadPost(item, t, p));

/** R2.10: keeps the later of the confirmed mark and `upTo`; an older or repeated `upTo` changes nothing. */
export function confirm(item: string, t: ThreadView, upTo: string): void {
  if (at(t, upTo) <= markAt(item, t)) return;
  confirmed.set(`${item}/${t.id}`, upTo);
  marks.set(marks.get() + 1);
}

type Opts = { first: boolean; visible: boolean; online: boolean; inflight: boolean };

export function markTarget(item: string, t: ThreadView, o: Opts): string | null {
  if (!o.online || o.inflight || !unreadThread(item, t) || (!o.first && !o.visible)) return null;
  return t.posts.at(-1)?.id ?? null;
}

export function useMarkRead(item: string, t: ThreadView, online: boolean): ReadonlySet<string> {
  const s = useRef({
    t,
    online,
    first: true,
    busy: false,
    deferred: false,
    gone: false,
    held: new Set<string>(),
  }).current;
  s.t = t;
  s.online = online;
  for (const p of t.posts) if (unreadPost(item, t, p)) s.held.add(p.id);
  const run = () => {
    const visible = document.visibilityState === "visible";
    const o = { first: s.first, visible, online: s.online, inflight: s.busy };
    const up = markTarget(item, s.t, o);
    s.first = false;
    // R2.5: an arrival while hidden waits for visibilitychange.
    s.deferred = !visible && !up;
    if (!up) return;
    s.busy = true;
    void markRead(item, s.t.id, up).then((r) => {
      s.busy = false;
      if (r.ok) confirm(item, s.t, r.value.upTo);
      // R2.9: a failure is not retried; only a post that arrived during the flight is.
      if (!s.gone && s.t.posts.at(-1)?.id !== up) run();
    });
  };
  useEffect(() => {
    const vis = () => s.deferred && document.visibilityState === "visible" && run();
    document.addEventListener("visibilitychange", vis);
    return () => {
      s.gone = true;
      document.removeEventListener("visibilitychange", vis);
    };
  }, []);
  useEffect(run, [t, online]);
  return s.held;
}
