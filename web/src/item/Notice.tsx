import type { ComponentChildren } from "preact";
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import type {
  ActorView,
  AgentWait,
  AttachmentView,
  Board,
  EventView,
  FlagReason,
  ItemView,
  Op,
  Stage,
} from "../api";
import { isGone, offReason, openAssignment, sendApplied } from "../assign/model";
import { waitText } from "../board/Card";
import { ResumeAction } from "../board/PausedBanner";
import { useBoard, useLive } from "../live";
import { announcement } from "../move/flow";
import { capTitle, openReport, reportOf } from "../reports/cap";
import { Link } from "../router";
import { capHolds, deciders, flagReasonText, limitsOf, OVER } from "../text/flags";
import { actorText, redCauseText } from "../text/history";
import { agentLabel, agentModel } from "../text/labels";
import { itemPauseBanner, restartSentence } from "../text/pause";
import { age, hhmm, useNow } from "../time";
import { AgentTag } from "../ui/Assignee";
import { Banner, type BannerTone } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Copyable } from "../ui/Copyable";
import { TermLink } from "../ui/TermLink";
import { Who } from "../ui/Who";
import { dayText } from "./HistoryList";
import { keepLine, scrollerOf } from "./ItemTop";
import { lwwNotice } from "./lww";
import { changes, useGesture } from "./panels";
import { prView } from "./pr";
import { sealView } from "./seal";

export type Tone = BannerTone;
type LinkAction = {
  label: string;
  href: string;
  external?: boolean;
  copy?: string;
};
export type NoticeAction = LinkAction | { label: string; changes: true };
export type NoticeData = {
  tone: Tone;
  title: ComponentChildren;
  body: ComponentChildren;
  action?: NoticeAction;
  resume?: true;
  /** The start request: the one banner with "Cancel request". */
  request?: true;
};

/** D22: inside a sentence the foreman reads "the foreman". */
const inSentence = (a: ActorView) =>
  typeof a === "object" && a.agent.foreman ? `the foreman · ${a.agent.handle}` : actorText(a);

function lastStatusTo(v: ItemView, to: string) {
  for (let i = v.history.length - 1; i >= 0; i--) {
    const op: Op = v.history[i].op;
    if (typeof op === "object" && "status" in op && op.status.to === to) return v.history[i];
  }
  return undefined;
}

const ofStage = (s: Stage) => (a: AttachmentView) => reportOf(a) === (s === "qa" ? "qa" : "review");

/** DS7: ordinal from the stage's rejections (no cap: design 06 shows none), link to that stage's latest report. */
function capNotice(v: ItemView, s: Stage): NoticeData {
  const last = v.attachments.filter(ofStage(s)).sort((a, b) => b.at - a.at)[0];
  return {
    tone: "warning",
    title: capTitle(s === "qa" ? v.qa.rejections : v.review.rejections, s),
    body: capHolds(s, v) ? `${deciders(v)} can override it with a reason.` : OVER,
    action: last && {
      label: openReport(last.name),
      href: `/items/${v.id}/reports?report=${encodeURIComponent(last.id)}`,
    },
  };
}

function limitNotice(v: ItemView, r: FlagReason): NoticeData {
  if (typeof r === "object" && "round-cap" in r) return capNotice(v, r["round-cap"]);
  return {
    tone: "warning",
    title: flagReasonText("dag-cap", v),
    body:
      v.type === "spec"
        ? `${deciders(v)} can override the limit${v.status === "in-progress" ? "" : " once the item is In Progress again"}.`
        : OVER,
  };
}

function goneNotice(v: ItemView): NoticeData {
  const open = openAssignment(v);
  const l = open?.liveness;
  const flag = v.flags.find((f) => f.kind === "attention" && f.reason === "terminal-gone");
  const at = l ? (l.heartbeat ?? l.since) : (flag?.raisedAt ?? v.statusSince);
  const agent = typeof open?.actor === "object" ? open.actor.agent.agent : v.agent;
  return {
    tone: "error",
    title: `${agent ? agentLabel(agent) : "The agent"}'s terminal is gone`,
    body: `No heartbeat since ${hhmm(at)}.`,
    action: { label: "Open history", href: `/items/${v.id}/history` },
  };
}

function waitsNotice(waits: AgentWait[], now: number): NoticeData {
  const rows = [...waits].sort((a, b) => a.since - b.since);
  return {
    tone: "warning",
    title: rows.length === 1 ? "An agent waits for you" : `${rows.length} agents wait for you`,
    body: (
      <>
        {rows.map((w) => (
          <span key={w.terminal} class="px-wait">
            <span class="px-wait__what">
              <strong>{waitText(w)}</strong>{" "}
              <span class="px-wait__since">
                since {hhmm(w.since)} · {age(w.since, now)}
              </span>
            </span>
            <span class="px-wait__who">
              <AgentTag who={{ agent: w.agent, model: w.model }} size="sm" state="blocked" />
              <TermLink handle={w.terminal} />
            </span>
          </span>
        ))}
        <span class="px-wait__end">Answer in its terminal. Pernix never answers for you.</span>
      </>
    ),
  };
}

/** More urgent than a limit, in order: tampered, gone, paused, waits. */
function urgentNotice(
  v: ItemView,
  board: Board | null | undefined,
  now: number,
): NoticeData | null {
  const seal = sealView(v);
  if (seal)
    return {
      tone: "error",
      title: seal.title,
      body: seal.body,
      action: seal.showChanges ? { label: seal.showChanges, changes: true } : undefined,
    };
  if (isGone(v)) return goneNotice(v);
  const pause = board?.pauses?.find((p) => p.project === v.project);
  if (pause) {
    const banner = itemPauseBanner(pause, now);
    return {
      tone: "warning",
      title: banner.title,
      body: (
        <>
          {banner.lines[0]}
          <br />
          {restartSentence(board?.restart ?? [], [pause])}
        </>
      ),
      resume: true,
    };
  }
  return v.waits?.length ? waitsNotice(v.waits, now) : null;
}

function requestNotice(v: ItemView): NoticeData | null {
  if (!v.startRequest) return null;
  const am = v.agent ? agentModel(v.agent, v.model) : "it";
  return {
    tone: "info",
    title: v.startRequest.restart ? "Restart requested" : "Start requested",
    body: `Waiting for the foreman to start ${am}.`,
    action: { label: "No foreman running?", href: "/settings#start-a-foreman" },
    request: true,
  };
}

/** The first notice that holds, in order: urgent ones, limits, start request, then the rest. */
export function noticeFor(
  v: ItemView,
  replacedTitle?: string,
  board?: Board | null,
  now = 0,
): NoticeData | null {
  const urgent = urgentNotice(v, board, now);
  if (urgent) return urgent;
  const limit = limitsOf(v).reasons[0];
  if (limit) return limitNotice(v, limit);
  const req = requestNotice(v);
  if (req) return req;
  const lww = lwwNotice(v);
  if (lww)
    return {
      ...lww,
      tone: "info",
      action: { label: "View history", href: `/items/${v.id}/history` },
    };
  const pr = v.status === "pr" ? v.pr : null;
  if (pr && typeof pr.ci === "object") {
    const p = prView(v);
    const run = p?.runHref;
    return {
      tone: "warning",
      title: p?.failing ? `CI failed on ${p.failing}` : "CI failed",
      body: redCauseText(pr.ci.red),
      action: run ? { label: "Open run", href: run, external: true } : undefined,
    };
  }
  if (v.status === "done" && v.outcome === "closed-without-pr") {
    const h = lastStatusTo(v, "done");
    const op = h && typeof h.op === "object" && "status" in h.op ? h.op.status : null;
    const by = h?.actor ?? v.createdBy;
    const reason = op?.reason ? ` Reason: ${op.reason}` : "";
    const words = op?.quote ? ` Your words: “${op.quote}”` : "";
    return {
      tone: "sealed",
      title: `Closed without a pull request · ${dayText(h?.at ?? v.statusSince)}`,
      body: (
        <>
          Closed by <Who a={by} text={inSentence} />.{reason}
          {words} This item is read-only.
        </>
      ),
    };
  }
  if (v.status === "done")
    return {
      tone: "sealed",
      title: `Done · sealed ${dayText(v.statusSince)}`,
      body: "This item is read-only.",
    };
  if (v.status === "abandoned") {
    const h = lastStatusTo(v, "abandoned");
    const op = h && typeof h.op === "object" && "status" in h.op ? h.op.status : null;
    const by = h?.actor ?? v.createdBy;
    const forYou = op?.quote && by !== "human" ? " for you" : "";
    const said = `${op?.reason ? `“${op.reason}” ` : ""}${op?.quote ? `Quote: “${op.quote}” ` : ""}`;
    const when = dayText(h?.at ?? v.statusSince);
    const sup = typeof v.outcome === "object" && v.outcome ? v.outcome.superseded : null;
    if (sup)
      return {
        tone: "sealed",
        title: (
          <>
            Replaced by {replacedTitle || <Copyable text={sup}>{sup}</Copyable>} · {when}
          </>
        ),
        body: (
          <>
            Closed by <Who a={by} text={inSentence} />
            {forYou}. {said}This item is read-only.
          </>
        ),
        action: { label: `Open ${sup}`, href: `/items/${sup}`, copy: sup },
      };
    return {
      tone: "sealed",
      title: (
        <>
          Abandoned by <Who a={by} text={inSentence} />
          {forYou} · {when}
        </>
      ),
      body: `${said}This item is read-only.`,
    };
  }
  return null;
}

/** The first notice, below it one banner per limit, then the start request. */
export function noticesFor(
  v: ItemView,
  replacedTitle?: string,
  board?: Board | null,
  now = 0,
): NoticeData[] {
  const req = requestNotice(v);
  const own = [...limitsOf(v).reasons.map((r) => limitNotice(v, r)), ...(req ? [req] : [])];
  const first = own.length ? urgentNotice(v, board, now) : noticeFor(v, replacedTitle, board, now);
  return first ? [first, ...own] : own;
}

function ActionLink({ a, size }: { a: LinkAction; size: "sm" | "touch" }) {
  const cls = `px-btn px-btn--secondary px-btn--${size}`;
  const link = a.external ? (
    <a class={cls} href={a.href} target="_blank" rel="noopener noreferrer">
      {a.label}
    </a>
  ) : (
    <Link class={cls} href={a.href}>
      {a.label}
    </Link>
  );
  return a.copy ? <Copyable text={a.copy}>{link}</Copyable> : link;
}

const CANCELLED = "Start request cancelled.";
const CANCEL_FAILED = "Couldn't cancel the start request. Try again.";

export function Notice({
  view,
  mobile,
  set,
  fresh,
}: {
  view: ItemView;
  mobile: boolean;
  set?(v: ItemView, events: EventView[]): void;
  fresh?(): Promise<ItemView | null>;
}) {
  const [m, show, hide] = useGesture(changes);
  const [busy, setBusy] = useState(false);
  const { writable, system } = useLive();
  const board = useBoard();
  const sup = typeof view.outcome === "object" && view.outcome ? view.outcome.superseded : null;
  const now = useNow();
  const ns = noticesFor(view, board?.entries.find((e) => e.id === sup)?.title, board, now);
  const n = ns[0];
  // D20: a wait or a banner that comes or goes keeps the line the reader reads in place.
  const slot = useRef<HTMLDivElement>(null);
  const seen = useRef<{ key: string; h: number; sc?: HTMLElement } | null>(null);
  const key = [...(view.waits?.map((w) => w.terminal) ?? []), ...ns.map((b) => b.title)].join();
  useLayoutEffect(() => {
    const el = slot.current;
    const gap = el?.parentElement
      ? Number.parseFloat(getComputedStyle(el.parentElement).rowGap)
      : 0;
    const h = el ? el.offsetHeight + (gap || 0) : 0;
    const was = seen.current;
    const sc = slot.current ? scrollerOf(slot.current) : was?.sc;
    seen.current = { key, h, sc };
    if (sc && was && was.key !== key) keepLine(sc, h - was.h);
  });
  if (!n) return null;
  const size = mobile ? "mobile" : "desktop";
  // R3.4: the banner clears from the daemon's returned view only.
  const cancel = async () => {
    setBusy(true);
    const say = announcement.set;
    await sendApplied(
      view.id,
      { kind: "cancel-start-request", reason: null },
      CANCEL_FAILED,
      { set, fresh, say },
      CANCELLED,
      { cancel: true },
    );
    setBusy(false);
  };
  const off = offReason(view, writable, system);
  const own = (a?: NoticeAction) =>
    a &&
    ("changes" in a ? (
      <Button size="sm" onClick={show} onPointerEnter={changes.prefetch} onFocus={changes.prefetch}>
        {a.label}
      </Button>
    ) : (
      <ActionLink a={a} size={mobile ? "touch" : "sm"} />
    ));
  const withdraw = (
    <Button
      size={mobile ? "touch" : "sm"}
      aria-busy={busy}
      disabled={busy || !!off}
      title={off}
      onClick={cancel}
    >
      Cancel request
    </Button>
  );
  const others = ns.filter((b) => !b.request).length;
  return (
    <>
      <div ref={slot} class="px-item__notice">
        {ns.map((b, i) => {
          const link = own(b.action);
          const w = b.request && withdraw;
          return (
            <Banner
              // From the end: a notice that comes first or a request that comes last does not mount the limits again.
              key={b.request ? "request" : i - others}
              tone={b.tone}
              title={b.title}
              size={size}
              role={b.tone === "error" ? "alert" : "status"}
              iconAction={b.resume && <ResumeAction board={board} mobile={mobile} />}
              action={
                (link || w) && (
                  <>
                    {link}
                    {w}
                  </>
                )
              }
            >
              {b.body}
            </Banner>
          );
        })}
      </div>
      {m === "failed" && (
        <Banner
          tone="error"
          role="alert"
          title="Can't load this dialog"
          size={size}
          action={
            <Button size={mobile ? "touch" : "sm"} onClick={show}>
              Retry
            </Button>
          }
        />
      )}
      {m && m !== "failed" && <m.ShowChanges id={view.id} summary={n.body} onClose={hide} />}
    </>
  );
}
