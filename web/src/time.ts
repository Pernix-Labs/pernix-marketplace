import { useEffect, useState } from "preact/hooks";

const MIN = 60_000;

/** Compact age of `ms` at `now` (DS13): "now", "<n>m", "<n>h", "<n>d". */
export function age(ms: number, now: number): string {
  const m = Math.floor((now - ms) / MIN);
  if (m < 1) return "now";
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  return h < 24 ? `${h}h` : `${Math.floor(h / 24)}d`;
}

const pad = (n: number) => String(n).padStart(2, "0");

export function hhmm(ms: number): string {
  const d = new Date(ms);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

const subs = new Set<(now: number) => void>();
let timer: ReturnType<typeof setInterval> | undefined;

/** Calls `fn` with the time every 60 s; the shared interval runs only while someone is subscribed. */
export function tick(fn: (now: number) => void): () => void {
  subs.add(fn);
  timer ??= setInterval(() => {
    const t = Date.now();
    for (const f of subs) f(t);
  }, MIN);
  return () => {
    subs.delete(fn);
    if (subs.size === 0) {
      clearInterval(timer);
      timer = undefined;
    }
  };
}

/** Current time for ages, refreshed by `tick` while mounted. */
export function useNow(): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => tick(setNow), []);
  return now;
}
