import { createPortal, type RefObject, type VNode } from "preact";
import { useContext, useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type {
  Board,
  DocKind,
  EventView,
  FlagReason,
  ItemView,
  Pre,
  PreconditionReport,
  Stage,
  Status,
  SystemStatus,
} from "../api";
import { canStart, isGone, itemAssigned, offReason, sendApplied } from "../assign/model";
import { sortedFlags, standingChip, waitText } from "../board/Card";
import { loadMoveUi, type MoveUi, prefetch } from "../board/drag";
import { prefetchForm } from "../form/lazy";
import { useConsultations, useLive } from "../live";
import { announcement, beginMove, choose, current, type Gesture, targetsOf } from "../move/flow";
import { dialogFor } from "../move/needs";
import { Link, navigate } from "../router";
import { canRestart, closing, docNeeded, flagReasonText, limitsOf } from "../text/flags";
import { isStanding, projectKey, type Seg, segsText, statusText, typeLabel } from "../text/labels";
import { assertNever } from "../text/never";
import { age } from "../time";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Copyable } from "../ui/Copyable";
import { FlagChip, Info, waitHref } from "../ui/FlagChip";
import { Icon } from "../ui/Icon";
import { IconButton } from "../ui/IconButton";
import { Menu, type MenuItem } from "../ui/Menu";
import { Popover } from "../ui/Popover";
import { StatusChip } from "../ui/StatusChip";
import { TermLink } from "../ui/TermLink";
import { TypeChip } from "../ui/TypeChip";
import { toast } from "../ui/toasts";
import { type ChipCtx, chipInfo, draftInfo, topLabel } from "./chips";
import type { Answer, Kind } from "./confirm";
import { LinkTip } from "./LinkTip";
import { InDialog } from "./lazy";
import { type Doing, type Main, mainAction } from "./mainAction";
import { part } from "./panels";
import { prView } from "./pr";
import { sealView } from "./seal";

const confirm = part("Confirm", () => import("./confirm"));

export const terminal = (v: ItemView) => v.status === "done" || v.status === "abandoned";

type Open = { g: Gesture; anchor?: HTMLElement; to?: Status };
type Ask = {
  kind: Kind;
  /** Round-cap stage when this opening started; kept if the flag clears while open (DS7). */
  stage: Stage | null;
  send(reason?: string, coord?: string): Promise<Answer>;
  busy: boolean;
  error: Seg[] | null;
};

/** DS7: what the flags ask of the human; Approve merge and Override only on a writable, live item. */
export function humanActions(v: ItemView) {
  const ro = terminal(v) || !v.writable;
  const review: DocKind[] = [];
  let merge = false;
  const limits = limitsOf(v);
  const threads: string[] = [];
  let openSystem = false;
  for (const { reason: r } of v.flags) {
    if (typeof r === "object") {
      if ("doc-approval" in r) {
        if (docNeeded(r["doc-approval"], v)) review.push(r["doc-approval"]);
      } else if ("thread-turn" in r) threads.push(r["thread-turn"]);
      else if (
        !("dependency" in r || "round-cap" in r || "expert-waiting" in r || "agent-stopped" in r)
      )
        assertNever(r, "");
      continue;
    }
    switch (r) {
      case "merge-permission":
        merge = !ro && !v.pr?.merged;
        break;
      case "ci-auth":
      case "ci-stalled":
        openSystem = true;
        break;
      case "agent-blocked":
      case "dag-cap":
      case "capacity":
      case "proposal":
      case "pr-verdict":
      case "qa-env":
      case "dispatch-failed":
      case "dispatch-lost":
      case "terminal-gone":
      case "no-heartbeat":
      case "paused":
      case "seal-mismatch":
      case "merge-refused":
      case "start-requested":
      case "pr-conflict":
      case "spike-review":
      case "agent-unreachable":
      case "no-agent":
      case "asked":
      case "close":
        break;
      default:
        assertNever(r, "");
    }
  }
  const revoke = !ro && v.status === "pr" && v.pr?.permission != null && v.pr.merged === null;
  return {
    review,
    merge,
    cap: ro ? null : limits.round,
    dag: !ro && limits.dag,
    revoke,
    restore: sealView(v)?.restore === true,
    threads,
    openSystem,
  };
}

/** Every precondition a refused Move to Planned lists as failed. */
function failedFor(v: ItemView): readonly Pre[] {
  const t =
    v.status === "draft" && v.writable ? targetsOf(v).find((t) => t.to === "planned") : undefined;
  return t?.kind === "rejected" ? (t.missing ?? []) : [];
}

const expertWait = (v: ItemView): string | undefined => {
  for (const { reason: r } of v.flags)
    if (typeof r === "object" && "expert-waiting" in r) return r["expert-waiting"];
  return undefined;
};

export function useExpertName(v: ItemView): string | undefined {
  const wait = expertWait(v);
  const list = useConsultations(v.id, wait !== undefined);
  return list?.find((s) => s.id === wait)?.expertName;
}

function afterId(info: string, id: string, board: Board | null): string {
  const titled = board?.entries.some((e) => e.id === id);
  // Without a title the sentence can start with "It", which the id replaces.
  return !titled && info.startsWith("It ") ? info.slice(2) : `: ${info}`;
}

export type StartAction = "start" | "restart" | null;

/** Reasons a restart of the open assignment resolves, besides a gone terminal. */
const RESTART = new Set<FlagReason>(["dispatch-failed", "dispatch-lost", "no-heartbeat"]);

/** The open assignment's run is dead or silent: a restart or a drop helps. */
const stuck = (v: ItemView) =>
  !terminal(v) && (isGone(v) || v.flags.some((f) => RESTART.has(f.reason)));

/** The daemon refuses a start request on this, but not on the item limit. */
function waitsOnDeps(v: ItemView): string | undefined {
  if (v.status !== "planned") return;
  for (const t of targetsOf(v))
    if (t.kind === "rejected" && t.missing?.some((p) => p.endsWith("-edges"))) return t.text;
}

export function startAction(v: ItemView): StartAction {
  if (canRestart(v.status) && stuck(v)) return "restart";
  if (v.writable && canStart(v)) return "start";
  return null;
}

const START_DONE = { start: "Start requested.", restart: "Restart requested." };
const START_FAILED = "Couldn't send the start request. Try again.";

export type HeaderAction = "agent" | "planned" | "move" | "edit" | "pr";

export function actionsFor(
  v: ItemView,
  canMove: boolean,
  plannedAllowed: boolean,
  failed: readonly Pre[] = [],
): HeaderAction[] {
  const move = canMove && !terminal(v);
  const edit = !terminal(v) && v.writable;
  const out: HeaderAction[] = [];
  if (v.status === "draft") {
    if (edit && (failed.includes("agent-set") || failed.includes("model-set"))) out.push("agent");
    else if (move && plannedAllowed) out.push("planned");
    if (edit) out.push("edit");
    if (move) out.push("move");
  } else {
    if (move) out.push("move");
    if (edit) out.push("edit");
  }
  if (prView(v)?.prHref) out.push("pr");
  return out;
}

export function doingsOf(
  v: ItemView,
  canMove: boolean,
  writable: boolean,
  system: SystemStatus | null,
): Main {
  return mainAction(v, {
    canMove,
    planned:
      canMove &&
      v.status === "draft" &&
      targetsOf(v).some((t) => t.to === "planned" && t.kind === "allowed"),
    held: waitsOnDeps(v) ?? (v.startRequest ? flagReasonText("start-requested") : undefined),
    offline: offReason(v, writable, system),
  });
}

/** Holds a popup below its button, outside the top: the top lies under the app bar. */
function Over({ anchor, children }: { anchor: RefObject<HTMLElement | null>; children: VNode }) {
  const box = useRef<HTMLDivElement>(null);
  // Set in render too: the popup reads its place before an effect here runs.
  const at = () => {
    const r = anchor.current?.getBoundingClientRect();
    return (
      r && {
        top: `${r.top}px`,
        left: `${r.left}px`,
        width: `${r.width}px`,
        height: `${r.height}px`,
      }
    );
  };
  useLayoutEffect(() => {
    const top = anchor.current?.closest(".px-item__top");
    const place = () => {
      if (box.current) Object.assign(box.current.style, at());
    };
    // Capture: before the popup reads its place.
    addEventListener("resize", place, true);
    const size = new ResizeObserver(place);
    if (top) size.observe(top);
    return () => {
      removeEventListener("resize", place, true);
      size.disconnect();
    };
  }, []);
  return (
    <div ref={box} class="px-over" style={at()}>
      {children}
    </div>
  );
}

function Title({ text }: { text: string }) {
  const h1 = useRef<HTMLHeadingElement>(null);
  const [cut, setCut] = useState(false);
  const [whole, setWhole] = useState(false);
  useLayoutEffect(() => setWhole(false), [text]);
  useLayoutEffect(() => {
    if (whole || !h1.current) return;
    const read = () => {
      const t = h1.current?.querySelector(".px-ihead__text");
      if (t) setCut(t.scrollHeight > t.clientHeight + 1);
    };
    read();
    const size = new ResizeObserver(read);
    size.observe(h1.current);
    return () => size.disconnect();
  }, [text, whole]);
  const t = <span class={`px-ihead__text${whole ? " px-ihead__text--whole" : ""}`}>{text}</span>;
  return (
    <h1 ref={h1} class="px-ihead__h1" tabindex={-1}>
      {cut ? (
        <button
          type="button"
          class="px-ihead__cut"
          aria-expanded={whole}
          onClick={() => getSelection()?.toString() || setWhole(!whole)}
        >
          {t}
        </button>
      ) : (
        t
      )}
    </h1>
  );
}

export function Header({
  view: v,
  mobile,
  canMove,
  system,
  now,
  set,
  fresh,
}: {
  view: ItemView;
  mobile: boolean;
  canMove: boolean;
  system: SystemStatus | null;
  now: number;
  /** `useItem().set`: a 200's `Applied.itemView` replaces the view without a second read. */
  set(v: ItemView, events: EventView[]): void;
  fresh(read?: boolean): Promise<ItemView | null>;
}) {
  const { writable, board } = useLive();
  const dialog = useContext(InDialog);
  const expert = useExpertName(v);
  const move = canMove && !terminal(v);
  const planned =
    move && v.status === "draft" ? targetsOf(v).find((t) => t.to === "planned") : undefined;
  const [open, setOpen] = useState<Open | null>(null);
  const [failed, setFailed] = useState<{ g: Gesture; report: PreconditionReport } | null>(null);
  const [ui, setUi] = useState<MoveUi | null>(null);
  const [lazy, setLazy] = useState<"loading" | "failed" | null>(null);
  const [mod, setMod] = useState<typeof import("./confirm") | null>(null);
  const [ask, setAskState] = useState<Ask | null>(null);
  const [lost, setLost] = useState<Kind | null>(null);
  const [starting, setStarting] = useState(false);
  const [pop, setPop] = useState<"menu" | "waiting" | null>(null);
  const askRef = useRef(ask);
  // The ref moves with the setter, so a reply landing before the next render sees a close.
  const setAsk = (a: Ask | null) => {
    askRef.current = a;
    setAskState(a);
  };
  const pending = useRef<(() => void) | null>(null);
  const head = useRef<HTMLDivElement>(null);
  const tips = useRef<{ refresh(): void; stop(): void } | null>(null);
  const dots = useRef<HTMLButtonElement>(null);
  const caret = useRef<HTMLButtonElement>(null);

  const seeded = () => beginMove(v.id, v.status, { item: v, onApplied: set, fresh });
  const openRef = useRef(open);
  openRef.current = open;
  // A new view while Move to is open replaces its gesture, so targets follow the one item read.
  useEffect(() => {
    const o = openRef.current;
    if (!o) return;
    o.g.close();
    setOpen({ ...o, g: seeded() });
  }, [v]);
  useEffect(
    () => () => {
      pending.current = null;
      openRef.current?.g.close();
    },
    [],
  );
  useEffect(() => {
    if (canMove) return;
    pending.current = null;
    setLazy(null);
    openRef.current?.g.close();
    setOpen(null);
  }, [canMove]);

  // DS18: Move to and its dialogs load on the first gesture; a failed load keeps the gesture for Retry.
  const withUi = (run: () => void) => {
    if (ui) return run();
    pending.current = run;
    setLazy("loading");
    loadMoveUi().then(
      (m) => {
        if (pending.current !== run) return;
        pending.current = null;
        setUi(m);
        setLazy(null);
        run();
      },
      () => {
        if (pending.current === run) setLazy("failed");
      },
    );
  };
  const retry = () => {
    const run = pending.current;
    if (run) withUi(run);
  };
  const moveTo = (anchor: HTMLElement) => withUi(() => setOpen({ g: seeded(), anchor }));
  const toPlanned = (anchor: HTMLElement) => {
    if (planned?.kind === "allowed") withUi(() => void planTo(anchor));
  };
  const planTo = async (anchor: HTMLElement) => {
    const g = seeded();
    await current(g);
    const t = g.targets?.find((x) => x.to === "planned");
    if (t?.kind !== "allowed") return g.close();
    if (dialogFor("planned", t.needs, t.hold) !== "none") {
      setOpen({ g, anchor, to: "planned" });
      return;
    }
    const r = await choose(g, "planned");
    g.close();
    if (r) setFailed({ g, report: r.failed });
  };
  const close = () => {
    open?.g.close();
    setOpen(null);
  };
  const drop = (anchor: HTMLElement) =>
    withUi(() => setOpen({ g: seeded(), anchor, to: "planned" }));
  const start = async (kind: "start" | "restart") => {
    setStarting(true);
    const say = announcement.set;
    await sendApplied(
      v.id,
      { kind: "request-start" },
      START_FAILED,
      { set, fresh, say },
      START_DONE[kind],
      { item: v },
    );
    setStarting(false);
  };

  // DS1: the confirm group loads on the gesture; a failed load keeps the gesture for Retry.
  const openAsk = (kind: Kind) => {
    const stage = humanActions(v).cap;
    setLost(null);
    confirm.load().then(
      (m) => {
        setMod(m);
        setAsk({ kind, stage, send: m.opening(kind, v.id), busy: false, error: null });
      },
      () => setLost(kind),
    );
  };
  // DS9: the send promise lives here, so a 200 or refusal after the dialog closed still lands.
  const sendAsk = async (reason?: string, coord?: string) => {
    const a = askRef.current;
    if (!a || a.busy || !mod) return;
    setAsk({ ...a, busy: true, error: null });
    const r = await a.send(reason, coord);
    const shown = askRef.current?.send === a.send;
    if (r.ok) {
      if (r.applied?.itemView) set(r.applied.itemView, r.applied.events);
      // Restore adds no history event, so nothing else re-reads the item (R4.7).
      else void fresh(a.kind === "restore");
      toast("success", mod.DONE[a.kind]);
      announcement.set(mod.DONE[a.kind]);
      if (shown) setAsk(null);
    } else if (shown) setAsk({ ...a, busy: false, error: r.error });
    else toast("error", segsText(r.error));
  };

  const size = mobile ? "touch" : "sm";
  const { main, waiting, menu } = doingsOf(v, canMove, writable, system);
  const missing = failedFor(v);
  const human = humanActions(v);
  const hrefOf = (d: Doing): string | undefined => {
    switch (d.id) {
      case "thread":
        return `/items/${v.id}/threads?thread=${d.thread}`;
      case "review":
        return `/items/${v.id}/docs?doc=${d.doc}`;
      case "agent":
        return `/items/${v.id}/edit#agent`;
      case "edit":
        return `/items/${v.id}/edit`;
      case "system":
        return "/system";
      default:
        return undefined;
    }
  };
  const run = (d: Doing, anchor: HTMLElement) => {
    switch (d.id) {
      case "start":
      case "restart":
        return void start(d.id);
      case "planned":
        return toPlanned(anchor);
      case "move":
        return moveTo(anchor);
      case "drop":
        return drop(anchor);
      case "merge":
      case "revoke":
      case "restore":
        return openAsk(d.id);
      case "override":
        return openAsk(human.cap ? "override" : "dag");
      case "pr": {
        const href = prView(v)?.prHref;
        if (href) window.open(href, "_blank", "noopener");
        return;
      }
      default: {
        const href = hrefOf(d);
        if (href) navigate(href);
      }
    }
  };
  const warm = (...ds: Doing[]) => {
    for (const { id } of ds)
      if (id === "move" || id === "planned" || id === "drop") prefetch();
      else if (id === "agent" || id === "edit") prefetchForm();
      else if (id === "merge") confirm.prefetch();
  };
  const sending = (d: Doing) => starting && (d.id === "start" || d.id === "restart");
  const primary = (d: Doing) => {
    const href = hrefOf(d);
    const on = { onPointerEnter: () => warm(d), onFocus: () => warm(d) };
    return href ? (
      <Link class={`px-btn px-btn--primary px-btn--${size}`} href={href} {...on}>
        {d.label}
      </Link>
    ) : (
      <Button
        variant="primary"
        size={size}
        aria-busy={sending(d)}
        disabled={!!d.disabled || sending(d)}
        title={d.disabled}
        onClick={(e) => run(d, e.currentTarget)}
        {...on}
      >
        {d.label}
      </Button>
    );
  };
  const groups = [menu.steps, menu.item, menu.rare]
    .filter((g) => g.length > 0)
    .map((g) => ({
      items: g.map(
        (d): MenuItem => ({
          label: d.label,
          helper: d.disabled ?? d.helper,
          disabled: !!d.disabled || sending(d),
          onSelect: () => dots.current && run(d, dots.current),
        }),
      ),
    }));
  const inMenu = [...menu.steps, ...menu.item, ...menu.rare];
  const many = waiting.length > 1 ? `${waiting.length} things wait for you` : null;
  const split = many !== null && waiting.some((w) => w.action);
  const list = many && (
    <button
      ref={caret}
      type="button"
      class={`px-btn px-btn--${split ? "primary" : "secondary"} px-btn--${size} px-ihead__caret`}
      aria-label={many}
      aria-haspopup="dialog"
      aria-expanded={pop === "waiting"}
      onClick={() => setPop(pop === "waiting" ? null : "waiting")}
    >
      {split ? waiting.length : many}
      <Icon name="chevron-down" />
    </button>
  );
  const followUp = v.status === "done" && (
    <Link
      class={`px-btn px-btn--secondary px-btn--${size}`}
      href={`/items/new?from=${v.id}`}
      onPointerEnter={prefetchForm}
      onFocus={prefetchForm}
    >
      New follow-up
    </Link>
  );
  const wide = !!main || !!many || followUp;
  const gone = (pop === "waiting" && !many) || (pop === "menu" && groups.length === 0);
  useEffect(() => {
    if (gone) setPop(null);
  }, [gone]);
  const st = v.standing;
  const raised =
    st?.red && !v.flags.some((f) => isStanding(f.reason)) ? [...v.flags, st.red] : v.flags;
  const flags = sortedFlags(raised, itemAssigned(v), st?.foremanLate);
  const still = standingChip(st, now);
  const ctx: ChipCtx = {
    entries: board?.entries,
    inProgress: board?.inProgress ?? system?.inProgress,
    main: main?.id,
    expert,
  };
  const chips = flags
    .filter((f) => !(f.reason === "merge-permission" && closing(v)))
    .map((f) => ({
      kind: f.look,
      label: topLabel(f.reason, v) ?? f.label,
      age: age(f.raisedAt, now),
      href: f.kind === "waiting-human" ? waitHref(v.id, v.flags) : null,
      info: chipInfo(f, v, ctx),
      dep:
        typeof f.reason === "object" && "dependency" in f.reason
          ? f.reason.dependency.target
          : undefined,
    }));
  const draft = draftInfo(missing);
  const tipped = !!draft || !!still?.info || chips.some((c) => c.info && !c.dep);
  useEffect(() => {
    const el = head.current;
    if (!el || !tipped) return;
    let gone = false;
    void import("../board/tips").then(
      ({ attachTips }) => {
        if (!gone) tips.current = attachTips(el, ".px-ihead");
      },
      () => {},
    );
    return () => {
      gone = true;
      tips.current?.stop();
      tips.current = null;
    };
  }, [tipped]);
  useEffect(() => tips.current?.refresh());
  const pkey = projectKey(v.project, system);
  // Not in the top: its layer lies under the app bar.
  const layer = head.current?.closest(".px-item");
  const over = (
    <>
      {pop === "menu" && groups.length > 0 && (
        <Over anchor={dots}>
          <Menu label="More" groups={groups} opener={dots} onClose={() => setPop(null)} />
        </Over>
      )}
      {pop === "waiting" && many && (
        <Over anchor={caret}>
          <Popover label={many} opener={caret} onClose={() => setPop(null)}>
            {waiting.map((w, i) => {
              const d = w.action;
              const term = v.waits?.find((x) => x.since === w.since && waitText(x) === w.text);
              return d ? (
                <button
                  key={d.thread ?? d.doc ?? d.id}
                  type="button"
                  class="px-ihead__wait"
                  onPointerEnter={() => warm(d)}
                  onFocus={() => warm(d)}
                  onClick={() => {
                    setPop(null);
                    if (caret.current) run(d, caret.current);
                  }}
                >
                  <strong>{d.label}</strong>
                  <span>{w.text}</span>
                </button>
              ) : (
                <div key={term?.terminal ?? i} class="px-ihead__wait">
                  <strong>{w.text}</strong>
                  {term && <TermLink handle={term.terminal} />}
                </div>
              );
            })}
          </Popover>
        </Over>
      )}
      {mod && ask && (
        <mod.ConfirmAction
          kind={ask.kind}
          view={v}
          stage={ask.stage}
          files={sealView(v)?.files ?? []}
          busy={ask.busy}
          error={ask.error}
          onConfirm={sendAsk}
          onClose={() => setAsk(null)}
        />
      )}
      {ui && open && (
        <ui.MoveTo
          gesture={open.g}
          to={open.to}
          anchor={open.anchor}
          mobile={mobile}
          onDone={close}
        />
      )}
      {ui && failed && (
        <ui.FailedDialog
          id={v.id}
          to="planned"
          report={failed.report}
          item={failed.g.item}
          onClose={() => setFailed(null)}
        />
      )}
    </>
  );
  return (
    <div class="px-ihead" ref={head}>
      <div class="px-ihead__meta">
        {!mobile && !dialog && (
          <IconButton
            icon="chevron-left"
            label="Back"
            size="sm"
            onClick={() =>
              navigate(pkey === null ? "/board" : `/board?project=${encodeURIComponent(pkey)}`)
            }
          />
        )}
        {!mobile && !dialog && (
          <Copyable text={v.id}>
            <span class="px-ihead__id">{v.id}</span>
          </Copyable>
        )}
        <TypeChip type={v.type} label={typeLabel(v.type)} />
        <span class="px-ihead__state">
          <StatusChip status={v.status} label={statusText(v.status, v.outcome)} />
          {draft && <Info text={draft} />}
        </span>
        {chips.map(({ dep, info, ...c }) => (
          <FlagChip
            key={c.label}
            {...c}
            info={info}
            tail={dep && info && <LinkTip key={dep} id={dep} text={afterId(info, dep, board)} />}
          />
        ))}
        {closing(v) && <FlagChip kind="quiet" label="Merged" age="" />}
        {still && <FlagChip kind="quiet" {...still} />}
      </div>
      <div class={`px-ihead__line${wide ? " px-ihead__line--wide" : ""}`}>
        <Title text={v.title} key={v.id} />
        {(wide || groups.length > 0) && (
          <div class="px-ihead__actions">
            {split ? (
              <span class="px-split">
                {main && primary(main)}
                {list}
              </span>
            ) : (
              <>
                {main && primary(main)}
                {list}
              </>
            )}
            {followUp}
            {groups.length > 0 && (
              <button
                ref={dots}
                type="button"
                class={`px-iconbtn px-iconbtn--ghost px-iconbtn--${size}`}
                aria-label="More"
                title="More"
                aria-haspopup="menu"
                aria-expanded={pop === "menu"}
                onClick={() => setPop(pop === "menu" ? null : "menu")}
                onPointerEnter={() => warm(...inMenu)}
                onFocus={() => warm(...inMenu)}
              >
                <Icon name="more" />
              </button>
            )}
          </div>
        )}
      </div>
      {lazy === "loading" && (
        <Banner
          tone="info"
          role="status"
          title="Loading Move to…"
          size={mobile ? "mobile" : "desktop"}
        />
      )}
      {lazy === "failed" && (
        <Banner
          tone="error"
          role="alert"
          title="Can't load Move to"
          size={mobile ? "mobile" : "desktop"}
          action={
            <Button variant="secondary" size={size} onClick={retry}>
              Retry
            </Button>
          }
        />
      )}
      {lost && (
        <Banner
          tone="error"
          role="alert"
          title="Can't load this dialog"
          size={mobile ? "mobile" : "desktop"}
          action={
            <Button variant="secondary" size={size} onClick={() => openAsk(lost)}>
              Retry
            </Button>
          }
        />
      )}
      {layer ? createPortal(over, layer) : over}
    </div>
  );
}
