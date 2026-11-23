import "./stages.css";
import type { ActorView, DocKind, ItemView, RunView, Verdict } from "../api";
import { docState } from "../docs/model";
import { docStateText } from "../docs/text";
import { runSummary } from "../reports/model";
import { headText, RUNNING, roundText } from "../reports/text";
import { Link } from "../router";
import { actorText } from "../text/history";
import { docLabel } from "../text/labels";
import { phaseText, verdictText } from "../text/review";
import { Kv, Panel } from "./kv";
import type { PartProps } from "./panels";

const KINDS: readonly DocKind[] = ["requirements", "design", "tasks"];
const gate = (v: ItemView, i: number) => v.docs?.[i].gate ?? "missing";

const Chip = ({ v }: { v: Verdict | null }) =>
  v ? (
    <span class={`px-result px-result--${v === "pass" ? "pass" : "fail"}`}>{verdictText(v)}</span>
  ) : (
    <span class="px-result px-result--running">{RUNNING}</span>
  );

const who = (a: ActorView | null) => (a ? actorText(a) : "None");

export function SpecCard({ view: v }: { view: ItemView }) {
  return (
    <Panel title="Spec docs">
      <ul class="px-stage">
        {KINDS.map((d, i) => (
          <li key={d}>
            <Link class="px-stage__row" href={`/items/${v.id}/docs?doc=${d}`}>
              <span class={`px-pip px-pip--${gate(v, i)}`}>{"RDT"[i]}</span>
              <span class="px-stage__name">{docLabel(d)}</span>
              <span class="px-stage__meta">{docStateText(docState(v, d))}</span>
            </Link>
          </li>
        ))}
      </ul>
    </Panel>
  );
}

/** DS8 Code Review: one row per round; no finding counts (DV1). */
export function ReviewCard({ view: v }: { view: ItemView }) {
  return (
    <Panel title="Code Review">
      <ul class="px-stage">
        {v.review.rounds.map((r) => {
          const body = (
            <>
              <span class="px-stage__name">{roundText(r.n)}</span>
              <Chip v={r.report ? r.verdict : null} />
              <span class="px-stage__meta">{who(r.reviewer)}</span>
            </>
          );
          return (
            <li key={r.n}>
              {r.report ? (
                <Link class="px-stage__row" href={`/items/${v.id}/reports?report=${r.report}`}>
                  {body}
                </Link>
              ) : (
                <div class="px-stage__row">{body}</div>
              )}
            </li>
          );
        })}
      </ul>
    </Panel>
  );
}

/** DS8 QA: overall case verdict only (DV3); latest run head + result. */
export function QaCard({ view: v }: { view: ItemView }) {
  const q = v.qa;
  const run = q.runs.at(-1);
  return (
    <Panel title="QA" meta={phaseText(q.phase)}>
      <dl class="px-kvs">
        <Kv k="Case author">{who(q.caseAuthor)}</Kv>
        <Kv k="Case reviewer">{who(q.caseReviewer)}</Kv>
        <Kv k="Case verdict">{q.caseVerdict ? <Chip v={q.caseVerdict} /> : "None"}</Kv>
        {run && (
          <Kv k="Latest run" mono>
            <Run run={run} />
          </Kv>
        )}
      </dl>
    </Panel>
  );
}

function Run({ run }: { run: RunView }) {
  const s = runSummary(run);
  const r = s.fail ? "FAIL" : s.blocked ? "BLOCKED" : "PASS";
  return (
    <>
      {headText(run.head)}{" "}
      <span class={`px-result px-result--${r === "PASS" ? "pass" : "fail"}`}>{r}</span>
    </>
  );
}

export function Stages({ view }: PartProps) {
  if (view.status === "specifying") return <SpecCard view={view} />;
  if (view.status === "code-review") return <ReviewCard view={view} />;
  if (view.status === "qa") return <QaCard view={view} />;
  return null;
}
