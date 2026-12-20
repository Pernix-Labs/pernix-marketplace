import type { ComponentType } from "preact";
import type { MessageKind } from "../api";
import { ItemSkeleton } from "../item/lazy";
import { lazyPage } from "../pages/lazy";
import { store } from "../store";
import { toast } from "../ui/toasts";

const form = lazyPage(
  () => import("./FormPage"),
  (m) => m.FormPage,
  { skeleton: (p) => <ItemSkeleton id={p.id ? `Edit ${p.id}` : "New item"} /> },
);
export const { load: loadForm, prefetch: prefetchForm, Route: FormRoute } = form;

export const messageDialog = store<{
  kind: MessageKind;
  View: ComponentType<{ kind: MessageKind }>;
} | null>(null);

export const openMessage = (kind: MessageKind) =>
  loadForm().then(
    (m) => m.openMessage(kind),
    () => toast("error", "Can't open the dialog. Try again."),
  );
