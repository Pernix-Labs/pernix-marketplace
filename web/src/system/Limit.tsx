import type { InProgressView } from "../api";
import { setLimit } from "../client/assign";
import { NumberSetting } from "./NumberSetting";

export function Limit({
  view,
  mobile,
  onSet,
}: {
  view: InProgressView;
  mobile: boolean;
  onSet(v: InProgressView): void;
}) {
  return NumberSetting<InProgressView>({
    id: "px-sys-limit",
    title: "In-progress item limit",
    label: "Limit",
    helper: "1 to 99. The foreman starts items only while fewer are in progress.",
    current: view.limit,
    mobile,
    ctx: { limit: true },
    setLabel: "Set limit",
    setFailed: "Couldn't set the limit. Try again.",
    confirm: (n) => ({
      title: `Set the in-progress item limit to ${n}?`,
      body: `The foreman starts new items only while fewer than ${n} are in progress. Items already in progress keep running.`,
      button: "Set limit",
    }),
    toastText: (v) => `In-progress item limit set to ${v.limit}.`,
    write: (n, key) => setLimit({ inProgressLimit: n }, key),
    valueOf: (v) => v.limit,
    onSaved: onSet,
    children: (
      <dl class="px-sys__kvs">
        <div class="px-sys__kv">
          <dt>In progress</dt>
          <dd>{`${view.count} of ${view.limit} items`}</dd>
        </div>
      </dl>
    ),
  });
}
