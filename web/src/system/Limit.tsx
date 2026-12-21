import type { ComponentChildren } from "preact";
import type { InProgressView } from "../api";
import { limit, setLimit } from "../client/assign";
import { NumberSetting } from "./NumberSetting";

export const LIMIT_NAME = "In-progress limit";

export function Limit({
  view,
  mobile,
  loading = false,
  onSet,
  children,
}: {
  view: InProgressView | undefined;
  mobile: boolean;
  loading?: boolean;
  onSet(v: InProgressView): void;
  children?: ComponentChildren;
}) {
  const count = view ? ` Now: ${view.count}.` : "";
  return NumberSetting<InProgressView>({
    id: "px-set-limit",
    name: LIMIT_NAME,
    help: `The foreman starts new items while agents specify or build fewer than this.${count}`,
    still: "The limit",
    current: view?.limit,
    loading,
    mobile,
    ctx: { limit: true },
    write: (n, key) => setLimit({ inProgressLimit: n }, key),
    read: limit,
    of: (v) => v.limit,
    onSaved: onSet,
    children,
  });
}
