import type { ComponentType } from "preact";
import { useEffect, useState } from "preact/hooks";
import type { EventView, ItemView } from "../api";
import { loader } from "../pages/lazy";
import { Button } from "../ui/Button";
import { ErrorPage } from "../ui/ErrorPage";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";

export type PartProps = {
  view: ItemView;
  set(v: ItemView, e?: EventView[]): void;
  fresh(read?: boolean): Promise<ItemView | null>;
  /** Attachment id on `/items/:id/attachments/:at`. */
  at?: string;
};
type Mod = Record<string, ComponentType<PartProps>>;
export type Part<M = Mod> = { name: string; load(): Promise<M>; prefetch(): void };

export const part = <M = Mod>(name: string, imp: () => Promise<M>): Part<M> => ({
  name,
  ...loader(imp),
});

export const threads = part("ThreadsTab", () => import("../threads/ThreadsTab"));
export const attachments = part("AttachmentsCard", () => import("../attach/AttachmentsCard"));
export const docs = part("DocsTab", () => import("../docs/DocsTab"));
export const reports = part("ReportsTab", () => import("../reports/ReportsTab"));
export const annotate = part("AnnotateView", () => import("../annotate/AnnotateView"));
export const stages = part("Stages", () => import("./stages"));
export const changes = part("Changes", () => import("./changes"));
export const assign = part("AssignTab", () => import("../assign/AssignTab"));
export const roleAgents = part("RoleAgents", () => import("./RoleAgents"));
export const expertChats = part("ExpertChats", () => import("./ExpertChats"));
export const experts = part("Experts", () => import("./Experts"));
export const descriptionNotes = part(
  "DescriptionNotes",
  () => import("../annotate/DescriptionNotes"),
);

/** DS1 gesture loader: the chunk loads on the gesture; a failure stays until Retry runs it again. */
export function useGesture<M>(p: Part<M>) {
  const [m, setM] = useState<M | "failed" | null>(null);
  const run = () => p.load().then(setM, () => setM("failed"));
  return [m, run, () => setM(null)] as const;
}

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
  // An alert: route focus may stay put, so the failure is announced.
  if (s.err)
    return (
      <div role="alert">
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
      </div>
    );
  return (
    <div class="px-panel" aria-busy="true">
      <Skeleton />
      <Skeleton />
    </div>
  );
}
