import type { ComponentType, VNode } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { Params } from "../routes";
import { track } from "../store";
import { Button } from "../ui/Button";
import { ErrorPage } from "../ui/ErrorPage";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";

let skeletonFocus = false;
export function takeSkeletonFocus(): boolean {
  const had = skeletonFocus;
  skeletonFocus = false;
  return had;
}

// Cleanup runs while the node is still in the document.
export function useSkeletonFocus() {
  const h1 = useRef<HTMLHeadingElement>(null);
  useLayoutEffect(
    () => () => {
      if (h1.current && h1.current === document.activeElement) skeletonFocus = true;
    },
    [],
  );
  return h1;
}

export function PageSkeleton({ title }: { title: string }) {
  const h1 = useSkeletonFocus();
  return (
    <div class="px-item" aria-busy="true">
      <h1 ref={h1} class="px-sr-only" tabindex={-1}>
        {title}
      </h1>
      <Skeleton />
      <Skeleton />
      <Skeleton />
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

type Page = ComponentType<{ params: Params }>;

/** Memoised chunk load (a rejection clears the memo so the next call fetches again); prefetch once, failure swallowed. */
export function loader<M>(imp: () => Promise<M>) {
  let memo: Promise<M> | null = null;
  let prefetched = false;
  const load = (): Promise<M> => {
    if (!memo) {
      const p = track(imp());
      memo = p;
      p.catch(() => {
        if (memo === p) memo = null;
      });
    }
    return memo;
  };
  const prefetch = () => {
    if (prefetched) return;
    prefetched = true;
    load().catch(() => {});
  };
  return { load, prefetch };
}

/** DS1: `loader` plus a route showing the skeleton (a string is the PageSkeleton title), the load error with Retry, or the page. */
export function lazyPage<M>(
  imp: () => Promise<M>,
  pick: (m: M) => Page,
  {
    skeleton = "",
    failed = "Can't load this page",
  }: { skeleton?: string | ((p: Params) => VNode); failed?: string } = {},
) {
  const { load, prefetch } = loader(imp);
  function Route({ params }: { params: Params }) {
    const [s, setS] = useState<{ mod: M | null; failed: boolean }>({ mod: null, failed: false });
    const [attempt, setAttempt] = useState(0);
    useEffect(() => {
      let alive = true;
      load().then(
        (mod) => alive && setS({ mod, failed: false }),
        () => alive && setS({ mod: null, failed: true }),
      );
      return () => {
        alive = false;
      };
    }, [attempt]);
    if (s.mod) {
      const P = pick(s.mod);
      return <P params={params} />;
    }
    if (s.failed)
      return (
        <ItemLoadError
          title={failed}
          onRetry={() => {
            setS({ mod: null, failed: false });
            setAttempt((n) => n + 1);
          }}
        />
      );
    return typeof skeleton === "string" ? <PageSkeleton title={skeleton} /> : skeleton(params);
  }
  return { load, prefetch, Route };
}
