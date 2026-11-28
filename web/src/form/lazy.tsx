import { ItemSkeleton } from "../item/lazy";
import { lazyPage } from "../pages/lazy";

const form = lazyPage(
  () => import("./FormPage"),
  (m) => m.FormPage,
  { skeleton: (p) => <ItemSkeleton id={p.id ? `Edit ${p.id}` : "New item"} /> },
);
export const { load: loadForm, prefetch: prefetchForm, Route: FormRoute } = form;
