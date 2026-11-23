import "./lazy.css";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { Params } from "../routes";
import { Button } from "../ui/Button";
import { ErrorPage } from "../ui/ErrorPage";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";

type Mod = typeof import("./ItemPage");
let memo: Promise<Mod> | null = null;
let prefetched = false;

/** DS18: memoised chunk load; a rejection clears the memo so the next call fetches again. */
export function loadItem(): Promise<Mod> {
  if (!memo) {
    const p = import("./ItemPage");
    memo = p;
    p.catch(() => {
      if (memo === p) memo = null;
    });
  }
  return memo;
}

/** DS19: the first call starts the load, later calls do nothing; failure is swallowed. */
export function prefetchItem(): void {
  if (prefetched) return;
  prefetched = true;
  loadItem().catch(() => {});
}

let skeletonFocus = false;
export function takeSkeletonFocus(): boolean {
  const had = skeletonFocus;
  skeletonFocus = false;
  return had;
}

export function ItemSkeleton({ id }: { id: string }) {
  const h1 = useRef<HTMLHeadingElement>(null);
  // Cleanup runs while the node is still in the document.
  useLayoutEffect(
    () => () => {
      if (h1.current && h1.current === document.activeElement) skeletonFocus = true;
    },
    [],
  );
  return (
    <div class="px-item" aria-busy="true">
      <h1 ref={h1} class="px-sr-only" tabindex={-1}>
        {id}
      </h1>
      <div class="px-item__skel">
        <Skeleton />
        <Skeleton />
      </div>
      <div class="px-panel px-item__skelcard">
        <Skeleton />
        <Skeleton />
        <Skeleton />
      </div>
    </div>
  );
}

export function ItemLoadError({
  onRetry,
  title = "Can't load this item",
}: {
  onRetry(): void;
  title?: string;
}) {
  const mobile = useMobile();
  return (
    <div class="px-item px-item--center">
      <h1 class="px-sr-only" tabindex={-1}>
        {title}
      </h1>
      <ErrorPage
        title={title}
        size={mobile ? "mobile" : "desktop"}
        action={
          <Button variant="secondary" size={mobile ? "touch" : "md"} onClick={onRetry}>
            Retry
          </Button>
        }
      />
    </div>
  );
}

export function ItemRoute({ params }: { params: Params }) {
  const [s, setS] = useState<{ mod: Mod | null; failed: boolean }>({ mod: null, failed: false });
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let alive = true;
    loadItem().then(
      (mod) => alive && setS({ mod, failed: false }),
      () => alive && setS({ mod: null, failed: true }),
    );
    return () => {
      alive = false;
    };
  }, [attempt]);
  if (s.mod) return <s.mod.ItemPage params={params} />;
  if (s.failed)
    return (
      <ItemLoadError
        onRetry={() => {
          setS({ mod: null, failed: false });
          setAttempt((n) => n + 1);
        }}
      />
    );
  return <ItemSkeleton id={params.id} />;
}
