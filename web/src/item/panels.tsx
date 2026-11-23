import type { ComponentType } from "preact";
import { useEffect, useState } from "preact/hooks";
import type { ItemView } from "../api";
import { Button } from "../ui/Button";
import { ErrorPage } from "../ui/ErrorPage";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";

export type PartProps = { view: ItemView };
type Mod = Record<string, ComponentType<PartProps>>;
export type Part = { name: string; load(): Promise<Mod>; prefetch(): void };

/** DS1: memoised chunk load (memo cleared on rejection, like item/lazy.tsx); prefetch once, failure swallowed. */
export function part(name: string, imp: () => Promise<Mod>): Part {
  let memo: Promise<Mod> | null = null;
  let prefetched = false;
  const load = () => {
    if (!memo) {
      const p = imp();
      memo = p;
      p.catch(() => {
        if (memo === p) memo = null;
      });
    }
    return memo;
  };
  return {
    name,
    load,
    prefetch() {
      if (prefetched) return;
      prefetched = true;
      load().catch(() => {});
    },
  };
}

export const threads = part("ThreadsTab", () => import("../threads/ThreadsTab"));
export const attachments = part("AttachmentsCard", () => import("../attach/AttachmentsCard"));
export const prefetchThreads = () => threads.prefetch();

export function Panel({ of, props, failed }: { of: Part; props: PartProps; failed: string }) {
  const mobile = useMobile();
  const [s, setS] = useState<{ C: ComponentType<PartProps> | null; err: boolean }>({
    C: null,
    err: false,
  });
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let alive = true;
    of.load().then(
      (m) => alive && setS({ C: m[of.name], err: false }),
      () => alive && setS({ C: null, err: true }),
    );
    return () => {
      alive = false;
    };
  }, [of, attempt]);
  if (s.C) return <s.C {...props} />;
  if (s.err)
    return (
      <ErrorPage
        title={failed}
        size={mobile ? "mobile" : "desktop"}
        action={
          <Button
            variant="secondary"
            size={mobile ? "touch" : "md"}
            onClick={() => {
              setS({ C: null, err: false });
              setAttempt((n) => n + 1);
            }}
          >
            Retry
          </Button>
        }
      />
    );
  return (
    <div class="px-panel" aria-busy="true">
      <Skeleton />
      <Skeleton />
    </div>
  );
}
