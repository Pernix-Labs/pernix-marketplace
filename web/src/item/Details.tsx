import type { ComponentChildren, RefObject } from "preact";
import { useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { CommandKind, EventView, ItemView, SystemStatus } from "../api";
import { dayTimeText, LEVEL, livenessLine, openAssignment } from "../assign/model";
import { KINDS } from "../board/Card";
import type { Keys } from "../client/assign";
import { locksOf } from "../form/locks";
import type { FieldKey, FormValues } from "../form/state";
import { lockedIn, RECONNECT as RECONNECT_SAVE } from "../form/text";
import { useLive } from "../live";
import { Link } from "../router";
import { actorName, refText } from "../text/history";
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
import { AgentTag, Assignee, whoTip } from "../ui/Assignee";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Copyable } from "../ui/Copyable";
import { Icon } from "../ui/Icon";
import { Radio } from "../ui/Radio";
import { TermLink } from "../ui/TermLink";
import { TextField } from "../ui/TextField";
import { toast } from "../ui/toasts";
import type { Msg } from "./editSave";
import { terminal } from "./Header";
import { Panel } from "./HistoryList";
import { Kv } from "./kv";
import { Message } from "./Message";
import { part } from "./panels";
import { type Key, ROWS, type Row } from "./rows";

export { Kv };

const approvals = part<typeof import("./approvals")>("Approvals", () => import("./approvals"));
const editor = part<typeof import("./edit")>("Editor", () => import("./edit"));
type EditMod = typeof import("./edit");

type AgentRow = {
  agent: { agent: string; model: string | null } | null;
  effort: string | null;
  level?: string;
};

function agentRow(v: ItemView): AgentRow | null {
  if (v.agent || v.model || v.effort)
    return { agent: v.agent ? { agent: v.agent, model: v.model } : null, effort: v.effort };
  const c = v.roleAgents?.find((r) => r.role === "coordinator");
  if (!c) return null;
  const { agent, model, effort } = c.entry;
  return { agent: agent ? { agent, model } : null, effort, level: LEVEL[c.level] };
}

export function agentText(v: ItemView): string {
  const r = agentRow(v);
  if (!r) return whoTip(null);
  const tip = whoTip(r.agent, r.effort);
  return r.level ? `${tip} (${r.level})` : tip;
}

function agentShown(v: ItemView): ComponentChildren {
  const r = agentRow(v);
  if (!r) return <AgentTag who={null} size="sm" />;
  return (
    <>
      <AgentTag who={r.agent} size="sm" effort={r.effort} />
      {r.level && ` (${r.level})`}
    </>
  );
}

export function createdText(v: ItemView): ComponentChildren {
  const a = v.createdBy;
  const at = v.history[0]?.at;
  return (
    <div class="px-kv__by">
      <div>
        by {actorName(a)}
        {at !== undefined && (
          <>
            {" · "}
            <span style={{ whiteSpace: "nowrap" }}>{dayTimeText(at)}</span>
          </>
        )}
      </div>
      {typeof a === "object" && (
        <div>
          <TermLink handle={a.agent.handle} />
        </div>
      )}
    </div>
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
function Qa({
  view: v,
  state,
  busy,
  msg,
  onPick,
}: {
  view: ItemView;
  state: RowState;
  busy: boolean;
  msg: Msg;
  onPick(needs: boolean): void;
}) {
  const { writable } = useLive();
  const declared = v.needsQa !== undefined;
  if (state !== "editable")
    return <Shown text={!declared ? UNDECLARED : v.needsQa ? "Needs QA" : "No QA"} state={state} />;
  return (
    // Radio takes no title: its wrapper says "Reconnect to save." offline, as every other value does.
    <div title={writable ? undefined : RECONNECT_SAVE}>
      <Radio
        label="QA"
        hideLabel
        helper={msg?.text ?? (declared ? undefined : UNDECLARED)}
        invalid={msg?.tone === "error"}
        options={[
          { value: "yes", label: "Needs QA" },
          { value: "no", label: "No QA" },
        ]}
        value={!declared ? null : v.needsQa ? "yes" : "no"}
        disabled={!writable || busy}
        onChange={(k) => onPick(k === "yes")}
      />
      {msg && (
        <span class="px-sr-only" role={msg.tone === "error" ? "alert" : "status"}>
          {msg.text}
        </span>
      )}
    </div>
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

function LoadFailed({ retry, mobile }: { retry(): void; mobile: boolean }) {
  return (
    <Banner
      tone="error"
      role="alert"
      title="Can't load this dialog"
      size={mobile ? "mobile" : "desktop"}
      action={
        <Button variant="secondary" size={mobile ? "touch" : "sm"} onClick={retry}>
          Retry
        </Button>
      }
    />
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
      {lost && <LoadFailed retry={lost} mobile={mobile} />}
    </Panel>
  );
}

export type RowState = "plain" | "editable" | { locked: string };

/** The fields a row's save sends: a type change sends its size along (D3). */
const fieldsOf = (r: Row): FieldKey[] => (r === "type" ? ["type", "size"] : ROWS[r].keys);
const served = (v: ItemView) => `${v.status} ${[...locksOf(v)].join()}`;

/** Design "Row states": plain, then locked (served, else `learned` from a refusal), else editable. Spike skips are always served locked, so the type checks come first. */
export function rowState(
  v: ItemView,
  key: Row,
  learned: ReadonlyMap<Row, string> = new Map(),
): RowState {
  if (!v.writable || terminal(v)) return "plain";
  if ((key === "size" && v.type === "task") || (key === "skips" && v.type === "spike"))
    return "plain";
  const locks = locksOf(v);
  const reason =
    (ROWS[key].keys.some((k) => locks.has(k)) ? lockedIn(v.status, v.outcome) : undefined) ??
    learned.get(key);
  return reason ? { locked: reason } : "editable";
}

/** A value that is no control; a locked one holds its reason for screen readers, the visible reason is the lock line. */
function Shown({ text, state }: { text: ComponentChildren; state: RowState }) {
  if (typeof state !== "object") return <>{text}</>;
  return (
    <>
      {text}
      <span class="px-sr-only"> {state.locked}</span>
    </>
  );
}

function Value({
  field,
  text,
  shown = text,
  state,
  mobile,
  open,
  busy,
  msg,
  msgId,
  onOpen,
  onLock,
  editor: ed,
}: {
  field: Key;
  text: string;
  /** What the row shows when it is not a plain string; `text` still names it for screen readers. */
  shown?: ComponentChildren;
  state: RowState;
  mobile: boolean;
  open: boolean;
  busy: boolean;
  msg: Msg;
  msgId: string;
  onOpen(): void;
  /** The field is no longer editable: its open editor closes unsent. */
  onLock(): void;
  editor(opener: RefObject<HTMLButtonElement | null>): ComponentChildren;
}) {
  const { writable } = useLive();
  const opener = useRef<HTMLButtonElement>(null);
  const wrap = useRef<HTMLSpanElement>(null);
  const dd = useRef<HTMLElement | null>(null);
  const had = useRef(false);
  const editable = state === "editable";
  if (typeof document !== "undefined")
    had.current = !!wrap.current?.contains(document.activeElement);
  // R5.6: a field that locks while its editor has focus closes unsent; the focus goes to its row, not to the page.
  useLayoutEffect(() => {
    if (editable) {
      dd.current = wrap.current?.closest("dd") ?? null;
      return;
    }
    onLock();
    const at = document.activeElement;
    if (!had.current || !dd.current || (at && at !== document.body)) return;
    dd.current.tabIndex = -1;
    dd.current.focus();
  }, [editable]);
  if (!editable) return <Shown text={shown} state={state} />;
  const popup = mobile || ROWS[field].save ? "dialog" : "menu";
  return (
    <>
      <span ref={wrap} class="px-edit">
        <button
          ref={opener}
          type="button"
          class="px-kv__edit"
          aria-label={`${ROWS[field].name}: ${text}`}
          aria-haspopup={popup}
          aria-expanded={open}
          aria-busy={busy}
          aria-disabled={busy || undefined}
          aria-describedby={msg ? msgId : undefined}
          disabled={!writable}
          title={writable ? undefined : RECONNECT_SAVE}
          onPointerEnter={editor.prefetch}
          onFocus={editor.prefetch}
          onClick={() => {
            if (!busy) onOpen();
          }}
        >
          <span class="px-kv__text">{shown}</span>
          {busy ? <span class="px-edit__spin" aria-hidden="true" /> : <Icon name="chevron-down" />}
        </button>
        {open && ed(opener)}
      </span>
      {!open && <Message id={msgId} msg={msg} />}
    </>
  );
}

/** The Details `<dl>`: one editor open at a time for the card (R1.8), lock reasons once per card (R3.2). */
function Rows({
  view: v,
  system,
  mobile,
  now,
  set,
  fresh,
}: {
  view: ItemView;
  system: SystemStatus | null;
  mobile: boolean;
  now: number;
  set?(v: ItemView, events: EventView[]): void;
  fresh?(read?: boolean): Promise<ItemView | null>;
}) {
  const { writable } = useLive();
  const [mod, setMod] = useState<EditMod | null>(null);
  const [open, setOpen] = useState<{ field: Key; base: FormValues } | null>(null);
  const [busy, setBusy] = useState<ReadonlySet<Row>>(() => new Set());
  const [msgs, setMsgs] = useState<Partial<Record<Row, Msg>>>({});
  const [lost, setLost] = useState<(() => void) | null>(null);
  // A learned lock holds only while the served status and locks are those it was learned with.
  const [learned, setLearned] = useState<{ at: string; map: ReadonlyMap<Row, string> }>(() => ({
    at: "",
    map: new Map(),
  }));
  const keys = useRef<Keys | null>(null);
  const uid = useId();

  const state = (k: Row) => rowState(v, k, learned.at === served(v) ? learned.map : undefined);
  // The remote-change note once it showed for this open editor: from then on the row's base follows the latest view until the editor closes.
  const seen = useRef<{ open: typeof open; note: Msg }>({ open: null, note: null });
  if (seen.current.open !== open) seen.current = { open, note: null };
  const remote = mod && open ? mod.remote(fieldsOf(open.field), v, open.base) : null;
  seen.current.note = remote ?? seen.current.note;
  const note = seen.current.note;
  const msgOf = (k: Row): Msg => msgs[k] ?? (open?.field === k ? note : null);
  const baseOf = (o: { field: Key; base: FormValues }, m: EditMod) =>
    note ? m.rowBase(fieldsOf(o.field), o.base, v) : o.base;

  const withMod = (run: (m: EditMod) => void) => {
    const go = () =>
      editor.load().then(
        (m) => {
          setLost(null);
          setMod(m);
          keys.current ??= new m.Keys();
          run(m);
        },
        () => setLost(() => go),
      );
    void go();
  };
  const toggle = (field: Key) => {
    if (open?.field === field) return setOpen(null);
    withMod((m) => {
      setMsgs((ms) => ({ ...ms, [field]: null }));
      setOpen({ field, base: m.fromView(v) });
    });
  };
  const send = async (
    m: EditMod,
    field: Row,
    draft: FormValues,
    base: FormValues,
    keep: boolean,
  ) => {
    if (!keys.current || !fresh || busy.has(field)) return;
    setBusy((b) => new Set(b).add(field));
    const r = await m.submit({
      fields: fieldsOf(field),
      draft,
      base,
      noted: msgOf(field)?.tone === "note" || (open?.field === field && !!note),
      view: v,
      keys: keys.current,
      fresh,
    });
    setBusy((b) => {
      const n = new Set(b);
      n.delete(field);
      return n;
    });
    if (r.view) set?.(r.view, r.events);
    const locked = r.locked;
    if (locked) {
      const at = served(r.view ?? v);
      setLearned((l) => ({ at, map: new Map(l.at === at ? l.map : []).set(field, locked) }));
    }
    setMsgs((ms) => ({ ...ms, [field]: r.msg }));
    if (keep && (locked || !r.msg)) setOpen((o) => (o?.field === field ? null : o));
  };
  const close = (draft: FormValues | null) => {
    const o = open;
    if (!o || !mod) return;
    const keep = !!ROWS[o.field].save;
    if (draft && (!writable || busy.has(o.field))) return;
    if (!draft || !keep) setOpen(null);
    if (draft) void send(mod, o.field, draft, o.base, keep);
  };
  const qa = (needs: boolean) =>
    withMod((m) => {
      const base = m.fromView(v);
      void send(m, "needsQa", { ...base, needsQa: needs }, base, false);
    });

  const value = (field: Key, text: string, shown?: ComponentChildren) => (
    <Kv k={ROWS[field].name}>
      <Value
        field={field}
        text={text}
        shown={shown}
        state={state(field)}
        mobile={mobile}
        open={open?.field === field && !!mod}
        busy={busy.has(field)}
        msg={msgOf(field)}
        msgId={`${uid}-${field}`}
        onOpen={() => toggle(field)}
        onLock={() => setOpen((o) => (o?.field === field ? null : o))}
        editor={(opener) =>
          mod &&
          open && (
            <mod.Editor
              field={field}
              name={ROWS[field].name}
              view={v}
              base={baseOf(open, mod)}
              note={msgOf(field)}
              noteId={`${uid}-${field}`}
              busy={busy.has(field)}
              mobile={mobile}
              opener={opener}
              onClose={close}
            />
          )
        }
      />
    </Kv>
  );

  // A Task's No QA shows once, in its QA row.
  const shown =
    v.type === "task" && v.needsQa === false ? v.skips.filter((s) => s !== "qa") : v.skips;
  const project = projectLabel(v.project, system);
  const pkey = projectKey(v.project, system);
  const assignment = openAssignment(v);
  const report = v.spike?.report;
  const accepted = v.spike?.accepted;

  const rows: Row[] = ["type", "category", "priority", "size", "agent", "skips"];
  if (v.type === "task") rows.push("needsQa");
  const reasons = new Map<string, string[]>();
  for (const r of rows) {
    const s = state(r);
    if (typeof s === "object")
      reasons.set(s.locked, [...(reasons.get(s.locked) ?? []), ROWS[r].name]);
  }
  return (
    <>
      <dl class="px-kvs">
        {value("type", typeLabel(v.type))}
        {value("category", v.category ? categoryLabel(v.category) : NOT_SET)}
        {value("priority", v.priority ? priorityLabel(v.priority) : NOT_SET)}
        {value("size", v.size ? sizeLabel(v.size) : NOT_SET)}
        <Kv k="Assignee">
          <Assignee
            assignee={v.assignee}
            full
            live={assignment?.liveness?.state}
            term={(h) => <TermLink handle={h} />}
          />
          {assignment && <span class="px-kv__detail">{livenessLine(assignment, now)}</span>}
        </Kv>
        {value("agent", agentText(v), agentShown(v))}
        <Kv k="Project">
          {pkey === null ? project : <Link href={projectHref(pkey)}>{project}</Link>}
        </Kv>
        {!mobile && <Kv k="Repo">{repoLabel(v.repo, system)}</Kv>}
        {!mobile && (
          <Kv k="Branch" mono={v.branch !== null}>
            {v.branch ?? "Created on start"}
          </Kv>
        )}
        {value("skips", shown.map(stageLabel).join(", ") || "None")}
        {v.type === "task" && (
          <Kv k={ROWS.needsQa.name}>
            <Qa
              view={v}
              state={state("needsQa")}
              busy={busy.has("needsQa")}
              msg={msgs.needsQa ?? null}
              onPick={qa}
            />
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
      {[...reasons].map(([reason, names]) => (
        <p key={reason} class="px-kvs__lock" aria-hidden="true">
          {`${names.join(", ")}: ${reason}`}
        </p>
      ))}
      {lost && <LoadFailed retry={lost} mobile={mobile} />}
    </>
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
        <Rows
          key={v.id}
          view={v}
          system={system}
          mobile={!!mobile}
          now={now}
          set={set}
          fresh={fresh}
        />
        {edit && report && !accepted && v.status === "in-progress" && (
          <Accept post={post} mobile={!!mobile} />
        )}
      </Panel>
      {v.type !== "spike" && <Approvals view={v} mobile={!!mobile} set={set} fresh={fresh} />}
    </>
  );
}
