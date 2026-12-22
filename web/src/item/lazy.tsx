import "./lazy.css";
import { createContext } from "preact";
import { lazyPage, useSkeletonFocus } from "../pages/lazy";
import { Skeleton } from "../ui/Skeleton";

/** True when the item renders inside the board dialog, not its own page. */
export const InDialog = createContext(false);

export { ItemLoadError, takeSkeletonFocus } from "../pages/lazy";

export function ItemSkeleton({ id }: { id: string }) {
  const h1 = useSkeletonFocus();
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

const item = lazyPage(
  () => import("./ItemPage"),
  (m) => m.ItemPage,
  { skeleton: (p) => <ItemSkeleton id={p.id} />, failed: "Can't load this item" },
);
export const { load: loadItem, prefetch: prefetchItem, Route: ItemRoute } = item;
