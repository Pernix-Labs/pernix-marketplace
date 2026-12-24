import type { ComponentChildren } from "preact";
import { useRef, useState } from "preact/hooks";
import type { CommandKind, EventView, ItemView, SystemStatus } from "../api";
import { agentLine, dayTimeText, LEVEL, livenessLine, openAssignment } from "../assign/model";
import { KINDS } from "../board/Card";
import type { Keys } from "../client/assign";
import { locksOf } from "../form/locks";
import type { FormValues } from "../form/state";
import { useLive } from "../live";
import { Link } from "../router";
import { actorText, refText } from "../text/history";
import {
  categoryLabel,
  docLabel,
  NOT_SET,
  priorityLabel,
  projectHref,
  projectKey,
  projectLabel,
  repoLabel,
  sizeLabel,
  stageLabel,
  typeLabel,
} from "../text/labels";
import { RECONNECT } from "../threads/title";
import { Assignee } from "../ui/Assignee";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Copyable } from "../ui/Copyable";
import { Radio } from "../ui/Radio";
import { TermLink } from "../ui/TermLink";
import { TextField } from "../ui/TextField";
import { toast } from "../ui/toasts";
import { Who } from "../ui/Who";
import { terminal } from "./Header";
import { Panel } from "./HistoryList";
import { Kv } from "./kv";
import { part } from "./panels";

export { Kv };

const approvals = part<typeof import("./approvals")>("Approvals", () => import("./approvals"));
const editor = part<typeof import("./edit")>("Editor", () => import("./edit"));
type EditMod = typeof import("./edit");

/** The item's own agent; without one, the Coordinator's chosen agent and where it comes from. */
export function agentText(v: ItemView): string {
  const own = agentLine(v.agent, v.model, v.effort);
  if (own) return own;
  const c = v.roleAgents?.find((r) => r.role === "coordinator");
  if (!c) return "None";
  return `${agentLine(c.entry.agent, c.entry.model, c.entry.effort)} (${LEVEL[c.level]})`;
}

export function createdText(v: ItemView): ComponentChildren {
  const at = v.history[0]?.at;
  return (
    <>
      by <Who a={v.createdBy} text={actorText} />
      {at === undefined ? "" : ` · ${dayTimeText(at)}`}
    </>
  );
}

function Report({ v, id }: { v: ItemView; id: string }) {
  const name = v.attachments.find((a) => a.id === id)?.name;
  const link = <Link href={`/items/${v.id}/attachments/${id}`}>{name ?? id}</Link>;
  return name ? link : <Copyable text={id}>{link}</Copyable>;
}

export function mergeText(v: ItemView): string {
  const s = v.autoMergeSetting;
  const on = (b: boolean) => (b ? "On" : "Off");
  if (!s) return on(v.autoMerge);
  return s.own === null ? `Use default (currently ${on(s.default)})` : on(s.own);
}

const docsText = (ds: readonly string[]) =>
  KINDS.filter((k) => ds.includes(k))
    .map(docLabel)
    .join(", ") || "None";

/** Own docs, or Use default with what it gives; an older daemon sends no setting, so the resolved list. */
export function approveText(v: ItemView): string {
  const s = v.autoApproveSetting;
  if (!s) return docsText(v.autoApprove);
  return s.own === null ? `Use default (currently ${s.default ? "On" : "Off"})` : docsText(s.own);
}

/** A trigger's one-line value; its title and the option list keep the full "Use default (currently On)". */
const brief = (t: string) => t.replace(/^Use default \(currently (On|Off)\)$/, "Default ($1)");

type Mod = typeof import("./approvals");

type Post = (c: CommandKind) => Promise<unknown>;

const UNDECLARED = "Not declared yet (required before start)";

/** Task QA declaration (R4.6): a declaration changes but is never withdrawn, so Undeclared is a state, not a choice. */
function Qa({ view: v, edit, post }: { view: ItemView; edit: boolean; post: Post }) {
  const { writable } = useLive();
  const [busy, setBusy] = useState(false);
  const declared = v.needsQa !== undefined;
  if (!edit || locksOf(v).has("needsQa"))
    return <>{!declared ? UNDECLARED : v.needsQa ? "Needs QA" : "No QA"}</>;
  return (
    <Radio
      label="QA"
      hideLabel
      helper={declared ? undefined : UNDECLARED}
      options={[
        { value: "yes", label: "Needs QA" },
        { value: "no", label: "No QA" },
      ]}
      value={!declared ? null : v.needsQa ? "yes" : "no"}
      disabled={!writable || busy}
      onChange={(k) => {
        setBusy(true);
        void post({ kind: "declare-qa", needs: k === "yes" }).finally(() => setBusy(false));
      }}
    />
  );
}

/** DQ2: H accepts a Spike report that is not yet accepted, with an optional no-follow-up reason. */
function Accept({ post, mobile }: { post: Post; mobile: boolean }) {
  const { writable } = useLive();
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const size = mobile ? "touch" : "sm";
  return (
    <div>
      <TextField
        label="No follow-up (optional)"
        helper="Why no follow-up item is needed. Leave empty when one is created."
        size={mobile ? "touch" : "md"}
        value={reason}
        onInput={(e) => setReason(e.currentTarget.value)}
      />
      <Button
        variant="primary"
        size={size}
        disabled={!writable}
        title={writable ? undefined : RECONNECT}
        aria-busy={busy}
        onClick={() => {
          if (busy) return;
          setBusy(true);
          void post({ kind: "accept-spike", noFollowUp: reason.trim() || null }).finally(() =>
            setBusy(false),
          );
        }}
      >
        Accept report
      </Button>
    </div>
  );
}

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
  const [open, setOpen] = useState<"approve" | "merge" | null>(null);
  const [busy, setBusy] = useState({ approve: false, merge: false });
  const [lost, setLost] = useState<(() => void) | null>(null);
  const opener = useRef<HTMLButtonElement>(null);
  const mergeOpener = useRef<HTMLButtonElement>(null);
  const closer = useRef<(() => void) | null>(null);
  const size = mobile ? "touch" : "sm";
  const approve = approveText(v);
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
  // Busy stays focusable (not `disabled`) so the overlay's focus restore lands on the trigger.
  const toggle = (k: "approve" | "merge") => {
    if (busy[k]) return;
    if (open) closer.current?.();
    else gesture(() => setOpen(k));
  };
  return (
    <Panel title="Approvals">
      <dl class="px-kvs">
        {v.type !== "spike" &&
          (edit ? (
            <Kv k="Auto Approve">
              <span class="px-approvals__anchor">
                <Button
                  ref={opener}
                  variant="secondary"
                  size={size}
                  aria-haspopup={mobile ? "dialog" : "menu"}
                  aria-expanded={open === "approve"}
                  aria-busy={busy.approve}
                  aria-disabled={busy.approve || undefined}
                  disabled={!writable}
                  title={off ?? approve}
                  onPointerEnter={approvals.prefetch}
                  onFocus={approvals.prefetch}
                  onClick={() => toggle("approve")}
                >
                  <span class="px-kv__btn">{brief(approve)}</span>
                </Button>
                {open === "approve" && mod && (
                  <mod.AutoApprove
                    view={v}
                    mobile={mobile}
                    opener={opener}
                    closer={closer}
                    onClose={(c) => {
                      setOpen(null);
                      if (c) void send(mod, "approve", { kind: "set-auto-approve", set: c.set });
                    }}
                  />
                )}
              </span>
            </Kv>
          ) : (
            <Kv k="Auto Approve">{approve}</Kv>
          ))}
        {edit ? (
          <Kv k="Auto Merge">
            <span class="px-approvals__anchor">
              <Button
                ref={mergeOpener}
                variant="secondary"
                size={size}
                aria-haspopup={mobile ? "dialog" : "menu"}
                aria-expanded={open === "merge"}
                aria-busy={busy.merge}
                aria-disabled={busy.merge || undefined}
                disabled={!writable}
                title={off ?? mergeText(v)}
                onPointerEnter={approvals.prefetch}
                onFocus={approvals.prefetch}
                onClick={() => toggle("merge")}
              >
                <span class="px-kv__btn">{brief(mergeText(v))}</span>
              </Button>
              {open === "merge" && mod && (
                <mod.AutoMerge
                  view={v}
                  mobile={mobile}
                  opener={mergeOpener}
                  closer={closer}
                  onClose={(on) => {
                    setOpen(null);
                    if (on !== undefined) void send(mod, "merge", { kind: "set-auto-merge", on });
                  }}
                />
              )}
            </span>
          </Kv>
        ) : (
          <Kv k="Auto Merge">{mergeText(v)}</Kv>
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

function Priority({
  view: v,
  mobile,
  set,
  fresh,
}: {
  view: ItemView;
  mobile: boolean;
  set?(v: ItemView, events: EventView[]): void;
  fresh?(read?: boolean): Promise<ItemView | null>;
}) {
  const { writable } = useLive();
  const [mod, setMod] = useState<EditMod | null>(null);
  const [base, setBase] = useState<FormValues | null>(null);
  const [busy, setBusy] = useState(false);
  const [lost, setLost] = useState<(() => void) | null>(null);
  const keys = useRef<Keys | null>(null);
  const opener = useRef<HTMLButtonElement>(null);
  const text = v.priority ? priorityLabel(v.priority) : NOT_SET;
  if (!v.writable || terminal(v) || locksOf(v).has("priority")) return <>{text}</>;
  const go = () =>
    editor.load().then(
      (m) => {
        setLost(null);
        setMod(m);
        keys.current ??= new m.Keys();
        setBase(m.fromView(v));
      },
      () => setLost(() => go),
    );
  const close = async (draft: FormValues | null) => {
    const b = base;
    setBase(null);
    if (!draft || !b || !mod || !keys.current || !fresh) return;
    setBusy(true);
    const r = await mod.submit({
      field: "priority",
      draft,
      base: b,
      noted: false,
      view: v,
      keys: keys.current,
      fresh,
    });
    setBusy(false);
    if (r.view) set?.(r.view, []);
  };
  return (
    <span class="px-edit">
      <button
        ref={opener}
        type="button"
        class="px-kv__edit"
        aria-label={`Priority: ${text}`}
        aria-haspopup={mobile ? "dialog" : "menu"}
        aria-expanded={base !== null}
        aria-busy={busy}
        aria-disabled={busy || undefined}
        disabled={!writable}
        title={writable ? undefined : RECONNECT}
        onPointerEnter={editor.prefetch}
        onFocus={editor.prefetch}
        onClick={() => {
          if (busy) return;
          if (base) setBase(null);
          else go();
        }}
      >
        {text}
      </button>
      {base && mod && (
        <mod.Editor
          field="priority"
          view={v}
          base={base}
          note={null}
          mobile={mobile}
          opener={opener}
          onClose={(d) => void close(d)}
        />
      )}
      {lost && (
        <Banner
          tone="error"
          role="alert"
          title="Can't load this dialog"
          size={mobile ? "mobile" : "desktop"}
          action={
            <Button variant="secondary" size={mobile ? "touch" : "sm"} onClick={lost}>
              Retry
            </Button>
          }
        />
      )}
    </span>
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
  fresh?(read?: boolean): Promise<ItemView | null>;
}) {
  // A Task's No QA shows once, in its QA row.
  const shown =
    v.type === "task" && v.needsQa === false ? v.skips.filter((s) => s !== "qa") : v.skips;
  const skips = shown.map(stageLabel).join(", ") || "None";
  const project = projectLabel(v.project, system);
  const pkey = projectKey(v.project, system);
  const open = openAssignment(v);
  const edit = v.writable && !terminal(v);
  const post: Post = (c) =>
    approvals.load().then(
      async (m) => {
        const a = await m.save(v.id, c);
        if (a?.itemView) set?.(a.itemView, a.events);
        else if (a) void fresh?.();
      },
      () => toast("error", "Couldn't save. Try again."),
    );
  const report = v.spike?.report;
  const accepted = v.spike?.accepted;
  return (
    <>
      <Panel title="Details">
        <dl class="px-kvs">
          <Kv k="Type">{typeLabel(v.type)}</Kv>
          <Kv k="Category">{v.category ? categoryLabel(v.category) : NOT_SET}</Kv>
          <Kv k="Priority">
            <Priority view={v} mobile={!!mobile} set={set} fresh={fresh} />
          </Kv>
          <Kv k="Size">{v.size ? sizeLabel(v.size) : NOT_SET}</Kv>
          <Kv k="Assignee">
            <Assignee
              assignee={v.assignee}
              full
              live={open?.liveness?.state}
              term={(h) => <TermLink handle={h} />}
            />
            {open && <span class="px-kv__detail">{livenessLine(open, now)}</span>}
          </Kv>
          {!mobile && <Kv k="Agent and model">{agentText(v)}</Kv>}
          <Kv k="Project">
            {pkey === null ? project : <Link href={projectHref(pkey)}>{project}</Link>}
          </Kv>
          {!mobile && <Kv k="Repo">{repoLabel(v.repo, system)}</Kv>}
          {!mobile && (
            <Kv k="Branch" mono={v.branch !== null}>
              {v.branch ?? "Created on start"}
            </Kv>
          )}
          <Kv k="Skips">{skips}</Kv>
          {v.type === "task" && (
            <Kv k="QA">
              <Qa view={v} edit={edit} post={post} />
            </Kv>
          )}
          {v.type === "spike" && (
            <Kv k="Report">{report ? <Report v={v} id={report} /> : "None yet"}</Kv>
          )}
          {v.type === "spike" && (
            <Kv k="Accepted">
              {accepted
                ? `by ${refText(accepted.by, v)} · ${dayTimeText(accepted.at)}${accepted.noFollowUp ? ` · No follow-up: ${accepted.noFollowUp}` : ""}`
                : "Not yet"}
            </Kv>
          )}
          {!mobile && <Kv k="Created">{createdText(v)}</Kv>}
        </dl>
        {edit && report && !accepted && v.status === "in-progress" && (
          <Accept post={post} mobile={!!mobile} />
        )}
      </Panel>
      {v.type !== "spike" && <Approvals view={v} mobile={!!mobile} set={set} fresh={fresh} />}
    </>
  );
}
