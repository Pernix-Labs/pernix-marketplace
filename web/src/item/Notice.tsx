import type { ItemView, Op } from "../api";
import { Link } from "../router";
import { flagReasonText } from "../text/flags";
import { actorText } from "../text/history";
import { redCauseText } from "../text/labels";
import { Icon } from "../ui/Icon";
import type { IconName } from "../ui/icons";
import { dayText } from "./HistoryList";
import { lwwNotice } from "./lww";
import { prView } from "./pr";
import { sealView } from "./seal";

export type Tone = "error" | "warning" | "info" | "success" | "sealed";
export type NoticeAction = { label: string; href: string; external?: boolean };
export type NoticeData = { tone: Tone; title: string; body: string; action?: NoticeAction };

const ICON: Record<Tone, IconName> = {
  error: "alert",
  warning: "alert",
  info: "info",
  success: "check",
  sealed: "seal",
};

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
  if (paused) return { tone: "warning", title: "Paused", body: flagReasonText(paused.reason) };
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
      action: { label: "New follow-up", href: "/items/new" },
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

function ActionLink({ a, mobile }: { a: NoticeAction; mobile: boolean }) {
  const cls = `px-btn px-btn--secondary px-btn--${mobile ? "touch" : "sm"}`;
  return a.external ? (
    <a class={cls} href={a.href} target="_blank" rel="noopener noreferrer">
      {a.label}
    </a>
  ) : (
    <Link class={cls} href={a.href}>
      {a.label}
    </Link>
  );
}

export function Notice({ view, mobile }: { view: ItemView; mobile: boolean }) {
  const n = noticeFor(view);
  if (!n) return null;
  return (
    <div
      class={`px-banner px-banner--${n.tone} px-banner--${mobile ? "mobile" : "desktop"} px-notice`}
      role={n.tone === "error" ? "alert" : "status"}
    >
      <span class="px-banner__icon">
        <Icon name={ICON[n.tone]} />
      </span>
      <div class="px-banner__text">
        <p class="px-banner__title">{n.title}</p>
        <p class="px-banner__body">{n.body}</p>
      </div>
      {n.action && <ActionLink a={n.action} mobile={mobile} />}
    </div>
  );
}
