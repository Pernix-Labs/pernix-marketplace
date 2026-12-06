import "./approvals.css";
import type { RefObject } from "preact";
import { useRef, useState } from "preact/hooks";
import type { Applied, CommandKind, DocKind, ItemView } from "../api";
import { KINDS } from "../board/Card";
import type { Result } from "../client/http";
import { action, command } from "../client/routes";
import { useLive } from "../live";
import { docLabel } from "../text/labels";
import { ruleText } from "../text/rules";
import { RECONNECT } from "../threads/title";
import { BottomSheet } from "../ui/BottomSheet";
import { Button } from "../ui/Button";
import { Checkbox } from "../ui/Checkbox";
import { Menu } from "../ui/Menu";
import { Radio } from "../ui/Radio";
import { toast } from "../ui/toasts";

export const FAILED = "Couldn't save. Try again.";

type Own = DocKind[] | null;
const ownOf = (v: ItemView): Own =>
  v.autoApproveSetting ? v.autoApproveSetting.own : v.autoApprove;
const kindsOf = (v: ItemView): readonly DocKind[] => (v.type === "spec" ? KINDS : ["test-cases"]);
const ordered = (on: Iterable<DocKind>) => {
  const s = new Set(on);
  return KINDS.filter((k) => s.has(k));
};

/** The chosen value (`null` = Use default, sets in `DocKind` order), or null when it equals the daemon's. */
export function changed(view: ItemView, own: Iterable<DocKind> | null): { set: Own } | null {
  const was = ownOf(view);
  const next = own === null ? null : ordered(own);
  if (next === null || was === null) return next === was ? null : { set: next };
  return next.join() === ordered(was).join() ? null : { set: next };
}

export const useDefaultLabel = (d: boolean) => `Use default (currently ${d ? "On" : "Off"})`;

type Pending = { body: string; send(): Promise<Result<Applied>> };
const pending = new Map<string, Pending>();

/** One key per action; after a network failure the same change retries with the same key (R11.6). */
export async function save(id: string, c: CommandKind): Promise<Applied | null> {
  const body = JSON.stringify(c);
  const tag = `${id} ${c.kind}`;
  let p = pending.get(tag);
  if (p?.body !== body) {
    p = { body, send: action((key: string) => command(id, c, key)) };
    pending.set(tag, p);
  }
  const r = await p.send();
  if (r.ok) {
    pending.delete(tag);
    return r.value;
  }
  const f = r.fail;
  if (f.type === "api" && f.status < 500 && f.status !== 401) {
    pending.delete(tag);
    const d = f.error.detail;
    toast("error", "rule" in d ? ruleText(d.rule, {}, f.error.message) : f.error.message);
  } else toast("error", FAILED);
  return null;
}

/** DS6 Auto Approve editor: desktop Menu sends on close, mobile sheet on Save; `onClose(null)` sends nothing. */
export function AutoApprove({
  view,
  mobile,
  opener,
  closer,
  onClose,
}: {
  view: ItemView;
  mobile: boolean;
  opener: RefObject<HTMLElement | null>;
  /** Set to the close path, so the trigger's toggle-close sends a changed set too. */
  closer: { current: (() => void) | null };
  onClose(c: { set: Own } | null): void;
}) {
  const { writable } = useLive();
  const setting = view.autoApproveSetting;
  const [own, setOwn] = useState<Own>(() => ownOf(view));
  const cur = useRef(own);
  cur.current = own;
  const put = (o: Own) => {
    cur.current = o;
    setOwn(o);
  };
  // Picking a doc while on Use default starts from what the default gives (D15).
  const shown = new Set(own ?? view.autoApprove);
  const flip = (k: DocKind) => {
    const s = new Set(cur.current ?? view.autoApprove);
    if (!s.delete(k)) s.add(k);
    put(ordered(s));
  };
  // Menu re-runs its focus effect when onClose changes, so it gets one stable function.
  const close = useRef(() => onClose(changed(view, cur.current))).current;
  closer.current = mobile ? () => onClose(null) : close;
  const docs = kindsOf(view).map((k) => ({
    label: docLabel(k),
    checked: shown.has(k),
    keepOpen: true,
    onSelect: () => flip(k),
  }));
  if (!mobile)
    return (
      <Menu
        label="Auto Approve"
        opener={opener}
        onClose={close}
        groups={[
          ...(setting
            ? [
                {
                  items: [
                    {
                      label: useDefaultLabel(setting.default),
                      checked: own === null,
                      onSelect: () => put(null),
                    },
                  ],
                },
              ]
            : []),
          { items: docs },
        ]}
      />
    );
  const c = changed(view, own);
  return (
    <BottomSheet
      title="Auto Approve"
      onClose={() => onClose(null)}
      footer={[
        <Button key="c" variant="secondary" size="touch" onClick={() => onClose(null)}>
          Cancel
        </Button>,
        <Button
          key="s"
          variant="primary"
          size="touch"
          disabled={!writable}
          title={writable ? undefined : RECONNECT}
          onClick={() => onClose(c)}
        >
          Save
        </Button>,
      ]}
    >
      <div class="px-approvals__checks">
        {setting && (
          <Radio
            label="Auto Approve"
            options={[
              { value: "default", label: useDefaultLabel(setting.default) },
              { value: "choose", label: "Choose documents" },
            ]}
            value={own === null ? "default" : "choose"}
            onChange={(k) => put(k === "default" ? null : ordered(view.autoApprove))}
          />
        )}
        {kindsOf(view).map((k) => (
          <Checkbox key={k} label={docLabel(k)} checked={shown.has(k)} onChange={() => flip(k)} />
        ))}
      </div>
    </BottomSheet>
  );
}

type AutoMergeOwn = boolean | null;
const MERGE: Record<string, AutoMergeOwn> = { on: true, off: false, default: null };
const keyOf = (m: AutoMergeOwn) => (m === null ? "default" : m ? "on" : "off");

/** Same rows as form/text.ts mergeOptions (pinned by a drift test); no Use default on an older daemon, which refuses null. */
export function mergeRows(view: ItemView): { value: string; label: string }[] {
  const s = view.autoMergeSetting;
  return [
    { value: "on", label: "On" },
    { value: "off", label: "Off" },
    ...(s
      ? [{ value: "default", label: `Use default (currently ${s.default ? "On" : "Off"})` }]
      : []),
  ];
}

export function AutoMerge({
  view,
  mobile,
  opener,
  closer,
  onClose,
}: {
  view: ItemView;
  mobile: boolean;
  opener: RefObject<HTMLElement | null>;
  closer: { current: (() => void) | null };
  onClose(on?: AutoMergeOwn): void;
}) {
  const { writable } = useLive();
  const own: AutoMergeOwn = view.autoMergeSetting ? view.autoMergeSetting.own : view.autoMerge;
  const [pick, setPick] = useState(keyOf(own));
  const cur = useRef<string | null>(null);
  const changed = (k: string | null) => (k === null || k === keyOf(own) ? undefined : MERGE[k]);
  // Menu re-runs its focus effect when onClose changes, so it gets one stable function.
  const close = useRef(() => onClose(changed(cur.current))).current;
  closer.current = () => onClose();
  const rows = mergeRows(view);
  if (!mobile)
    return (
      <Menu
        label="Auto Merge"
        opener={opener}
        onClose={close}
        groups={[
          {
            items: rows.map((r) => ({
              label: r.label,
              checked: r.value === keyOf(own),
              onSelect: () => {
                cur.current = r.value;
              },
            })),
          },
        ]}
      />
    );
  return (
    <BottomSheet
      title="Auto Merge"
      onClose={() => onClose()}
      footer={[
        <Button key="c" variant="secondary" size="touch" onClick={() => onClose()}>
          Cancel
        </Button>,
        <Button
          key="s"
          variant="primary"
          size="touch"
          disabled={!writable}
          title={writable ? undefined : RECONNECT}
          onClick={() => onClose(changed(pick))}
        >
          Save
        </Button>,
      ]}
    >
      <Radio label="Auto Merge" options={rows} value={pick} onChange={setPick} />
    </BottomSheet>
  );
}
