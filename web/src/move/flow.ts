import type { CommandKind, ItemView, Needs, PreconditionReport, Status } from "../api";
import * as client from "../client/routes";
import { subscribe } from "../live";
import { store } from "../store";
import { statusLabel } from "../text/labels";
import { ruleText, targetHint } from "../text/rules";
import { toast } from "../ui/toasts";
import { commandFor, type MoveInput } from "./needs";
import * as optimistic from "./optimistic";

export type Target =
  | { to: Status; kind: "allowed"; needs: Needs; hint: string }
  | { to: Status; kind: "rejected"; text: string };
export type Gesture = {
  id: string;
  from: Status;
  targets: Target[] | null;
  /** The item from the same read; Override and Failed reuse it instead of a second GET. */
  item: ItemView | null;
  /** The moves read failed; the gesture should end (toast already shown). */
  failed: boolean;
  sub(fn: () => void): () => void;
  close(): void;
};

/** Latest move result for the polite live region (R4.11). */
export const announcement = store("");

/** Only code that reads `moves` (DS2 seam: when `BoardEntry` carries `moves`, only this changes). */
export function targetsOf(item: ItemView): Target[] {
  return item.moves.flatMap((m): Target[] => {
    const v = m.verdict;
    if (v === "unreachable") return [];
    if ("allowed" in v)
      return [
        {
          to: m.to,
          kind: "allowed",
          needs: v.allowed.needs,
          hint: targetHint(m.to, v.allowed.needs),
        },
      ];
    return [{ to: m.to, kind: "rejected", text: ruleText(v.rejected.error, { item }) }];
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
export type Seed = { item: ItemView; onApplied(v: ItemView): void };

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
      off();
      subs.clear();
    },
  };
  const s: Inner = { reading: Promise.resolve(), sends: new Map(), seed };
  inner.set(g, s);
  if (seed) {
    g.item = seed.item;
    g.targets = targetsOf(seed.item);
    return g;
  }
  // shortcut: one read per event, the latest wins; coalesce if bursts of events show up in perf.
  const read = () => {
    const p: Promise<void> = loadTargets(id, from).then((t) => {
      if (p !== s.reading || g.failed) return;
      g.targets = t?.targets ?? null;
      g.item = t?.item ?? null;
      if (t === null) {
        g.failed = true;
        say(`Couldn't check where ${id} can move. Nothing changed.`);
      }
      for (const fn of [...subs]) fn();
    });
    s.reading = p;
  };
  off = subscribe((e) => {
    if (e.id.item === id && !g.failed) read();
  });
  read();
  return g;
}

function say(text: string) {
  announcement.set(text);
  toast("error", text);
}

export async function choose(
  g: Gesture,
  to: Status,
  input: MoveInput = {},
): Promise<{ failed: PreconditionReport } | undefined> {
  const s = inner.get(g);
  if (!s) return;
  for (let p = s.reading; ; p = s.reading) {
    await p;
    if (p === s.reading) break;
  }
  const t = g.targets?.find((x) => x.to === to);
  if (g.failed || to === g.from || t?.kind !== "allowed") return;
  const body = commandFor(to, t.needs, input);
  const k = JSON.stringify(body);
  const send = s.sends.get(k) ?? client.action(client.command);
  s.sends.set(k, send);
  optimistic.sending(g.id, to);
  const r = await send(g.id, body);
  if (r.ok) {
    optimistic.sent(g.id);
    if (s.seed && r.value.itemView) s.seed.onApplied(r.value.itemView);
    announcement.set(`Moved ${g.id} to ${statusLabel(to)}.`);
    return;
  }
  optimistic.rollback(g.id);
  const f = r.fail;
  if (f.type === "api" && f.error.kind === "auth") return; // shell shows Session ended
  if (f.type === "api" && "rule" in f.error.detail) {
    const rule = f.error.detail.rule;
    if (typeof rule === "object" && "preconditions" in rule) {
      announcement.set(`Can't move to ${statusLabel(to)}.`);
      return { failed: rule.preconditions };
    }
    say(ruleText(rule));
    return;
  }
  say(`Couldn't move ${g.id}. Nothing changed.`);
}
