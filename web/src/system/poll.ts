import { useEffect, useRef, useState } from "preact/hooks";
import type { SystemStatus } from "../api";
import * as client from "../client/routes";
import { POLL_MS } from "./model";

export type Got = { s: SystemStatus; at: number };

/** D9 + design gate ruling: read every 5 s only while mounted, visible and focused; never in the background. */
export function usePoll(): [Got | null, boolean, () => void, () => void] {
  const [got, setGot] = useState<Got | null>(null);
  const [failed, setFailed] = useState(false);
  const now = useRef<(changed: boolean) => void>(() => {});
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let busy = false;
    let again = false;
    let alive = true;
    const shown = () => document.visibilityState === "visible" && document.hasFocus();
    let active = shown();
    const stop = () => {
      clearTimeout(timer);
      timer = undefined;
    };
    const run = async () => {
      stop();
      busy = true;
      again = false;
      const r = await client.system();
      busy = false;
      if (!alive) return;
      // This answer may be older than the change the caller made.
      if (again) return void run();
      if (r.ok) setGot({ s: r.value, at: Date.now() });
      setFailed(!r.ok);
      if (active) timer = setTimeout(run, POLL_MS);
    };
    const resume = () => {
      active = shown();
      if (active && !busy && timer === undefined) void run();
    };
    const pause = () => {
      active = false;
      stop();
    };
    const vis = () => (document.visibilityState === "visible" ? resume() : pause());
    now.current = (changed) => {
      if (!busy) void run();
      else if (changed) again = true;
    };
    document.addEventListener("visibilitychange", vis);
    addEventListener("focus", resume);
    addEventListener("blur", pause);
    resume();
    return () => {
      alive = false;
      stop();
      document.removeEventListener("visibilitychange", vis);
      removeEventListener("focus", resume);
      removeEventListener("blur", pause);
    };
  }, []);
  return [got, failed, () => now.current(false), () => now.current(true)];
}
