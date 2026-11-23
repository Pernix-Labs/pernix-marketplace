import { useEffect, useState } from "preact/hooks";
import { ItemLoadError, ItemSkeleton } from "../item/lazy";
import type { Params } from "../routes";

type Mod = typeof import("./FormPage");
let memo: Promise<Mod> | null = null;
let prefetched = false;

/** DS1: memoised chunk load; a rejection clears the memo so the next call fetches again. */
export function loadForm(): Promise<Mod> {
  if (!memo) {
    const p = import("./FormPage");
    memo = p;
    p.catch(() => {
      if (memo === p) memo = null;
    });
  }
  return memo;
}

/** DS1: the first call starts the load, later calls do nothing; failure is swallowed. */
export function prefetchForm(): void {
  if (prefetched) return;
  prefetched = true;
  loadForm().catch(() => {});
}

export function FormRoute({ params }: { params: Params }) {
  const [s, setS] = useState<{ mod: Mod | null; failed: boolean }>({ mod: null, failed: false });
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let alive = true;
    loadForm().then(
      (mod) => alive && setS({ mod, failed: false }),
      () => alive && setS({ mod: null, failed: true }),
    );
    return () => {
      alive = false;
    };
  }, [attempt]);
  if (s.mod) return <s.mod.FormPage params={params} />;
  if (s.failed)
    return (
      <ItemLoadError
        title="Can't load this page"
        onRetry={() => {
          setS({ mod: null, failed: false });
          setAttempt((n) => n + 1);
        }}
      />
    );
  return <ItemSkeleton id={params.id ? `Edit ${params.id}` : "New item"} />;
}
