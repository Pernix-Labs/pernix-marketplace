import "./form.css";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { EventView, ItemView, SystemStatus } from "../api";
import { projectNames } from "../board/filters";
import { decode, lastQuery } from "../board/query";
import { Keys } from "../client/assign";
import type { Fail } from "../client/http";
import { ItemLoadError, ItemSkeleton, takeSkeletonFocus } from "../item/lazy";
import { seed, useItem } from "../item/useItem";
import { useBoard, useLive } from "../live";
import { beginMove, choose } from "../move/flow";
import { goBack, Link, navigate, useRoute } from "../router";
import { PARAM, type Params } from "../routes";
import {
  categoryLabel,
  effortLabel,
  joinSegs,
  NOT_SET,
  priorityLabel,
  projectHref,
  projectKey,
  type Seg,
  segsText,
  sizeLabel,
  statusText,
  typeLabel,
} from "../text/labels";
import { Banner } from "../ui/Banner";
import { Breadcrumb } from "../ui/Breadcrumb";
import { Button } from "../ui/Button";
import { Copyable } from "../ui/Copyable";
import { EmptyState } from "../ui/EmptyState";
import { useLeaveGuard } from "../ui/guard";
import { IconButton } from "../ui/IconButton";
import { useMobile } from "../ui/media";
import { StatusChip } from "../ui/StatusChip";
import { Segs } from "../ui/TermLink";
import { countText, errorCount, savedText } from "./errors";
import { locksOf } from "./locks";
import { type FieldState, MainPanel } from "./MainPanel";
import { SidePanels } from "./SidePanels";
import { defaults, equal, type FieldKey, type FormValues, fromView, merge } from "./state";
import { create, type SubmitOutcome, save } from "./submit";
import {
  ASSIGNED_BODY,
  assignedTo,
  CANCEL,
  CHANGED,
  CHOOSE_SIZE,
  CREATE,
  CREATE_FAILED,
  changedTo,
  editHead,
  fieldKeyLabel,
  lockedIn,
  MOVE_TO_PLANNED,
  NEW_ITEM,
  NO_EFFORT,
  NOTHING_CREATED,
  OTHER_LOGIN,
  openItem,
  READ_ONLY,
  RECONNECT,
  RETRY,
  SAVE,
  SAVE_FAILED,
  sealedReadOnly,
  WAIT_UPLOADS,
} from "./text";

export { openMessage } from "../message/MessageDialog";

const notFound = (f: Fail) =>
  (f.type === "api" && (f.status === 404 || f.error.kind === "not-found")) ||
  (f.type === "http" && f.status === 404);

export function FormPage({ params }: { params: Params }) {
  return params.id ? <Edit key={params.id} id={params.id} /> : <Form id={null} view={null} />;
}

function Edit({ id }: { id: string }) {
  const it = useItem(id);
  const mobile = useMobile();
  if (!it.view && it.fail && notFound(it.fail))
    return (
      <div class="px-item px-item--center">
        <h1 class="px-sr-only" tabindex={-1}>
          Item not found
        </h1>
        <EmptyState
          icon="board"
          title="Item not found"
          size={mobile ? "mobile" : "page"}
          action={
            <Link
              href="/board"
              class={`px-btn px-btn--secondary px-btn--${mobile ? "touch" : "md"}`}
            >
              Go to board
            </Link>
          }
        >
          <>
            There is no item <Copyable text={id}>{id}</Copyable> on this board.
          </>
        </EmptyState>
      </div>
    );
  if (!it.view && it.fail) return <ItemLoadError onRetry={it.retry} />;
  if (!it.view) return <ItemSkeleton id={editHead(id)} />;
  return <Form id={id} view={it.view} onView={it.set} fresh={it.fresh} />;
}

type Shown = { outcome: SubmitOutcome; kind: "create" | "save" };

const json = (x: unknown) => JSON.stringify(x);

function boardFilters(system: SystemStatus | null) {
  const { f } = decode(lastQuery() ?? "");
  return { ...f, projects: projectNames(f.projects, system) };
}

/** DS10 note under a field the user changed that also changed remotely. */
function noteFor(k: FieldKey, v: FormValues): string {
  switch (k) {
    case "title":
    case "agent":
    case "model":
      return v[k] ? changedTo(v[k]) : CHANGED;
    case "type":
      return changedTo(typeLabel(v.type));
    case "effort":
      return changedTo(v.effort ? effortLabel(v.effort) : NO_EFFORT);
    case "priority":
      return changedTo(v.priority ? priorityLabel(v.priority) : NOT_SET);
    case "size":
      return changedTo(v.size ? sizeLabel(v.size) : NOT_SET);
    case "category":
      return changedTo(v.category ? categoryLabel(v.category) : NOT_SET);
    default:
      return CHANGED;
  }
}

/** The page h1. Mobile keeps the plain title: the id's copy button sits in the form row below it. */
export function FormTitle({
  id,
  head,
  mobile,
}: {
  id: string | null;
  head: string;
  mobile: boolean;
}) {
  return (
    <h1 class={mobile ? "px-sr-only" : "px-form__h1"} tabindex={-1}>
      {mobile || !id ? (
        head
      ) : (
        <>
          Edit <Copyable text={id}>{id}</Copyable>
        </>
      )}
    </h1>
  );
}

function Form({
  id,
  view,
  onView,
  fresh,
}: {
  id: string | null;
  view: ItemView | null;
  onView?: (v: ItemView, events?: EventView[]) => void;
  fresh?: () => Promise<ItemView | null>;
}) {
  const { writable, system } = useLive();
  const board = useBoard();
  const mobile = useMobile();
  const { url } = useRoute();
  const [init] = useState(() => {
    const q = new URLSearchParams(url.split("?")[1] ?? "").get("from");
    const from = id === null && q && PARAM.id.test(q) ? q : null;
    const entry = board?.entries.find((e) => e.id === from) ?? null;
    const base = view ? fromView(view) : defaults(boardFilters(system), entry, from, system);
    // Choose agent links here with #agent: the Agent field takes focus once its list is read.
    const aim = id !== null && globalThis.location?.hash === "#agent";
    return { from, base, keys: new Keys(), aim };
  });
  const from = init.from;
  const [values, setValues] = useState(init.base);
  const [baseline, setBaseline] = useState(init.base);
  const [notes, setNotes] = useState<Partial<Record<FieldKey, string>>>({});
  const [learned, setLearned] = useState(new Map<FieldKey, string>());
  const [busy, setBusy] = useState(false);
  // F2: a description image still uploading or adding blocks Save and counts as unsaved.
  const [uploading, setUploading] = useState(false);
  const [shown, setShown] = useState<Shown | null>(null);
  const keys = init.keys;
  const banner = useRef<HTMLDivElement>(null);
  const go = useRef<HTMLButtonElement>(null);

  const sealed = view?.status === "done" || view?.status === "abandoned";
  const ro = sealed || view?.writable === false;
  const dirty = !ro && (uploading || !equal(values, baseline));
  const guard = useLeaveGuard(dirty, busy);
  const set = (patch: Partial<FormValues>) => setValues((v) => ({ ...v, ...patch }));

  // R11.3: defaults read `system.repos` and the followed board entry.
  const prefilled = useRef(view !== null || (system !== null && board !== null));
  useEffect(() => {
    if (prefilled.current || !system || !board) return;
    prefilled.current = true;
    const d = defaults(
      boardFilters(system),
      board.entries.find((e) => e.id === from) ?? null,
      from,
      system,
    );
    const where = { project: d.project, repo: d.repo };
    set(where);
    setBaseline((b) => ({ ...b, ...where }));
  }, [system, board]);

  const seen = useRef(view);
  // Fields the last save wrote: their move in the next view is the user's own, not a remote change.
  const own = useRef<FieldKey[]>([]);
  useEffect(() => {
    if (!view || view === seen.current) return;
    seen.current = view;
    const m = merge(values, baseline, view);
    const next = fromView(view);
    const differs = (k: FieldKey) => json(m.values[k]) !== json(next[k]);
    setValues(m.values);
    setBaseline(next);
    setNotes((n) => {
      const out: Partial<Record<FieldKey, string>> = {};
      for (const k of Object.keys(n) as FieldKey[]) if (differs(k)) out[k] = n[k];
      for (const k of m.changed)
        if (differs(k) && !own.current.includes(k)) out[k] = noteFor(k, next);
      own.current = [];
      return out;
    });
  }, [view]);

  useEffect(() => {
    if (shown) banner.current?.focus();
  }, [shown]);

  const painted = useRef(false);
  // B10/B11: once per mount, after the layout effect of the first render with the page h1.
  useLayoutEffect(() => {
    if (painted.current) return;
    painted.current = true;
    if (takeSkeletonFocus()) document.querySelector<HTMLElement>(".px-form h1")?.focus();
    requestAnimationFrame(() => setTimeout(() => performance.mark("pernix:form-paint"), 0));
  }, []);

  const locks = new Map(learned);
  if (view)
    for (const k of locksOf(view))
      if (!locks.has(k)) locks.set(k, lockedIn(view.status, view.outcome));
  const errors = shown?.outcome.errors ?? null;
  const field = (k: FieldKey, helper?: string): FieldState => ({
    readOnly: ro || busy || locks.has(k),
    helper: locks.get(k) ?? notes[k] ?? helper,
    error: errors?.fields[k],
  });

  const leave = (to: string) => {
    guard.clear();
    navigate(to, { replace: true });
  };
  const submit = async () => {
    if (busy || !writable || ro || uploading) return;
    setBusy(true);
    if (id === null) {
      const r = await create(values, keys);
      if (r.id) return leave(`/items/${r.id}`);
      setBusy(false);
      setShown({ outcome: r.outcome, kind: "create" });
      return;
    }
    const base = (await fresh?.()) ?? view;
    if (!base) return setBusy(false);
    const r = await save(id, values, base, keys, baseline);
    const o = r.outcome;
    if (!o.errors && !o.failure && o.unsaved.length === 0) {
      leave(`/items/${id}`);
      return seed(r.view);
    }
    const k = o.errors?.locked;
    if (k)
      setLearned((m) =>
        new Map(m).set(k, o.errors?.fields[k] ?? lockedIn(r.view.status, r.view.outcome)),
      );
    own.current = o.saved;
    onView?.(r.view);
    setBusy(false);
    setShown({ outcome: o, kind: "save" });
  };

  const size = mobile ? "touch" : "md";
  const head = id ? editHead(id) : NEW_ITEM;
  const hint = !ro && (!writable || uploading);
  const actions = [
    <Button
      key="c"
      variant="secondary"
      size={size}
      onClick={() =>
        id ? navigate(`/items/${id}`) : history.state?.px ? history.back() : navigate("/board")
      }
    >
      {CANCEL}
    </Button>,
    !ro && (
      <Button
        key="p"
        ref={go}
        variant="primary"
        size={size}
        disabled={busy || !writable || uploading}
        aria-busy={busy || undefined}
        aria-describedby={hint ? "px-form-hint" : undefined}
        onClick={submit}
      >
        {id ? SAVE : CREATE}
      </Button>
    ),
  ];
  if (mobile) actions.reverse();
  const reconnect = hint && (
    <span id="px-form-hint" class="px-form__hint">
      {writable ? WAIT_UPLOADS : RECONNECT}
    </span>
  );
  const project = view?.project ?? values.project;
  const assignee = view?.assignee;
  const tone = mobile ? "mobile" : "desktop";
  const pkey = project ? projectKey(project, system) : null;

  return (
    <div class="px-form">
      <div class="px-form__header">
        {!mobile && (
          <div style={{ display: "flex", alignItems: "center", gap: "var(--space-2)" }}>
            <IconButton
              icon="chevron-left"
              label="Back"
              size="sm"
              onClick={() =>
                goBack(pkey === null ? "/board" : `/board?project=${encodeURIComponent(pkey)}`)
              }
            />
            <Breadcrumb
              items={[
                { label: "Projects", href: "/projects" },
                ...(project
                  ? [
                      {
                        label: project,
                        href: pkey === null ? undefined : projectHref(pkey),
                      },
                    ]
                  : []),
                { label: id ? <Copyable text={id}>{id}</Copyable> : NEW_ITEM },
              ]}
            />
          </div>
        )}
        <div class="px-form__row">
          <FormTitle id={id} head={head} mobile={mobile} />
          {mobile && id && (
            <Copyable text={id}>
              <span class="px-form__id">{id}</span>
            </Copyable>
          )}
          {view && (
            <StatusChip status={view.status} label={statusText(view.status, view.outcome)} />
          )}
          {!mobile && (
            <div class="px-form__actions">
              {reconnect}
              {actions}
            </div>
          )}
        </div>
      </div>
      {shown && (
        <div ref={banner} tabindex={-1} class="px-form__banner">
          <Failure shown={shown} tone={tone} onRetry={submit} />
        </div>
      )}
      {sealed && id && (
        <Banner
          tone="sealed"
          title={READ_ONLY}
          size={tone}
          action={
            <Copyable text={id}>
              <Link
                class={`px-btn px-btn--secondary px-btn--${mobile ? "touch" : "sm"}`}
                href={`/items/${id}`}
              >
                {openItem(id)}
              </Link>
            </Copyable>
          }
        />
      )}
      {!sealed && view?.writable === false && (
        <Banner tone="info" title={OTHER_LOGIN} size={tone} />
      )}
      {!ro && view && locksOf(view).size > 0 && assignee && typeof assignee === "object" && (
        <Banner
          tone="info"
          title={assignedTo(assignee.agent.agent)}
          size={tone}
          action={
            <Button
              variant="secondary"
              size={mobile ? "touch" : "sm"}
              onClick={() => {
                const g = beginMove(view.id, view.status, {
                  item: view,
                  onApplied: (v, e) => onView?.(v, e),
                  fresh,
                });
                choose(g, "planned").finally(() => g.close());
              }}
            >
              {MOVE_TO_PLANNED}
            </Button>
          }
        >
          {ASSIGNED_BODY}
        </Banner>
      )}
      <div class="px-form__cols">
        <MainPanel
          values={values}
          set={set}
          field={field}
          mobile={mobile}
          item={id}
          saved={view ? fromView(view) : null}
          followUp={from}
          sizeHelp={
            view?.size === "tiny" && values.type === "spec" && values.size === ""
              ? CHOOSE_SIZE
              : null
          }
          onUploading={setUploading}
          submit={go}
          roHelp={
            view && sealed
              ? sealedReadOnly(statusText(view.status, view.outcome))
              : ro
                ? READ_ONLY
                : null
          }
        />
        <SidePanels
          values={values}
          set={set}
          field={field}
          mobile={mobile}
          system={system}
          board={board}
          view={view}
          baseSkips={baseline.skips}
          depErrors={errors?.deps ?? {}}
          aim={init.aim}
        />
      </div>
      {mobile && (
        <div class="px-form__footer">
          {reconnect}
          {actions}
        </div>
      )}
      {guard.dialog}
    </div>
  );
}

const sentence = (...parts: (Seg[] | string | null | undefined)[]): Seg[] =>
  joinSegs(
    parts.flatMap((p) => (p ? [typeof p === "string" ? [p] : p] : [])),
    " ",
  );

export function Failure({
  shown: { outcome: o, kind },
  tone,
  onRetry,
}: {
  shown: Shown;
  tone: "mobile" | "desktop";
  onRetry: () => void;
}) {
  const e = o.errors;
  const n = e ? errorCount(e) : 0;
  let title: Seg[];
  let body: Seg[] | null;
  if (kind === "create") {
    title = n ? [countText(n)] : (e?.banner ?? [CREATE_FAILED]);
    body =
      segsText(title) === CREATE_FAILED ? null : sentence(n ? e?.banner : null, NOTHING_CREATED);
  } else {
    title = n ? [countText(n)] : (e?.banner ?? [SAVE_FAILED]);
    body = sentence(n ? e?.banner : null, savedText(o.saved, o.unsaved));
  }
  const fields = Object.keys(e?.fields ?? {}) as FieldKey[];
  const deps = Object.keys(e?.deps ?? {});
  const focus = (sel: string) =>
    document
      .querySelector<HTMLElement>(
        `${sel} :is(input:not([type=hidden]), textarea, button, [tabindex="0"])`,
      )
      ?.focus();
  return (
    <Banner
      tone="error"
      role="alert"
      title={<Segs segs={title} />}
      size={tone}
      action={
        o.failure === "network" && (
          <Button variant="secondary" size={tone === "mobile" ? "touch" : "sm"} onClick={onRetry}>
            {RETRY}
          </Button>
        )
      }
    >
      {(body || fields.length > 0 || deps.length > 0) && (
        <>
          {body && <Segs segs={body} />}
          {(fields.length > 0 || deps.length > 0) && (
            <span class="px-form__fixes">
              {fields.map((k) => (
                <button
                  key={k}
                  type="button"
                  class="px-form__fix"
                  onClick={() => focus(`[data-field="${k}"]`)}
                >
                  {fieldKeyLabel(k)}
                </button>
              ))}
              {deps.map((d) => (
                <button
                  key={d}
                  type="button"
                  class="px-form__fix"
                  onClick={() => focus(`[data-dep="${CSS.escape(d)}"]`)}
                >
                  {d}
                </button>
              ))}
            </span>
          )}
        </>
      )}
    </Banner>
  );
}
