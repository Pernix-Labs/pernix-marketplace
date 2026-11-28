import { useRef, useState } from "preact/hooks";
import type { CommandKind, EventView, ItemView, SystemStatus } from "../api";
import { livenessLine } from "../assign/model";
import { KINDS } from "../board/Card";
import { useLive } from "../live";
import { actorText } from "../text/history";
import { docLabel, projectLabel, repoLabel, stageLabel } from "../text/labels";
import { RECONNECT } from "../threads/title";
import { Assignee } from "../ui/Assignee";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Toggle } from "../ui/Toggle";
import { terminal } from "./Header";
import { dayTimeText, Panel } from "./HistoryList";
import { Kv } from "./kv";
import { part } from "./panels";

export { Kv };

const approvals = part<typeof import("./approvals")>("Approvals", () => import("./approvals"));

export function agentText(v: ItemView): string {
  const am = [v.agent, v.model].filter(Boolean).join(" · ");
  if (!am) return "None";
  return v.effort ? `${am} · effort ${v.effort}` : am;
}

export function createdText(v: ItemView): string {
  const at = v.history[0]?.at;
  const by = `by ${actorText(v.createdBy)}`;
  return at === undefined ? by : `${by} · ${dayTimeText(at)}`;
}

type Mod = typeof import("./approvals");

/** DS6: rows are plain until writable and live; the first gesture loads `./approvals`. Not optimistic (DV8). */
function Approvals({
  view: v,
  mobile,
  set,
  fresh,
}: {
  view: ItemView;
  mobile: boolean;
  set?(v: ItemView, events: EventView[]): void;
  fresh?(): Promise<ItemView | null>;
}) {
  const { writable } = useLive();
  const [mod, setMod] = useState<Mod | null>(null);
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState({ approve: false, merge: false });
  const [lost, setLost] = useState<(() => void) | null>(null);
  const opener = useRef<HTMLButtonElement>(null);
  const closer = useRef<(() => void) | null>(null);
  const size = mobile ? "touch" : "sm";
  const approve =
    KINDS.filter((k) => v.autoApprove.includes(k))
      .map(docLabel)
      .join(", ") || "None";
  const edit = v.writable && !terminal(v);
  const gesture = (run: (m: Mod) => void) => {
    const go = () =>
      approvals.load().then(
        (m) => {
          setLost(null);
          setMod(m);
          run(m);
        },
        () => setLost(() => go),
      );
    go();
  };
  const send = async (m: Mod, k: "approve" | "merge", c: CommandKind) => {
    setBusy((b) => ({ ...b, [k]: true }));
    const a = await m.save(v.id, c);
    setBusy((b) => ({ ...b, [k]: false }));
    if (a?.itemView) set?.(a.itemView, a.events);
    else if (a) void fresh?.();
  };
  const off = writable ? undefined : RECONNECT;
  return (
    <Panel title="Approvals">
      <dl class="px-kvs">
        {v.type === "spec" &&
          (edit ? (
            <Kv k="Auto Approve">
              <span class="px-approvals__anchor">
                <Button
                  ref={opener}
                  variant="secondary"
                  size={size}
                  aria-haspopup={mobile ? "dialog" : "menu"}
                  aria-expanded={open}
                  aria-busy={busy.approve}
                  aria-disabled={busy.approve || undefined}
                  disabled={!writable}
                  title={off}
                  onPointerEnter={approvals.prefetch}
                  onFocus={approvals.prefetch}
                  onClick={() => {
                    // Busy stays focusable (not `disabled`) so the overlay's focus restore lands here.
                    if (busy.approve) return;
                    if (open) closer.current?.();
                    else gesture(() => setOpen(true));
                  }}
                >
                  {approve}
                </Button>
                {open && mod && (
                  <mod.AutoApprove
                    view={v}
                    mobile={mobile}
                    opener={opener}
                    closer={closer}
                    onClose={(s) => {
                      setOpen(false);
                      if (s) void send(mod, "approve", { kind: "set-auto-approve", set: s });
                    }}
                  />
                )}
              </span>
            </Kv>
          ) : (
            <Kv k="Auto Approve">{approve}</Kv>
          ))}
        {edit ? (
          <div aria-busy={busy.merge} title={off}>
            <dt class="px-sr-only">Auto Merge</dt>
            <dd class="px-kv__val">
              <Toggle
                label="Auto Merge"
                size={mobile ? "touch" : "md"}
                checked={v.autoMerge}
                disabled={!writable}
                readOnly={busy.merge}
                onChange={() =>
                  gesture((m) => send(m, "merge", { kind: "set-auto-merge", on: !v.autoMerge }))
                }
              />
            </dd>
          </div>
        ) : (
          <Kv k="Auto Merge">{v.autoMerge ? "On" : "Off"}</Kv>
        )}
      </dl>
      {lost && (
        <Banner
          tone="error"
          role="alert"
          title="Can't load this dialog"
          size={mobile ? "mobile" : "desktop"}
          action={
            <Button variant="secondary" size={size} onClick={lost}>
              Retry
            </Button>
          }
        />
      )}
    </Panel>
  );
}

export function Details({
  view: v,
  system,
  mobile,
  now = Date.now(),
  set,
  fresh,
}: {
  view: ItemView;
  system: SystemStatus | null;
  mobile?: boolean;
  now?: number;
  /** `useItem().set`: a 200's `Applied.itemView` replaces the view. */
  set?(v: ItemView, events: EventView[]): void;
  /** `useItem().fresh`: a 200 with no `itemView` re-reads the item. */
  fresh?(): Promise<ItemView | null>;
}) {
  const skips = v.skips.map(stageLabel).join(", ") || "None";
  const project = projectLabel(v.project, system);
  const open = v.assignments.find((a) => a.end === null);
  return (
    <>
      <Panel title="Details">
        <dl class="px-kvs">
          <Kv k="Assignee">
            <Assignee assignee={v.assignee} full live={open?.liveness?.state} />
            {open && <span class="px-kv__detail">{livenessLine(open, now)}</span>}
          </Kv>
          {!mobile && <Kv k="Agent and model">{agentText(v)}</Kv>}
          <Kv k="Project">{project}</Kv>
          {!mobile && <Kv k="Repo">{repoLabel(v.repo, system)}</Kv>}
          {!mobile && (
            <Kv k="Branch" mono={v.branch !== null}>
              {v.branch ?? "Created on start"}
            </Kv>
          )}
          <Kv k="Skips">{skips}</Kv>
          {!mobile && <Kv k="Created">{createdText(v)}</Kv>}
        </dl>
      </Panel>
      <Approvals view={v} mobile={!!mobile} set={set} fresh={fresh} />
    </>
  );
}
