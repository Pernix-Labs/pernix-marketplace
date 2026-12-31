import { useEffect, useRef, useState } from "preact/hooks";
import type { ProjectView } from "../api";
import type { Fail, Result } from "../client/http";
import { onResync } from "../live";
import * as api from "./api";

export { refusal } from "./text";

export type ProjectReadError = { kind: "key" } | { kind: "failed" };

export const readError = (f: Fail): ProjectReadError =>
  f.type === "api" &&
  f.error.kind === "bad-request" &&
  "bad-request" in f.error.detail &&
  f.error.detail["bad-request"].field === "project"
    ? { kind: "key" }
    : { kind: "failed" };

export type ProjectReader = { now(): Promise<ProjectView | null>; close(): void };

/** D3: reads now, on a `px-project` frame for `name` and on resync. No poll; the latest read wins. */
export function projectReader(
  name: string,
  onResult: (r: Result<ProjectView>) => void,
  onFrame: () => void,
  read: (name: string) => Promise<Result<ProjectView>> = api.read,
): ProjectReader {
  let alive = true;
  let gen = 0;
  const now = async () => {
    const at = ++gen;
    const r = await read(name).catch(
      (): Result<ProjectView> => ({ ok: false, fail: { type: "network" } }),
    );
    if (alive && at === gen) onResult(r);
    return r.ok ? r.value : null;
  };
  const frame = (e: Event) => {
    let p: unknown;
    try {
      p = JSON.parse((e as MessageEvent<string>).data).project;
    } catch {
      return;
    }
    if (p !== name) return;
    onFrame();
    void now();
  };
  addEventListener("px-project", frame);
  const offResync = onResync(() => void now());
  void now();
  return {
    now,
    close() {
      alive = false;
      removeEventListener("px-project", frame);
      offResync();
    },
  };
}

type State = {
  view: ProjectView | null;
  error: ProjectReadError | null;
  loading: boolean;
  frame: number;
};

export function useProject(name: string) {
  const [s, set] = useState<State>({ view: null, error: null, loading: true, frame: 0 });
  const reader = useRef<ProjectReader | null>(null);
  useEffect(() => {
    if (!name) return;
    set((x) => ({ ...x, view: null, error: null, loading: true }));
    const r = projectReader(
      name,
      (res) =>
        set((x) =>
          res.ok
            ? { ...x, view: res.value, error: null, loading: false }
            : { ...x, error: readError(res.fail), loading: false },
        ),
      () => set((x) => ({ ...x, frame: x.frame + 1 })),
    );
    reader.current = r;
    return r.close;
  }, [name]);
  return { ...s, reread: () => reader.current?.now() ?? Promise.resolve(null) };
}
