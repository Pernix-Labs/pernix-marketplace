import type { ItemView, Op } from "../api";
import { prefetchForm } from "../form/lazy";
import { Link } from "../router";
import { flagReasonText } from "../text/flags";
import { actorText } from "../text/history";
import { redCauseText } from "../text/labels";
import { Banner, type BannerTone } from "../ui/Banner";
import { dayText } from "./HistoryList";
import { lwwNotice } from "./lww";
import { prView } from "./pr";
import { sealView } from "./seal";

export type Tone = BannerTone;
export type NoticeAction = { label: string; href: string; external?: boolean };
export type NoticeData = { tone: Tone; title: string; body: string; action?: NoticeAction };

function lastStatusTo(v: ItemView, to: string) {
  for (let i = v.history.length - 1; i >= 0; i--) {
    const op: Op = v.history[i].op;
    if (typeof op === "object" && "status" in op && op.status.to === to) return v.history[i];
  }
  return undefined;
}

export function noticeFor(v: ItemView): NoticeData | null {
  const seal = sealView(v);
  if (seal) return { tone: "error", title: seal.title, body: seal.body };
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
  const lww = lwwNotice(v);
  if (lww)
    return {
      ...lww,
      tone: "info",
      action: { label: "View history", href: `/items/${v.id}/history` },
    };
  const pr = v.status === "pr" ? v.pr : null;
  if (pr && typeof pr.ci === "object") {
    const run = prView(v)?.runUrl;
    return {
      tone: "warning",
      title: "CI failed",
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

function ActionLink({ a }: { a: NoticeAction }) {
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
  const n = noticeFor(view);
  if (!n) return null;
  return (
    <Banner
      tone={n.tone}
      title={n.title}
      size={mobile ? "mobile" : "desktop"}
      role={n.tone === "error" ? "alert" : "status"}
      action={n.action && <ActionLink a={n.action} />}
    >
      {n.body}
    </Banner>
  );
}
