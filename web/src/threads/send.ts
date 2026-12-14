import type { EventView, ItemView, NewAttachment, ThreadView } from "../api";
import { command } from "../client/routes";
import { type Store, store } from "../store";
import type { Seg } from "../text/labels";
import { ruleSegs } from "../text/rules";

/** DS5: an unsent post. `thread` is a thread id or "new"; `key` is reused by every retry. */
export type Pending = {
  key: string;
  thread: string;
  body: string;
  needsReply: boolean;
  images: NewAttachment[];
  state: "sending" | "failed";
  at: number;
  title?: string;
};

export type Io = {
  view: ItemView;
  set: (v: ItemView, e?: EventView[]) => void;
  fresh: () => Promise<ItemView | null>;
};

export type Sent = { thread?: string; error?: Seg[]; field?: "title" };

// Page-lifetime memory only: nothing goes to browser storage (C3).
const stores = new Map<string, Store<Pending[]>>();

export function queue(item: string): Store<Pending[]> {
  let s = stores.get(item);
  if (!s) {
    s = store<Pending[]>([]);
    stores.set(item, s);
  }
  return s;
}

export function enqueue(item: string, p: Pending): void {
  queue(item).set([...queue(item).get(), p]);
}

export function pendingFor(item: string, thread: string): Pending[] {
  return queue(item)
    .get()
    .filter((p) => p.thread === thread);
}

export function dirty(item: string): boolean {
  return queue(item).get().length > 0;
}

export function patch(item: string, key: string, next: Pending | null): void {
  const s = queue(item);
  s.set(s.get().flatMap((p) => (p.key !== key ? [p] : next ? [next] : [])));
}

function openedThread(
  events: EventView[],
  before: ItemView,
  after: ItemView | null,
): string | undefined {
  for (const e of events) {
    const op = "op" in e.detail ? e.detail.op : null;
    if (op && typeof op === "object" && "thread-opened" in op) return op["thread-opened"].thread;
  }
  const old = new Set(before.threads.map((t) => t.id));
  return after?.threads.find((t) => !old.has(t.id))?.id;
}

/** Retry calls this again with the same `p`, so the key and body never change. */
export async function send(item: string, p: Pending, io: Io): Promise<Sent> {
  const before = io.view;
  const sending = { ...p, state: "sending" as const };
  if (
    queue(item)
      .get()
      .some((q) => q.key === p.key)
  )
    patch(item, p.key, sending);
  else enqueue(item, sending);
  const post = { body: p.body, needsReply: p.needsReply, images: p.images, cites: [] };
  const r = await command(
    item,
    p.thread === "new"
      ? { kind: "open-thread", ...post, ...(p.title ? { title: p.title } : {}) }
      : { kind: "reply", thread: p.thread, post },
    p.key,
  );
  if (r.ok) {
    patch(item, p.key, null);
    const { itemView, events } = r.value;
    if (itemView) io.set(itemView, events);
    const after = itemView ?? (await io.fresh());
    return p.thread === "new" ? { thread: openedThread(events, before, after) } : {};
  }
  const f = r.fail;
  if (f.type === "api" && f.status < 500 && f.status !== 401) {
    patch(item, p.key, null);
    const d = f.error.detail;
    const error = "rule" in d ? ruleSegs(d.rule, {}, f.error.message) : [f.error.message];
    const text = "rule" in d && typeof d.rule === "object" && "text" in d.rule ? d.rule.text : null;
    return text && Object.values(text)[0].field === "title" ? { error, field: "title" } : { error };
  }
  patch(item, p.key, { ...p, state: "failed" });
  return {};
}

/** An event re-read can land the real post before the 200 does. */
export function shownPending(thread: ThreadView, pending: Pending[]): Pending[] {
  return pending.filter(
    (p) => !thread.posts.some((r) => r.author === "human" && r.body === p.body && r.at >= p.at),
  );
}

/** Removes queued posts of `thread` whose real post has landed, so dirty() clears; returns them. */
export function landed(item: string, thread: ThreadView): Pending[] {
  const s = queue(item);
  const mine = s.get().filter((p) => p.thread === thread.id);
  const shown = shownPending(thread, mine);
  const gone = mine.filter((p) => !shown.includes(p));
  if (gone.length) s.set(s.get().filter((p) => !gone.includes(p)));
  return gone;
}
