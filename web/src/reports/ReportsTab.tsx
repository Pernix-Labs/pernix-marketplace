import "./reports.css";
import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useRef } from "preact/hooks";
import type { ActorView, AttachmentView } from "../api";
import { useRendered } from "../docs/rendered";
import { timeText } from "../docs/text";
import type { PartProps } from "../item/panels";
import { Link, navigate, useRoute } from "../router";
import { actorText } from "../text/history";
import { phaseText } from "../text/review";
import { useNow } from "../time";
import { Assignee } from "../ui/Assignee";
import { Button } from "../ui/Button";
import { Copyable } from "../ui/Copyable";
import { EmptyState } from "../ui/EmptyState";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import { Who } from "../ui/Who";
import { byCaseId, defaultReport, reportRows, reviewCap, runSummary, runTone } from "./model";
import { CaseTable, Chip, RunTable, VerdictChip } from "./RunTable";
import {
  BACK,
  CODE_REVIEW,
  capMeta,
  casesTitle,
  EMPTY_BODY,
  EMPTY_TITLE,
  FAIL_ROUTES,
  LOAD_FAILED,
  QA,
  roundText,
  runText,
  summaryText,
} from "./text";

const Actor = ({ a }: { a: ActorView | null }) =>
  a === null ? null : a === "system" ? <span>system</span> : <Assignee assignee={a} />;

type RowProps = {
  href: string | null;
  on: boolean;
  name: string;
  head: ComponentChildren;
  who: ComponentChildren;
  file: string | null;
};

/** A row links only once its report exists (R13.4). The link covers the row; buttons sit beside it. */
function Row({ href, on, name, head, who, file }: RowProps) {
  return (
    <li>
      <div class="px-rlist__row">
        <span class="px-rlist__head">
          {href ? (
            <Link href={href} aria-current={on ? "true" : undefined}>
              {name}
            </Link>
          ) : (
            name
          )}
          {head}
        </span>
        {who}
        {file && <span class="px-rlist__file">{file}</span>}
      </div>
    </li>
  );
}

export function ReportsTab({ view }: PartProps) {
  const { url } = useRoute();
  const mobile = useMobile();
  const now = useNow();
  const base = `/items/${view.id}/reports`;
  const rows = reportRows(view);
  const reports = [
    ...rows.rounds.map((r) => r.file),
    rows.cases?.review ?? null,
    ...rows.runs.map((r) => r.file),
  ].filter((a): a is AttachmentView => a !== null);
  const q = new URLSearchParams(url.split("?")[1] ?? "").get("report");
  const known = reports.some((a) => a.id === q);
  const sel = known ? q : mobile ? null : defaultReport(view);
  useEffect(() => {
    if (q !== null && !known) navigate(base, { replace: true });
  }, [q, known, base]);
  const painted = useRef(false);
  useLayoutEffect(() => {
    if (painted.current) return;
    painted.current = true;
    requestAnimationFrame(() => setTimeout(() => performance.mark("pernix:reports-paint"), 0));
  }, []);
  const body = useRendered(view.id, sel);
  const size = mobile ? "mobile" : "page";

  if (!rows.rounds.length && !rows.cases && !rows.runs.length)
    return (
      <section class="px-reports" aria-label="Reports">
        <EmptyState title={EMPTY_TITLE} size={size}>
          {EMPTY_BODY}
        </EmptyState>
      </section>
    );

  const href = (a: AttachmentView | null) => (a ? `${base}?report=${a.id}` : null);
  const fileText = (a: AttachmentView | null) => (a ? `${a.name} · ${timeText(a.at, now)}` : null);
  const c = rows.cases;
  const cap = reviewCap(view);
  const list = (
    <div class="px-reports__list">
      {rows.rounds.length > 0 && (
        <section class="px-panel" aria-label={CODE_REVIEW}>
          <header class="px-panel__head">
            <h2 class="px-panel__title">{CODE_REVIEW}</h2>
            {cap !== null && <span class="px-panel__meta">{capMeta(cap)}</span>}
          </header>
          <ul class="px-rlist">
            {rows.rounds.map((r) => (
              <Row
                key={r.n}
                href={href(r.file)}
                on={!!r.file && r.file.id === sel}
                name={roundText(r.n)}
                head={
                  <>
                    <VerdictChip v={r.report ? r.verdict : null} />
                    {r.found && <span class="px-rlist__meta">{r.found}</span>}
                  </>
                }
                who={<Actor a={r.reviewer} />}
                file={fileText(r.file)}
              />
            ))}
          </ul>
        </section>
      )}
      {(c || rows.runs.length > 0) && (
        <section class="px-panel" aria-label={QA}>
          <header class="px-panel__head">
            <h2 class="px-panel__title">{QA}</h2>
            {c && <span class="px-panel__meta">{phaseText(view.qa.phase)}</span>}
          </header>
          <ul class="px-rlist">
            {c && (
              <Row
                href={href(c.review)}
                on={!!c.review && c.review.id === sel}
                name={phaseText("cases")}
                head={
                  <>
                    <VerdictChip v={c.caseVerdict} />
                    {c.caseReviewer && (
                      <span class="px-rlist__meta">
                        Reviewed by <Who a={c.caseReviewer} text={actorText} />
                      </span>
                    )}
                  </>
                }
                who={<Actor a={c.caseAuthor} />}
                file={c.cases?.name ?? null}
              />
            )}
            {rows.runs.map((r) => {
              const t = runTone(r.run);
              return (
                <Row
                  key={r.n}
                  href={href(r.file)}
                  on={!!r.file && r.file.id === sel}
                  name={runText(r.n, !!c)}
                  head={
                    <>
                      <Chip tone={t.toLowerCase()} text={t} />
                      <span class="px-rlist__meta">
                        Head <Copyable text={r.run.head}>{r.run.head.slice(0, 7)}</Copyable>
                      </span>
                    </>
                  }
                  who={<Actor a={r.run.by} />}
                  file={fileText(r.file)}
                />
              );
            })}
          </ul>
        </section>
      )}
    </div>
  );

  const run = rows.runs.find((r) => r.file && r.file.id === sel);
  const caseAt = c?.review && c.review.id === sel && c.reviews.length > 0 ? c.review.at : null;
  const report =
    body.state === "ok" ? (
      <MarkdownHtml html={body.html} />
    ) : body.state === "failed" ? (
      <EmptyState
        title={LOAD_FAILED}
        size={size}
        action={
          <Button size={mobile ? "touch" : "sm"} onClick={body.retry}>
            Retry
          </Button>
        }
      />
    ) : (
      <div aria-busy="true">
        <Skeleton />
        <Skeleton />
        <Skeleton />
      </div>
    );
  const right = sel && (
    <section class="px-panel px-reports__open" aria-label="Report">
      {run && (
        <>
          <header class="px-panel__head">
            <h2 class="px-panel__title">
              QA run {run.n} · head{" "}
              <Copyable text={run.run.head}>{run.run.head.slice(0, 7)}</Copyable>
            </h2>
            <span class="px-panel__meta">{summaryText(runSummary(run.run))}</span>
          </header>
          <RunTable cases={byCaseId(run.run.cases)} stacked={mobile} />
          <p class="px-reports__note">{FAIL_ROUTES}</p>
        </>
      )}
      {c && caseAt !== null && (
        <>
          <header class="px-panel__head">
            <h2 class="px-panel__title">{casesTitle(c.reviews.length)}</h2>
            {c?.caseReviewer && (
              <span class="px-panel__meta">
                Case review by <Who a={c.caseReviewer} text={actorText} />
              </span>
            )}
          </header>
          <CaseTable rows={c.reviews} stacked={mobile} />
          {!mobile &&
            c.reviews.map(
              (r) =>
                r.note && (
                  <p key={r.path} class="px-reports__note">
                    <Copyable text={r.id}>{r.id}</Copyable>: “{r.note}”
                    {c.caseReviewer && (
                      <>
                        {" "}
                        <Who a={c.caseReviewer} text={actorText} />
                      </>
                    )}
                    , {timeText(caseAt, now)}
                  </p>
                ),
            )}
        </>
      )}
      {report}
    </section>
  );

  return (
    <section class="px-reports" aria-label="Reports">
      {mobile ? (
        right ? (
          <>
            <Link href={base} class="px-reports__back">
              {BACK}
            </Link>
            {right}
          </>
        ) : (
          list
        )
      ) : (
        <div class="px-reports__split">
          {list}
          {right}
        </div>
      )}
    </section>
  );
}
