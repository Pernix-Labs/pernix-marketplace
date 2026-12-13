import type {
  BoardEntry,
  CommandKind,
  EventView,
  ItemView,
  MoveView,
  Needs,
  Pre,
  PreconditionReport,
  Stage,
  Status,
} from "../api";
import * as client from "../client/routes";
import { live, onResync, subscribe } from "../live";
import { store } from "../store";
import { statusLabel } from "../text/labels";
import { ruleText, targetHint } from "../text/rules";
import { toast } from "../ui/toasts";
import { commandFor, type MoveInput } from "./needs";
import * as optimistic from "./optimistic";

export type Target =
  | { to: Status; kind: "allowed"; needs: Needs; hint: string; hold?: Stage }
  | { to: Status; kind: "rejected"; text: string; missing?: readonly Pre[] };
export type Gesture = {
  id: string;
  from: Status;
  targets: Target[] | null;
  /** The item from the moves read, or from `needItem` when targets came from the board entry; Override and Failed reuse it instead of a second GET. */
  item: ItemView | null;
  /** The moves read or `needItem` read failed; the gesture should end (toast already shown). */
  failed: boolean;
  closed?: boolean;
  need?: Promise<ItemView | null>;
  sub(fn: () => void): () => void;
  close(): void;
};

/** Latest move result for the polite live region (R4.11). */
export const announcement = store("");

/** Only code that reads `moves` (DS8 seam): from the item view or the board entry. */
export const targetsOf = (item: ItemView) => fromMoves(item.moves, item);
export const entryTargets = (e: BoardEntry) => fromMoves(e.moves ?? [], null, e.skips);

function fromMoves(moves: MoveView[], item: ItemView | null, skips?: Stage[]): Target[] {
  return moves.flatMap((m): Target[] => {
    const v = m.verdict;
    if (v === "unreachable") return [];
    if ("allowed" in v) {
      const { needs } = v.allowed;
      return [{ to: m.to, kind: "allowed", needs, hint: targetHint(m.to, needs) }];
    }
    const { error, needs } = v.rejected;
    // Engine: a held round cap is a rejection carrying needs.override.
    const p = typeof error === "object" && "preconditions" in error && error.preconditions.primary;
    if (needs.override && typeof p === "object" && "round-cap-reached" in p)
      return [
        {
          to: m.to,
          kind: "allowed",
          needs,
          hint: targetHint(m.to, needs),
          hold: p["round-cap-reached"].stage,
        },
      ];
    const missing =
      typeof error === "object" && "preconditions" in error
        ? error.preconditions.failed
        : undefined;
    return [{ to: m.to, kind: "rejected", text: ruleText(error, { item, skips }), missing }];
  });
}

export async function loadTargets(
  id: string,
  _from: Status,
): Promise<{ item: ItemView; targets: Target[] } | null> {
  const r = await client.item(id);
  if (!r.ok) return null;
  return { item: r.value, targets: targetsOf(r.value) };
}

/** Item page: targets from its own view, no GET, no own subscription (DS2, DS10). */
export type Seed = {
  item: ItemView;
  onApplied(v: ItemView, events: EventView[]): void;
  fresh?(): Promise<ItemView | null>;
};

type Inner = {
  reading: Promise<void>;
  sends: Map<string, (id: string, b: CommandKind) => ReturnType<typeof client.command>>;
  seed?: Seed;
};
const inner = new WeakMap<Gesture, Inner>();

export function beginMove(id: string, from: Status, seed?: Seed): Gesture {
  const subs = new Set<() => void>();
  let off = () => {};
  const g: Gesture = {
    id,
    from,
    targets: null,
    item: null,
    failed: false,
    sub(fn) {
      subs.add(fn);
      return () => subs.delete(fn);
    },
    close() {
      g.closed = true;
      off();
      subs.clear();
    },
  };
  const notify = () => {
    for (const fn of [...subs]) fn();
  };
  const s: Inner = { reading: Promise.resolve(), sends: new Map(), seed };
  inner.set(g, s);
  if (seed) {
    g.item = seed.item;
    g.targets = targetsOf(seed.item);
    return g;
  }
  // Entry moves are from the raw board; `from` may be optimistic, so a status mismatch reads the item.
  const entryOf = () => {
    const e = live.state.get().board?.entries.find((e) => e.id === id);
    return e?.moves && e.status === from ? e : undefined;
  };
  const entry = entryOf();
  if (entry) {
    g.targets = entryTargets(entry);
    off = live.state.sub(() => {
      const e = entryOf();
      if (e) {
        g.targets = entryTargets(e);
        notify();
      } else {
        off();
        readPath();
      }
    });
    return g;
  }
  readPath();
  return g;

  function readPath() {
    // shortcut: one read per event, the latest wins; coalesce if bursts of events show up in perf.
    // Once the gesture sends, its own move's `ev` must not read again (D15).
    const read = () => {
      if (g.failed || s.sends.size) return;
      const p: Promise<void> = loadTargets(id, from).then((t) => {
        if (p !== s.reading || g.failed || g.closed) return;
        g.targets = t?.targets ?? null;
        g.item = t?.item ?? null;
        if (t === null) {
          g.failed = true;
          say(unchecked(id));
        }
        notify();
      });
      s.reading = p;
    };
    const offEv = subscribe((e) => e.id.item === id && read());
    const offResync = onResync(read);
    off = () => {
      offEv();
      offResync();
    };
    read();
  }
}

export const unchecked = (id: string) => `Couldn't check where ${id} can move. Nothing changed.`;

export function say(text: string) {
  announcement.set(text);
  toast("error", text);
}

export async function current(g: Gesture): Promise<void> {
  const s = inner.get(g);
  if (!s) return;
  if (s.seed?.fresh) {
    const v = await s.seed.fresh();
    if (v && v !== g.item) {
      g.item = v;
      g.targets = targetsOf(v);
    }
    return;
  }
  for (let p = s.reading; ; p = s.reading) {
    await p;
    if (p === s.reading) break;
  }
}

export async function choose(
  g: Gesture,
  to: Status,
  input: MoveInput = {},
): Promise<{ failed: PreconditionReport } | undefined> {
  const s = inner.get(g);
  if (!s) return;
  await current(g);
  const t = g.targets?.find((x) => x.to === to);
  if (g.failed || to === g.from || t?.kind !== "allowed") return;
  const bodies = [commandFor(to, t.needs, input, t.hold)];
  // Engine commit_override: only in the held stage does it apply the backward move itself (T8/T10).
  if (t.hold) {
    if (g.need && !(await g.need)) return;
    const by = g.item && overrideMoves(g.item);
    if (by) to = by;
    else bodies.push(commandFor(to, t.needs, {}));
  }
  // A start request leaves the card where it is (DS8).
  const start = t.needs.assignee;
  for (const [i, body] of bodies.entries()) {
    const paint = i === bodies.length - 1 && !start;
    const k = JSON.stringify(body);
    const send = s.sends.get(k) ?? client.action(client.command);
    s.sends.set(k, send);
    const p = paint && optimistic.sending(g.id, to);
    let r = await send(g.id, body);
    // Unknown outcome: one retry with the same Idempotency-Key is safe (the daemon replays it).
    const lost = !r.ok && r.fail.type === "network";
    if (lost) r = await send(g.id, body);
    if (r.ok) {
      if (p) optimistic.sent(p);
      if (s.seed && r.value.itemView) s.seed.onApplied(r.value.itemView, r.value.events);
      continue;
    }
    if (p) optimistic.rollback(g.id, p);
    const f = r.fail;
    if (f.type === "api" && f.status === 401) return; // shell shows Session ended
    if (f.type === "api" && "rule" in f.error.detail) {
      const rule = f.error.detail.rule;
      if (typeof rule === "object" && "preconditions" in rule) {
        announcement.set(`Can't move to ${statusLabel(to)}.`);
        return { failed: rule.preconditions };
      }
      say(ruleText(rule, { item: g.item }, f.error.message));
      return;
    }
    const unknown = lost && f.type === "network";
    say(
      start
        ? unknown
          ? `Couldn't confirm the start request for ${g.id}.`
          : `Couldn't send the start request for ${g.id}. Nothing changed.`
        : unknown
          ? `Couldn't confirm the move of ${g.id}.`
          : `Couldn't move ${g.id}. Nothing changed.`,
    );
    return;
  }
  announcement.set(start ? `Start requested for ${g.id}.` : `Moved ${g.id} to ${statusLabel(to)}.`);
}

function overrideMoves({ status, review, qa }: ItemView): Status | null {
  const stage =
    status === "qa" && qa.heldSince !== null
      ? "qa"
      : review.heldSince !== null
        ? "code-review"
        : qa.heldSince !== null && "qa";
  return stage === status ? "in-progress" : null;
}
