import { useEffect, useRef, useState } from "preact/hooks";
import type { Fail, Result } from "../client/http";
import { newKey } from "../client/key";
import type { Seg } from "../text/labels";
import { type RuleCtx, ruleSegs } from "../text/rules";
import { retryOnce } from "./model";

const SAVED_MS = 4000;

type Kind = "kept" | "lost" | "alone";
export type Phase<T> =
  | { k: "saving" | "saved"; v: T }
  | { k: "failed"; v: T; why: Seg[]; kind: Kind }
  | null;

export function failedText({ why, kind }: { why: Seg[]; kind: Kind }, still: string): Seg[] {
  if (kind === "lost") return ["Can't reach pernixd. The change may have been saved."];
  if (kind === "alone") return why;
  const end = why[why.length - 1];
  return [...why, typeof end === "string" && end.endsWith(".") ? " " : ". ", still];
}

export function useSave<V, T>(s: {
  write(v: T, key: string): Promise<Result<V>>;
  read(): Promise<Result<V>>;
  of(view: V): T;
  refused(f: Fail): Seg[] | null;
  ended(view: V | null): void;
  ctx?: RuleCtx;
}) {
  const [phase, setPhase] = useState<Phase<T>>(null);
  const busy = useRef(false);
  const clear = () => setPhase(null);
  // A timer, not a CSS animation: base.css stops animations for reduced motion and "Saved" would stay.
  useEffect(() => {
    if (phase?.k !== "saved") return;
    const t = setTimeout(clear, SAVED_MS);
    return () => clearTimeout(t);
  }, [phase]);

  const settle = async (v: T): Promise<Phase<T>> => {
    const fail = (why: Seg[], kind: Kind): Phase<T> => ({ k: "failed", v, why, kind });
    const key = newKey();
    const r = await retryOnce(() => s.write(v, key));
    if (r.ok) {
      s.ended(r.value);
      return { k: "saved", v };
    }
    const f = r.fail;
    if (f.type === "network" || f.type === "offline") {
      const now = await s.read();
      s.ended(now.ok ? now.value : null);
      if (!now.ok) return fail([], "lost");
      return s.of(now.value) === v ? { k: "saved", v } : fail(["Couldn't save."], "kept");
    }
    s.ended(null);
    const alone = s.refused(f);
    if (alone) return fail(alone, "alone");
    const rule = f.type === "api" && "rule" in f.error.detail ? f.error.detail.rule : null;
    return fail(
      rule
        ? ruleSegs(rule, s.ctx, f.type === "api" ? f.error.message : undefined)
        : ["Couldn't save."],
      "kept",
    );
  };
  const send = async (v: T) => {
    if (busy.current) return;
    busy.current = true;
    setPhase({ k: "saving", v });
    setPhase(await settle(v));
    busy.current = false;
  };
  return [phase, clear, send, busy] as const;
}
