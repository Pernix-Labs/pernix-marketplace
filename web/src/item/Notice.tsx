import type { AttachmentView, ItemView, Op, Stage } from "../api";
import { prefetchForm } from "../form/lazy";
import { CAP_BODY, capTitle, openReport, reportOf } from "../reports/cap";
import { Link } from "../router";
import { flagReasonText } from "../text/flags";
import { actorText } from "../text/history";
import { redCauseText } from "../text/labels";
import { Banner, type BannerTone } from "../ui/Banner";
import { Button } from "../ui/Button";
import { dayText } from "./HistoryList";
import { lwwNotice } from "./lww";
import { changes, useGesture } from "./panels";
import { prView } from "./pr";
import { sealView } from "./seal";

export type Tone = BannerTone;
type LinkAction = { label: string; href: string; external?: boolean };
export type NoticeAction = LinkAction | { label: string; changes: true };
export type NoticeData = { tone: Tone; title: string; body: string; action?: NoticeAction };

function lastStatusTo(v: ItemView, to: string) {
  for (let i = v.history.length - 1; i >= 0; i--) {
    const op: Op = v.history[i].op;
    if (typeof op === "object" && "status" in op && op.status.to === to) return v.history[i];
  }
  return undefined;
}

const ofStage = (s: Stage) => (a: AttachmentView) => reportOf(a) === (s === "qa" ? "qa" : "review");

/** DS7 (DV2): ordinal from the stage's rejections, link to that stage's latest report. */
function capNotice(v: ItemView, s: Stage): NoticeData {
  const last = v.attachments.filter(ofStage(s)).sort((a, b) => b.at - a.at)[0];
  return {
    tone: "warning",
    title: capTitle(s === "qa" ? v.qa.rejections : v.review.rejections, s),
    body: CAP_BODY,
    action: last && {
      label: openReport(last.name),
      href: `/items/${v.id}/reports?report=${encodeURIComponent(last.id)}`,
    },
  };
}

export function noticeFor(v: ItemView): NoticeData | null {
  const seal = sealView(v);
  if (seal)
    return {
      tone: "error",
      title: seal.title,
      body: seal.body,
      action: seal.showChanges ? { label: seal.showChanges, changes: true } : undefined,
    };
  const attention = v.flags.find((f) => f.kind === "attention");
  if (attention)
    return { tone: "error", title: "Needs attention", body: flagReasonText(attention.reason) };
  const paused = v.flags.find((f) => f.kind === "paused");
  if (paused) {
    const sha = v.assignments.find((a) => a.end === null)?.pause?.sha;
    const body = sha
      ? `Last pushed ${sha.slice(0, 7)}. Resume from the foreman.`
      : flagReasonText(paused.reason);
    return { tone: "warning", title: "Paused", body };
  }
  for (const { reason: r } of v.flags)
    if (typeof r === "object" && "round-cap" in r) return capNotice(v, r["round-cap"]);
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
  if (pr?.merged)
    return {
      tone: "success",
      title: "Merged",
      body: `PR #${pr.number} merged. Cleanup is running.`,
    };
  if (v.status === "done")
    return {
      tone: "sealed",
      title: `Done · sealed ${dayText(v.statusSince)}`,
      body: "This item is read-only. Start a follow-up item to continue.",
      action: { label: "New follow-up", href: `/items/new?from=${v.id}` },
    };
  if (v.status === "abandoned") {
    const h = lastStatusTo(v, "abandoned");
    const reason = h && typeof h.op === "object" && "status" in h.op ? h.op.status.reason : null;
    const by = actorText(h?.actor ?? v.createdBy);
    const sup = typeof v.outcome === "object" && v.outcome ? v.outcome.superseded : null;
    return {
      tone: "sealed",
      title: `Abandoned by ${by} · ${dayText(h?.at ?? v.statusSince)}`,
      body: reason ? `“${reason}” This item is read-only.` : "This item is read-only.",
      action: sup ? { label: `Open ${sup}`, href: `/items/${sup}` } : undefined,
    };
  }
  return null;
}

function ActionLink({ a }: { a: LinkAction }) {
  const cls = "px-btn px-btn--secondary px-btn--sm";
  // DS1: only the follow-up action leads to the form chunk.
  const pf = a.href.startsWith("/items/new") ? prefetchForm : undefined;
  return a.external ? (
    <a class={cls} href={a.href} target="_blank" rel="noopener noreferrer">
      {a.label}
    </a>
  ) : (
    <Link class={cls} href={a.href} onPointerEnter={pf} onFocus={pf}>
      {a.label}
    </Link>
  );
}

export function Notice({ view, mobile }: { view: ItemView; mobile: boolean }) {
  const [m, show, hide] = useGesture(changes);
  const n = noticeFor(view);
  if (!n) return null;
  const size = mobile ? "mobile" : "desktop";
  const a = n.action;
  return (
    <>
      <Banner
        tone={n.tone}
        title={n.title}
        size={size}
        role={n.tone === "error" ? "alert" : "status"}
        action={
          a &&
          ("changes" in a ? (
            <Button
              size="sm"
              onClick={show}
              onPointerEnter={changes.prefetch}
              onFocus={changes.prefetch}
            >
              {a.label}
            </Button>
          ) : (
            <ActionLink a={a} />
          ))
        }
      >
        {n.body}
      </Banner>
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
